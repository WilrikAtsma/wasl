//! Keeps connected devices configured: applies profiles on every (re)connect, keeps a listener on
//! each device, follows the focused app and publishes the device list.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use tokio::signal::unix::{signal, SignalKind};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::sync::RwLock;
use tokio::time::{interval, sleep, sleep_until, Instant, MissedTickBehavior};

use wasl_hidpp::devices::{self, DeviceKey, ScannedDevice};
use wasl_hidpp::features::id::SOLAR_POWER;
use wasl_hidpp::history::{self, BatteryPoint};
use wasl_hidpp::profiles::load_profile;

use crate::bluez;
use crate::app_rules::{self, ActiveRule};
use crate::listener::{ListenerHandle, ListenerSpec};
use crate::generic::{self, InputDevice};
use crate::ratbag::{self, RatbagDevice};
use crate::upower::{self, BatteryDevice};
use crate::{active_window, emit_devices_changed, scan_conflicts, DaemonState, DeviceSnapshot};

/// Battery backstop only: connects and battery changes arrive as events.
const SCAN_INTERVAL: Duration = Duration::from_secs(60);
const MIN_BATTERY_INTERVAL: Duration = Duration::from_secs(5);
/// An unchanged battery is written to the history this often.
const HISTORY_INTERVAL: u64 = 10 * 60;
const APP_INTERVAL: Duration = Duration::from_secs(2);
/// Time for udev to set permissions, and to group the burst of events of one connect.
const SETTLE: Duration = Duration::from_millis(300);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Something was plugged in, removed, or the app asked for a refresh.
    Rescan,
    /// A device lost its settings without a new connection, e.g. switched on behind a receiver.
    Reconnected(DeviceKey),
    BatteryChanged,
    /// A solar device measured the light on its panel.
    Light(DeviceKey, u16),
}

#[derive(Default)]
struct Outcome {
    changed: bool,
    retry: bool,
}

/// Which connections have had their profile applied.
#[derive(Default)]
struct Configured(HashSet<DeviceKey>);

impl Configured {
    /// Devices that still need their profile. Forgets devices that are gone, so they are set up
    /// again when they come back.
    fn pending(&mut self, present: &[DeviceKey]) -> Vec<DeviceKey> {
        self.0.retain(|key| present.contains(key));
        present
            .iter()
            .filter(|key| !self.0.contains(key))
            .cloned()
            .collect()
    }
}

pub struct Monitor {
    state: Arc<RwLock<DaemonState>>,
    events: UnboundedSender<Event>,
    devices: Vec<ScannedDevice>,
    configured: Configured,
    listeners: HashMap<DeviceKey, ListenerHandle>,
    active_rules: HashMap<DeviceKey, ActiveRule>,
    /// Rules of devices that disconnected while one was active, by device name.
    interrupted_rules: HashMap<String, ActiveRule>,
    /// Last point written to the history, by device name.
    recorded: HashMap<String, BatteryPoint>,
    /// Bluetooth devices of other brands, with only their battery.
    others: Vec<BatteryDevice>,
    /// Keyboards and mice of any brand, from the root helper.
    inputs: Vec<InputDevice>,
    /// For UPower and the root helper. One connection for good: the helper drops a user's remaps
    /// when the connection that set them closes.
    system_bus: Option<zbus::Connection>,
    upower_failed: bool,
    bluez_failed: bool,
    /// Gaming mice ratbagd knows, except those Wasl handles over HID++
    ratbag: Vec<RatbagDevice>,
    ratbag_failed: bool,
    /// Why the root helper did not answer the last time, if it did not
    helper_error: Option<String>,
}

impl Monitor {
    pub fn new(
        state: Arc<RwLock<DaemonState>>,
        events: UnboundedSender<Event>,
        system_bus: Option<zbus::Connection>,
    ) -> Self {
        Self {
            state,
            events,
            devices: Vec::new(),
            configured: Configured::default(),
            listeners: HashMap::new(),
            active_rules: HashMap::new(),
            interrupted_rules: HashMap::new(),
            recorded: HashMap::new(),
            others: Vec::new(),
            inputs: Vec::new(),
            system_bus,
            upower_failed: false,
            bluez_failed: false,
            ratbag: Vec::new(),
            ratbag_failed: false,
            helper_error: None,
        }
    }

    /// Runs until the daemon is told to stop, then leaves the devices as they were without it.
    pub async fn run(
        mut self,
        conn: zbus::Connection,
        events: UnboundedReceiver<Event>,
    ) -> std::io::Result<()> {
        let mut terminate = signal(SignalKind::terminate())?;
        let mut interrupt = signal(SignalKind::interrupt())?;
        tokio::select! {
            () = self.watch(conn, events) => {}
            _ = terminate.recv() => {}
            _ = interrupt.recv() => {}
        }
        self.release_devices().await;
        Ok(())
    }

    async fn watch(&mut self, conn: zbus::Connection, mut events: UnboundedReceiver<Event>) {
        let mut app_tick = interval(APP_INTERVAL);
        app_tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut last_scan = Instant::now();
        let mut next_scan = last_scan; // scan right away
        let mut failures = 0u32;
        let mut measured = Vec::new();

        loop {
            tokio::select! {
                event = events.recv() => {
                    let Some(event) = event else { return };
                    let mut batch = vec![event];
                    sleep(SETTLE).await;
                    while let Ok(event) = events.try_recv() {
                        batch.push(event);
                    }
                    let received = batch.len();
                    batch.retain(|event| match event {
                        Event::Light(key, level) => {
                            measured.push((key.clone(), *level));
                            false
                        }
                        _ => true,
                    });
                    if batch.len() < received {
                        self.store_light(measured.drain(..)).await;
                        emit_devices_changed(&conn).await;
                        if batch.is_empty() {
                            continue;
                        }
                    }
                    if batch.iter().all(|e| *e == Event::BatteryChanged) {
                        next_scan = next_scan.min(last_scan + MIN_BATTERY_INTERVAL);
                        if Instant::now() < next_scan {
                            continue;
                        }
                    }
                    for event in batch {
                        if let Event::Reconnected(key) = event {
                            self.configured.0.remove(&key);
                            if let Some(rule) = self.active_rules.get_mut(&key) {
                                rule.rewrite = true;
                            }
                        }
                    }
                    failures = 0;
                }
                () = sleep_until(next_scan) => {}
                _ = app_tick.tick() => {
                    self.follow_active_app(&conn).await;
                    continue;
                }
            }

            let outcome = self.rescan().await;
            last_scan = Instant::now();
            next_scan = last_scan + if outcome.retry { retry_delay(failures) } else { SCAN_INTERVAL };
            failures = if outcome.retry { failures + 1 } else { 0 };
            if outcome.changed {
                emit_devices_changed(&conn).await;
            }
        }
    }

    async fn rescan(&mut self) -> Outcome {
        let report = tokio::task::spawn_blocking(devices::scan)
            .await
            .unwrap_or_default();
        let conflicts = tokio::task::spawn_blocking(scan_conflicts)
            .await
            .unwrap_or_default();
        let mut retry = report.incomplete;

        // A device that disconnects while a rule is active continues with it on its next connection
        let previous = std::mem::replace(&mut self.devices, report.devices);
        for device in previous {
            if !self.devices.iter().any(|d| d.key == device.key) {
                if let Some(mut rule) = self.active_rules.remove(&device.key) {
                    rule.rewrite = true;
                    self.interrupted_rules.insert(device.meta.name.clone(), rule);
                }
            }
        }
        for device in &self.devices {
            if !self.active_rules.contains_key(&device.key) {
                if let Some(rule) = self.interrupted_rules.remove(&device.meta.name) {
                    self.active_rules.insert(device.key.clone(), rule);
                }
            }
        }

        // Listen before diverting keys, so no press gets lost in between
        for device in &self.devices {
            let spec = ListenerSpec::for_device(device);
            let running = self
                .listeners
                .get(&device.key)
                .is_some_and(|l| l.is_running() && l.spec == spec);
            if !running {
                let listener = ListenerHandle::spawn(spec, self.events.clone());
                self.listeners.insert(device.key.clone(), listener);
            }
        }
        // A listener ends by itself when its device is unplugged
        self.listeners.retain(|_, listener| listener.is_running());

        let present: Vec<DeviceKey> = self.devices.iter().map(|d| d.key.clone()).collect();
        for key in self.configured.pending(&present) {
            let Some(device) = self.devices.iter().find(|d| d.key == key).cloned() else {
                continue;
            };
            let name = device.meta.name.clone();
            self.recall_light(&device).await;
            match tokio::task::spawn_blocking(move || devices::apply_saved_profile(&device)).await {
                Ok(Ok(())) => {
                    eprintln!("{name}: connected ({}), profile applied", key.instance);
                    self.configured.0.insert(key);
                }
                Ok(Err(e)) => {
                    eprintln!("{name}: profile not applied yet, will retry: {e}");
                    retry = true;
                }
                Err(e) => {
                    eprintln!("{name}: applying the profile crashed: {e}");
                    self.configured.0.insert(key);
                }
            }
        }

        self.others = self.read_other_batteries().await;
        self.inputs = self.read_inputs().await;
        self.ratbag = self.read_ratbag().await;
        self.record_batteries().await;

        // A Bluetooth keyboard or mouse of another brand: one device, with its battery from UPower
        let battery_of = |d: &InputDevice| self.others.iter().find(|o| !d.uniq.is_empty() && o.address() == d.uniq);
        // A gaming mouse ratbagd knows and the helper lists: one device, with its settings from ratbagd
        let ids = generic::usb_ids();
        let ratbag_of =
            |d: &InputDevice| ids.get(&d.id).and_then(|id| self.ratbag.iter().find(|r| (r.vendor, r.product) == *id));
        let mut ratbag_ids: HashMap<String, zbus::zvariant::OwnedObjectPath> = self
            .inputs
            .iter()
            .filter_map(|d| Some((d.id.clone(), ratbag_of(d)?.path.clone())))
            .collect();
        let ratbag_only: Vec<&RatbagDevice> =
            self.ratbag.iter().filter(|r| !ratbag_ids.values().any(|p| *p == r.path)).collect();
        ratbag_ids.extend(ratbag_only.iter().map(|r| (r.id(), r.path.clone())));
        let snapshots: Vec<DeviceSnapshot> = self
            .devices
            .iter()
            .map(Into::into)
            .chain(self.inputs.iter().map(|d| DeviceSnapshot::for_input(d, battery_of(d))))
            .chain(
                self.others
                    .iter()
                    .filter(|o| !self.inputs.iter().any(|d| d.uniq == o.address()))
                    .map(Into::into),
            )
            .chain(ratbag_only.iter().map(|r| DeviceSnapshot::for_ratbag(r)))
            .collect();
        let mut state = self.state.write().await;
        let changed = state.devices != snapshots;
        state
            .light
            .retain(|id, _| snapshots.iter().any(|device| device.id == *id));
        state.devices = snapshots;
        state.inputs = self.inputs.clone();
        state.input_helper_error = self.helper_error.clone().unwrap_or_default();
        state.ratbag = ratbag_ids;
        state.conflicts = conflicts;
        Outcome { changed, retry }
    }

    /// Bluetooth devices of other brands: from UPower, which knows their battery best, and the
    /// connected ones UPower does not list from BlueZ, so a device that reports no battery is found too.
    async fn read_other_batteries(&mut self) -> Vec<BatteryDevice> {
        let Some(bus) = &self.system_bus else {
            return Vec::new();
        };
        let skip: Vec<String> = self
            .devices
            .iter()
            .map(|d| d.endpoint.uniq.clone())
            .filter(|uniq| !uniq.is_empty())
            .collect();
        let mut found = match upower::battery_devices(bus, &skip).await {
            Ok(found) => {
                self.upower_failed = false;
                found
            }
            Err(e) => {
                if !self.upower_failed {
                    eprintln!("cannot read batteries from UPower: {e}");
                }
                self.upower_failed = true;
                Vec::new()
            }
        };
        match bluez::connected_devices(bus, &skip).await {
            Ok(connected) => {
                self.bluez_failed = false;
                let new: Vec<BatteryDevice> =
                    connected.into_iter().filter(|c| !found.iter().any(|f| f.id == c.id)).collect();
                found.extend(new);
            }
            Err(e) => {
                if !self.bluez_failed {
                    eprintln!("cannot list Bluetooth devices from BlueZ: {e}");
                }
                self.bluez_failed = true;
            }
        }
        found
    }

    /// Gaming mice ratbagd knows, except Logitech ones Wasl already handles over HID++. Nothing
    /// when ratbagd is not installed.
    async fn read_ratbag(&mut self) -> Vec<RatbagDevice> {
        let Some(bus) = &self.system_bus else {
            return Vec::new();
        };
        match ratbag::devices(bus).await {
            Ok(found) => {
                self.ratbag_failed = false;
                let hidpp = |r: &RatbagDevice| {
                    r.vendor == 0x046d
                        && self.devices.iter().any(|d| {
                            d.endpoint.product_id == r.product || r.name.contains(&d.meta.name) || d.meta.name.contains(&r.name)
                        })
                };
                found.into_iter().filter(|r| !hidpp(r)).collect()
            }
            Err(e) => {
                if !self.ratbag_failed {
                    eprintln!("no gaming mouse settings: ratbagd is not available ({e})");
                }
                self.ratbag_failed = true;
                Vec::new()
            }
        }
    }

    /// Keyboards and mice of any brand, except those Wasl already handles over HID++. Remaps of a
    /// device the helper does not apply yet (it reconnected, or the helper restarted) are sent again.
    async fn read_inputs(&mut self) -> Vec<InputDevice> {
        let Some(bus) = &self.system_bus else {
            self.helper_error = Some("no connection to the system bus".into());
            return Vec::new();
        };
        let found = match generic::list(bus).await {
            Ok(found) => {
                self.helper_error = None;
                found
            }
            Err(e) => {
                let error = e.to_string();
                if self.helper_error.as_ref() != Some(&error) {
                    eprintln!("cannot reach the input helper (wasl-input): {error}");
                }
                self.helper_error = Some(error);
                return Vec::new();
            }
        };
        let hidpp = |d: &InputDevice| {
            self.devices.iter().any(|h| {
                (!d.uniq.is_empty() && h.endpoint.uniq.eq_ignore_ascii_case(&d.uniq)) || d.name.contains(&h.meta.name)
            })
        };
        let inputs: Vec<InputDevice> = found.into_iter().filter(|d| d.is_shown() && !hidpp(d)).collect();
        for device in inputs.iter().filter(|d| !d.remapped) {
            let profile = generic::load(&device.name);
            if profile.has_remaps() {
                if let Err(e) = generic::apply(bus, &device.id, &profile).await {
                    eprintln!("{}: cannot apply remaps: {e}", device.name);
                }
            }
        }
        inputs
    }

    async fn record_batteries(&mut self) {
        let light = self.state.read().await.light.clone();
        let now = std::time::UNIX_EPOCH.elapsed().unwrap_or_default().as_secs();
        let others = self
            .others
            .iter()
            .filter(|d| d.has_battery())
            .map(|d| (&d.name, Some(point_of(&d.battery, now))));
        let measured: Vec<(String, Option<BatteryPoint>)> = self
            .devices
            .iter()
            .map(|d| (&d.meta.name, measured_now(d, light.get(&d.id), now)))
            .chain(others)
            .map(|(name, point)| (name.clone(), point))
            .collect();
        for (name, point) in measured {
            let Some(point) = point else {
                continue;
            };
            if !is_worth_recording(self.recorded.get(&name), &point) {
                continue;
            }
            match history::append(&name, &point) {
                Ok(()) => {
                    self.recorded.insert(name, point);
                }
                Err(e) => eprintln!("{name}: cannot write battery history: {e}"),
            }
        }
    }

    async fn store_light(&self, measured: impl Iterator<Item = (DeviceKey, u16)>) {
        let mut state = self.state.write().await;
        for (key, level) in measured {
            if let Some(device) = self.devices.iter().find(|d| d.key == key) {
                let now = std::time::SystemTime::now();
                state.light.insert(device.id.clone(), (level, now));
            }
        }
    }

    /// A solar device can go hours without measuring, so after a restart continue with the last
    /// measurement from its history.
    async fn recall_light(&self, device: &ScannedDevice) {
        if device.meta.feature_index(SOLAR_POWER).is_none() {
            return;
        }
        if let Some((level, time)) = history::last_light(&device.meta.name) {
            let at = std::time::UNIX_EPOCH + Duration::from_secs(time);
            let mut state = self.state.write().await;
            state.light.entry(device.id.clone()).or_insert((level, at));
        }
    }

    async fn follow_active_app(&mut self, conn: &zbus::Connection) {
        let mut candidates = Vec::new();
        for device in &self.devices {
            let profile = load_profile(&device.meta.name).unwrap_or_default();
            if !profile.app_rules.is_empty() || self.active_rules.contains_key(&device.key) {
                candidates.push((device.clone(), profile));
            }
        }
        if candidates.is_empty() {
            return;
        }

        let app = active_window::detect(conn).await;
        for (device, profile) in candidates {
            let key = device.key.clone();
            let previous = self.active_rules.get(&key).cloned();
            let wanted = app_rules::find(&profile, app.as_deref());
            let up_to_date = match &previous {
                Some(rule) => !rule.rewrite && Some(rule.applied) == wanted,
                None => wanted.is_none(),
            };
            if up_to_date {
                continue;
            }
            let name = device.meta.name.clone();
            let result = tokio::task::spawn_blocking(move || {
                app_rules::switch(&device, &profile.default_settings, previous, wanted)
            })
            .await;
            match result {
                Ok(Ok(Some(rule))) => {
                    self.active_rules.insert(key, rule);
                }
                Ok(Ok(None)) => {
                    self.active_rules.remove(&key);
                }
                // Tried again on the next tick
                Ok(Err(e)) => eprintln!("{name}: app rule not applied yet: {e}"),
                Err(e) => eprintln!("{name}: app rule crashed: {e}"),
            }
        }
    }

    /// Undo app rules and hand remapped keys back to the desktop: nobody handles them after this.
    async fn release_devices(mut self) {
        for device in std::mem::take(&mut self.devices) {
            let rule = self.active_rules.remove(&device.key);
            let name = device.meta.name.clone();
            let released = tokio::task::spawn_blocking(move || {
                let defaults = load_profile(&device.meta.name)
                    .unwrap_or_default()
                    .default_settings;
                if rule.is_some() {
                    app_rules::switch(&device, &defaults, rule, None)?;
                }
                devices::release_controls(&device, &defaults)
            })
            .await;
            if let Ok(Err(e)) = released {
                eprintln!("{name}: could not release it: {e}");
            }
        }
    }
}

/// `None` while the device is asleep: the last known battery level is not a measurement.
fn measured_now(
    device: &ScannedDevice,
    light: Option<&(u16, std::time::SystemTime)>,
    now: u64,
) -> Option<BatteryPoint> {
    let battery = device.battery.as_ref().filter(|_| device.battery_is_fresh)?;
    Some(BatteryPoint {
        lux: light
            .filter(|(_, at)| at.elapsed().is_ok_and(|age| age.as_secs() < HISTORY_INTERVAL))
            .map(|(lux, _)| *lux),
        ..point_of(battery, now)
    })
}

fn point_of(battery: &wasl_hidpp::BatteryInfo, now: u64) -> BatteryPoint {
    BatteryPoint {
        time: now,
        percent: history::percent_of(battery),
        charging: history::is_charging(battery),
        lux: None,
    }
}

fn is_worth_recording(last: Option<&BatteryPoint>, new: &BatteryPoint) -> bool {
    last.is_none_or(|last| {
        (last.percent, last.charging) != (new.percent, new.charging)
            || (last.lux.is_none() && new.lux.is_some())
            || new.time.saturating_sub(last.time) >= HISTORY_INTERVAL
    })
}

/// 2s, 4s, 8s ... up to the normal interval.
fn retry_delay(failures: u32) -> Duration {
    Duration::from_secs(2 << failures.min(5)).min(SCAN_INTERVAL)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(instance: &str) -> DeviceKey {
        DeviceKey {
            instance: instance.into(),
            device_idx: 0xFF,
        }
    }

    #[test]
    fn reconnected_device_gets_its_profile_again() {
        // The keyboard came back as hidraw5 again, but as a new connection: 0006 -> 0007
        let mouse = key("0005:046D:B023.0005");
        let keyboard = key("0005:046D:B391.0006");
        let reconnected = key("0005:046D:B391.0007");

        let mut configured = Configured::default();
        let first = [mouse.clone(), keyboard.clone()];
        assert_eq!(configured.pending(&first), first);
        configured.0.extend(first.clone());
        assert!(configured.pending(&first).is_empty());

        let second = [mouse, reconnected.clone()];
        assert_eq!(configured.pending(&second), [reconnected]);
    }

    #[test]
    fn receiver_slot_that_went_offline_is_set_up_again() {
        let slot = key("0003:046D:C52B.0003");
        let mut configured = Configured::default();
        configured.0.insert(slot.clone());
        assert!(configured.pending(&[]).is_empty());
        assert_eq!(configured.pending(&[slot.clone()]), [slot]);
    }

    #[test]
    fn records_recent_light_but_nothing_of_a_sleeping_device() {
        use wasl_hidpp::{BatteryInfo, BusKind, ChargingStatus, TransportInfo};
        let mut device = ScannedDevice {
            id: "/dev/hidraw5:0xFF".into(),
            key: key("0005:046D:B391.0007"),
            endpoint: TransportInfo {
                path: "/dev/hidraw5".into(),
                instance: "0005:046D:B391.0007".into(),
                vendor_id: 0x046D,
                product_id: 0xB391,
                bus: BusKind::Bluetooth,
                hid_name: "K980".into(),
                uniq: String::new(),
                supports_short: false,
                supports_long: true,
                is_receiver: false,
            },
            meta: Arc::new(devices::DeviceMeta {
                name: "K980".into(),
                kind: "Keyboard".into(),
                protocol: "4.5".into(),
                features: Vec::new(),
            }),
            battery: Some(BatteryInfo {
                percentage: Some(10),
                level_label: Some("Critical"),
                voltage_mv: None,
                charging: ChargingStatus::Discharging,
                rechargeable: None,
                external_power: None,
                source_feature: 0x1004,
            }),
            battery_is_fresh: true,
        };
        let just_now = (1310, std::time::SystemTime::now());
        let point = measured_now(&device, Some(&just_now), 1000).unwrap();
        assert_eq!((point.percent, point.lux), (Some(10), Some(1310)));
        let earlier = (1310, just_now.1 - Duration::from_secs(HISTORY_INTERVAL + 1));
        assert_eq!(measured_now(&device, Some(&earlier), 1000).unwrap().lux, None);
        assert_eq!(measured_now(&device, None, 1000).unwrap().lux, None);

        device.battery_is_fresh = false;
        assert_eq!(measured_now(&device, Some(&just_now), 1000), None);
    }

    #[test]
    fn records_changes_and_a_point_now_and_then() {
        let first = BatteryPoint {
            time: 1000,
            percent: Some(10),
            charging: false,
            lux: None,
        };
        let later = |time| BatteryPoint { time, ..first };
        assert!(is_worth_recording(None, &first));
        assert!(!is_worth_recording(Some(&first), &later(1060)));
        assert!(is_worth_recording(Some(&first), &later(1600)));
        let charged = BatteryPoint {
            percent: Some(15),
            ..later(1060)
        };
        assert!(is_worth_recording(Some(&first), &charged));
    }

    #[test]
    fn retries_back_off_to_the_normal_interval() {
        let delays: Vec<u64> = (0..7).map(|n| retry_delay(n).as_secs()).collect();
        assert_eq!(delays, [2, 4, 8, 16, 32, 60, 60]);
    }
}
