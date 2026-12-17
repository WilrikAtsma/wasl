//! Finding devices and changing their settings, shared by the daemon and the desktop app.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::backup::DeviceBackup;
use crate::client::{BatteryInfo, ChargingStatus, HidppClient};
use crate::error::{HidppError, Result};
use crate::features::{id, FeatureEntry};
use crate::hidraw::{discover_hidraw_devices, HidrawTransport};
use crate::profiles::{
    backups_dir, file_slug, read_profile, update_profile, write_atomic, GestureMappings,
    ProfileSettings, RemapAction, GESTURE_BUTTON_CID,
};
use crate::settings::{ControlInfo, DeviceSettingsSnapshot};
use crate::transport::TransportInfo;

type LiveClient<'a> = HidppClient<'a, HidrawTransport>;

const REQUEST_TIMEOUT: Duration = Duration::from_millis(1200);
/// How long a battery that is not charging must stay a bit higher before that is believed.
const RISE_HOLD: Duration = Duration::from_secs(10 * 60);

/// One connection of one device. A device that reconnects gets a new key.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DeviceKey {
    pub instance: String,
    pub device_idx: u8,
}

/// What a device told us about itself. It cannot change while the device stays connected.
#[derive(Debug, Clone)]
pub struct DeviceMeta {
    pub name: String,
    pub kind: String,
    pub protocol: String,
    pub features: Vec<FeatureEntry>,
}

impl DeviceMeta {
    pub fn feature_index(&self, feature_id: u16) -> Option<u8> {
        self.features
            .iter()
            .find(|f| f.id == feature_id)
            .map(|f| f.index)
    }

    /// The feature that sends a message when the battery changes. Same order as `get_battery`.
    pub fn battery_index(&self) -> Option<u8> {
        [id::UNIFIED_BATTERY, id::BATTERY_LEVEL_STATUS, id::BATTERY_VOLTAGE]
            .into_iter()
            .find_map(|feature| self.feature_index(feature))
    }
}

#[derive(Debug, Clone)]
pub struct ScannedDevice {
    /// `/dev/hidrawN:0xII`, the ID used by the D-Bus API and the app.
    pub id: String,
    pub key: DeviceKey,
    pub endpoint: TransportInfo,
    pub meta: Arc<DeviceMeta>,
    pub battery: Option<BatteryInfo>,
    /// False when the device was asleep and `battery` is the last known state.
    pub battery_is_fresh: bool,
}

#[derive(Debug, Default)]
pub struct ScanReport {
    pub devices: Vec<ScannedDevice>,
    /// A connected device did not answer properly yet, so scanning again soon is worthwhile.
    pub incomplete: bool,
}

#[derive(Clone)]
struct Known {
    meta: Arc<DeviceMeta>,
    battery: Option<BatteryInfo>,
    /// Since when the device reports a bit more than `battery`. See `without_flips`.
    rising_since: Option<Instant>,
}

/// A K980 reports steps of 5% and flips between two of them: 10, 15, 10 within a minute. Without a
/// charger a battery does not go up, so a small rise counts only once it has lasted. Sunlight is
/// slow enough to wait for that: the keyboard says "discharging" then too.
fn without_flips(
    shown: Option<&BatteryInfo>,
    new: BatteryInfo,
    rising_since: &mut Option<Instant>,
    now: Instant,
) -> BatteryInfo {
    let shown = shown.filter(|shown| {
        new.charging == ChargingStatus::Discharging
            && matches!((shown.percentage, new.percentage), (Some(old), Some(new)) if new > old && new - old <= 5)
    });
    let Some(shown) = shown else {
        *rising_since = None;
        return new;
    };
    if now.duration_since(*rising_since.get_or_insert(now)) >= RISE_HOLD {
        *rising_since = None;
        return new;
    }
    BatteryInfo {
        percentage: shown.percentage,
        level_label: shown.level_label,
        ..new
    }
}

fn known_devices() -> &'static Mutex<HashMap<DeviceKey, Known>> {
    static KNOWN: OnceLock<Mutex<HashMap<DeviceKey, Known>>> = OnceLock::new();
    KNOWN.get_or_init(Default::default)
}

fn recall(key: &DeviceKey) -> Option<Known> {
    known_devices().lock().unwrap().get(key).cloned()
}

pub fn parse_device_id(id: &str) -> std::result::Result<(String, u8), String> {
    let (path, idx_str) = id
        .rsplit_once(':')
        .ok_or_else(|| format!("Invalid device id: {id}"))?;
    let hex = idx_str.strip_prefix("0x").unwrap_or(idx_str);
    let idx = u8::from_str_radix(hex, 16).map_err(|e| e.to_string())?;
    Ok((path.to_string(), idx))
}

/// Ask a device for its name, type and feature table (about 40 requests), once per connection.
fn identify(client: &LiveClient<'_>, ep: &TransportInfo, key: &DeviceKey) -> Result<Known> {
    if let Some(known) = recall(key) {
        return Ok(known);
    }
    let idx = key.device_idx;
    let (major, minor) = match client.ping(idx) {
        Err(HidppError::Timeout { .. }) => {
            std::thread::sleep(Duration::from_millis(100));
            client.ping(idx)?
        }
        other => other?,
    };
    let features = client.enumerate_features(idx)?;

    // Profiles are stored by name. If reading it timed out, fail instead of remembering the
    // fallback, which would look like a device without saved settings.
    let name = match client.get_device_name(idx, &features) {
        Err(e) if e.is_transient() => return Err(e),
        other => other.ok().flatten(),
    };
    let kind = client.get_device_type(idx, &features).ok().flatten();

    let known = Known {
        meta: Arc::new(DeviceMeta {
            name: name
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| ep.hid_name.clone()),
            kind: kind.map_or_else(|| "Unknown".into(), |k| k.to_string()),
            protocol: format!("{major}.{minor}"),
            features,
        }),
        battery: None,
        rising_since: None,
    };
    known_devices()
        .lock()
        .unwrap()
        .insert(key.clone(), known.clone());
    Ok(known)
}

fn scan_endpoint(ep: &TransportInfo) -> ScanReport {
    let mut report = ScanReport::default();
    let transport = match HidrawTransport::open(ep.clone()) {
        Ok(t) => t,
        Err(e) => {
            report.incomplete = e.is_transient();
            return report;
        }
    };
    let client = HidppClient::new(&transport).with_timeout(REQUEST_TIMEOUT);

    let slots = if ep.is_receiver { 1..=6 } else { 0xFF..=0xFF };
    for idx in slots {
        let key = DeviceKey {
            instance: ep.instance.clone(),
            device_idx: idx,
        };
        // A receiver stays connected while its devices come and go, and a slot can be paired with
        // another device, so an offline slot is forgotten.
        if ep.is_receiver && recall(&key).is_some() && client.ping(idx).is_err() {
            known_devices().lock().unwrap().remove(&key);
            continue;
        }

        let mut known = match identify(&client, ep, &key) {
            Ok(known) => known,
            Err(e) => {
                // Empty receiver slots are normal; a direct connection should have answered.
                report.incomplete |= !ep.is_receiver && e.is_transient();
                continue;
            }
        };

        // A sleeping device does not answer: keep showing the last known level.
        let answer = client.get_battery(idx, &known.meta.features);
        let battery_is_fresh = answer.is_ok();
        let battery = match answer {
            Ok(Some(new)) => Some(without_flips(
                known.battery.as_ref(),
                new,
                &mut known.rising_since,
                Instant::now(),
            )),
            Ok(None) => None,
            Err(_) => known.battery,
        };
        if let Some(entry) = known_devices().lock().unwrap().get_mut(&key) {
            entry.battery = battery.clone();
            entry.rising_since = known.rising_since;
        }

        report.devices.push(ScannedDevice {
            id: format!("{}:0x{:02X}", ep.path, idx),
            key,
            endpoint: ep.clone(),
            meta: known.meta,
            battery,
            battery_is_fresh,
        });
    }
    report
}

/// List connected devices with their battery. Only new connections are asked to identify themselves.
pub fn scan() -> ScanReport {
    let Ok(endpoints) = discover_hidraw_devices() else {
        return ScanReport::default();
    };
    known_devices()
        .lock()
        .unwrap()
        .retain(|key, _| endpoints.iter().any(|ep| ep.instance == key.instance));

    let reports: Vec<ScanReport> = std::thread::scope(|s| {
        let handles: Vec<_> = endpoints
            .iter()
            .map(|ep| s.spawn(move || scan_endpoint(ep)))
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or_default())
            .collect()
    });

    let mut all = ScanReport::default();
    for report in reports {
        all.devices.extend(report.devices);
        all.incomplete |= report.incomplete;
    }
    all
}

/// Logitech devices that are connected but that this user may not open (missing udev rule).
pub fn inaccessible_devices() -> Vec<String> {
    discover_hidraw_devices()
        .unwrap_or_default()
        .into_iter()
        .filter(|ep| {
            matches!(
                HidrawTransport::open(ep.clone()),
                Err(HidppError::PermissionDenied { .. })
            )
        })
        .map(|ep| ep.hid_name)
        .collect()
}

pub fn with_device<R>(
    device_id: &str,
    f: impl FnOnce(&LiveClient<'_>, u8, &DeviceMeta) -> std::result::Result<R, String>,
) -> std::result::Result<R, String> {
    let (path, idx) = parse_device_id(device_id)?;
    let ep = discover_hidraw_devices()
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|e| e.path == path)
        .ok_or_else(|| format!("Device {path} not found"))?;
    let key = DeviceKey {
        instance: ep.instance.clone(),
        device_idx: idx,
    };
    let transport = HidrawTransport::open(ep.clone()).map_err(|e| e.to_string())?;
    let client = HidppClient::new(&transport).with_timeout(REQUEST_TIMEOUT);
    let known = identify(&client, &ep, &key).map_err(|e| e.to_string())?;
    f(&client, idx, &known.meta)
}

/// Write a device's saved profile to it. Call this once per connection.
pub fn apply_saved_profile(device: &ScannedDevice) -> Result<()> {
    // A damaged profile cannot be applied and retrying will not help
    let Some(profile) = crate::profiles::load_profile(&device.meta.name) else {
        return Ok(());
    };
    let transport = HidrawTransport::open(device.endpoint.clone())?;
    HidppClient::new(&transport)
        .with_timeout(REQUEST_TIMEOUT)
        .apply_profile(
            device.key.device_idx,
            &device.meta.features,
            &profile.default_settings,
        )
}

/// Give remapped keys and the gesture button back to the desktop.
pub fn release_controls(device: &ScannedDevice, s: &ProfileSettings) -> Result<()> {
    let gesture = [GESTURE_BUTTON_CID];
    let mut diverted = s.remaps.keys().chain(&gesture).filter(|&&cid| s.diverts(cid));
    let transport = HidrawTransport::open(device.endpoint.clone())?;
    let client = HidppClient::new(&transport).with_timeout(REQUEST_TIMEOUT);
    diverted.try_for_each(|&cid| {
        client.set_control_divert(device.key.device_idx, &device.meta.features, cid, false)
    })
}

/// Write a setting to the device, then remember it in the device's profile.
fn change(
    device_id: &str,
    write: impl FnOnce(&LiveClient<'_>, u8, &[FeatureEntry]) -> Result<()>,
    remember: impl FnOnce(&mut ProfileSettings),
) -> std::result::Result<(), String> {
    with_device(device_id, |client, idx, meta| {
        write(client, idx, &meta.features).map_err(|e| e.to_string())?;
        update_profile(&meta.name, |p| remember(&mut p.default_settings))
            .map(|_| ())
            .map_err(|e| format!("Changed on the device, but not saved. {e}"))
    })
}

pub fn read_settings(device_id: &str) -> std::result::Result<DeviceSettingsSnapshot, String> {
    with_device(device_id, |client, idx, meta| {
        Ok(client.read_device_settings(idx, &meta.features))
    })
}

pub fn read_controls(device_id: &str) -> std::result::Result<Vec<ControlInfo>, String> {
    with_device(device_id, |client, idx, meta| {
        client
            .get_reprog_controls(idx, &meta.features)
            .map_err(|e| e.to_string())
    })
}

pub fn set_dpi(device_id: &str, dpi: u16) -> std::result::Result<(), String> {
    change(
        device_id,
        |c, idx, f| c.set_dpi(idx, f, dpi),
        |s| s.dpi = Some(dpi),
    )
}

pub fn set_smart_shift(
    device_id: &str,
    ratchet: bool,
    threshold: u8,
) -> std::result::Result<(), String> {
    change(
        device_id,
        |c, idx, f| c.set_smart_shift(idx, f, ratchet, threshold),
        |s| {
            s.smart_shift_ratchet = Some(ratchet);
            s.smart_shift_threshold = Some(threshold);
        },
    )
}

pub fn set_hires_wheel(
    device_id: &str,
    hires: bool,
    invert: bool,
) -> std::result::Result<(), String> {
    change(
        device_id,
        |c, idx, f| c.set_hires_wheel(idx, f, hires, invert),
        |s| {
            s.hires_wheel = Some(hires);
            s.invert_scroll = Some(invert);
        },
    )
}

pub fn set_thumb_wheel(
    device_id: &str,
    divert: bool,
    invert: bool,
) -> std::result::Result<(), String> {
    change(
        device_id,
        |c, idx, f| c.set_thumb_wheel(idx, f, divert, invert),
        |s| s.invert_thumb_wheel = Some(invert),
    )
}

pub fn set_fn_inversion(device_id: &str, inverted: bool) -> std::result::Result<(), String> {
    change(
        device_id,
        |c, idx, f| c.set_fn_inversion(idx, f, inverted),
        |s| s.fn_inverted = Some(inverted),
    )
}

pub fn set_os_platform(device_id: &str, platform_idx: u8) -> std::result::Result<(), String> {
    change(
        device_id,
        |c, idx, f| c.set_os_platform(idx, f, platform_idx),
        |s| s.os_platform = Some(platform_idx),
    )
}

pub fn set_current_host(device_id: &str, host_idx: u8) -> std::result::Result<(), String> {
    with_device(device_id, |client, idx, meta| {
        client
            .set_current_host(idx, &meta.features, host_idx)
            .map_err(|e| e.to_string())
    })
}

pub fn set_control_remap(
    device_id: &str,
    cid: u16,
    action: RemapAction,
) -> std::result::Result<(), String> {
    if cid == GESTURE_BUTTON_CID {
        return Err("The gesture button is configured through its gestures".into());
    }
    let divert = !matches!(action, RemapAction::Default);
    change(
        device_id,
        |c, idx, f| c.set_control_divert(idx, f, cid, divert),
        |s| {
            s.remaps.insert(cid, action);
        },
    )
}

pub fn set_gesture_mappings(
    device_id: &str,
    gestures: GestureMappings,
) -> std::result::Result<(), String> {
    let active = gestures.is_active();
    change(
        device_id,
        |c, idx, f| c.set_control_divert_ex(idx, f, GESTURE_BUTTON_CID, active, active),
        |s| s.gestures = gestures,
    )
}

fn backup_path(device_name: &str, suffix: &str) -> PathBuf {
    backups_dir().join(format!("{}.{suffix}.json", file_slug(device_name)))
}

fn write_backup(
    client: &LiveClient<'_>,
    idx: u8,
    meta: &DeviceMeta,
    suffix: &str,
) -> std::result::Result<PathBuf, String> {
    let mut settings = client.read_device_settings(idx, &meta.features);
    settings.controls = client
        .get_reprog_controls(idx, &meta.features)
        .unwrap_or_default();
    let profile = read_profile(&meta.name).map_err(|e| e.to_string())?;

    let path = backup_path(&meta.name, suffix);
    serde_json::to_string_pretty(&DeviceBackup::new(settings, profile))
        .map_err(|e| e.to_string())
        .and_then(|json| write_atomic(&path, &json).map_err(|e| e.to_string()))
        .map_err(|e| format!("Cannot write backup {}: {e}", path.display()))?;
    Ok(path)
}

pub fn backup(device_id: &str) -> std::result::Result<PathBuf, String> {
    with_device(device_id, |client, idx, meta| {
        write_backup(client, idx, meta, "backup")
    })
}

/// Restore the last backup. Changes nothing unless a readable backup exists, and first saves the
/// current state next to it as `<device>.before-restore.json`.
pub fn restore(device_id: &str) -> std::result::Result<(), String> {
    with_device(device_id, |client, idx, meta| {
        let path = backup_path(&meta.name, "backup");
        let raw = fs::read_to_string(&path)
            .map_err(|e| format!("No backup to restore at {}: {e}", path.display()))?;
        let backup = DeviceBackup::parse(&raw)
            .map_err(|e| format!("Backup {} is damaged: {e}", path.display()))?;
        write_backup(client, idx, meta, "before-restore")?;

        let profile = update_profile(&meta.name, |p| {
            *p = backup.restored_profile(&meta.name, Some(p.clone()));
        })
        .map_err(|e| e.to_string())?;
        write_restored(client, idx, &meta.features, &backup, &profile.default_settings)
            .map_err(|e| format!("Restore stopped halfway, try again. {e}"))
    })
}

fn write_restored(
    client: &LiveClient<'_>,
    idx: u8,
    features: &[FeatureEntry],
    backup: &DeviceBackup,
    profile: &ProfileSettings,
) -> Result<()> {
    let s = &backup.settings;
    if let Some(dpi) = &s.dpi {
        client.set_dpi(idx, features, dpi.current)?;
    }
    if let Some(ss) = &s.smart_shift {
        client.set_smart_shift(idx, features, ss.ratchet_mode, ss.auto_disengage)?;
    }
    if let Some(hw) = &s.hires_wheel {
        client.set_hires_wheel(idx, features, hw.hires, hw.invert)?;
    }
    if let Some(tw) = backup.thumb_wheel() {
        client.set_thumb_wheel(idx, features, false, tw.invert)?;
    }
    if let Some(inverted) = s.fn_inverted {
        client.set_fn_inversion(idx, features, inverted)?;
    }
    if let Some(platform) = s.os_platform {
        client.set_os_platform(idx, features, platform)?;
    }
    client.apply_profile(idx, features, profile)?;

    // Also hand back keys that were remapped until now but are not in the restored profile
    if features.iter().any(|f| f.id == id::REPROG_CONTROLS_V4) {
        for control in client.get_reprog_controls(idx, features)? {
            if control.is_divertable() && control.diverted != profile.diverts(control.cid) {
                client.sync_divert(idx, features, control.cid, profile)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_device_ids() {
        assert_eq!(
            parse_device_id("/dev/hidraw4:0xFF").unwrap(),
            ("/dev/hidraw4".to_string(), 0xFF)
        );
        assert!(parse_device_id("/dev/hidraw4").is_err());
        assert!(parse_device_id("/dev/hidraw4:0xZZ").is_err());
    }

    #[test]
    fn battery_does_not_flip_up_without_a_charger() {
        let reading = |percent, charging| BatteryInfo {
            percentage: Some(percent),
            level_label: None,
            voltage_mv: None,
            charging,
            rechargeable: None,
            external_power: None,
            source_feature: id::UNIFIED_BATTERY,
        };
        let start = Instant::now();
        let minutes = |m: u64| start + Duration::from_secs(m * 60);
        let mut rising = None;
        let mut shown: Option<BatteryInfo> = None;
        let mut read = |m, percent, charging| {
            let new = reading(percent, charging);
            let next = without_flips(shown.as_ref(), new, &mut rising, minutes(m));
            shown = Some(next.clone());
            next.percentage.unwrap()
        };
        use ChargingStatus::{Charging, Discharging};

        assert_eq!(read(0, 15, Discharging), 15);
        assert_eq!(read(1, 10, Discharging), 10); // a drop counts right away
        assert_eq!(read(2, 15, Discharging), 10);
        assert_eq!(read(3, 10, Discharging), 10);
        assert_eq!(read(8, 15, Discharging), 10);
        assert_eq!(read(17, 15, Discharging), 10); // 9 minutes
        assert_eq!(read(18, 15, Discharging), 15); // it lasted: charged by light
        assert_eq!(read(19, 16, Charging), 16);
        assert_eq!(read(20, 80, Discharging), 80); // charged elsewhere
    }
}
