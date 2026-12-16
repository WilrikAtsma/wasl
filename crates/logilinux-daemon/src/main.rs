mod active_window;
mod hotplug;
mod listener;
mod uinput;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::{Notify, RwLock};
use zbus::{interface, object_server::SignalEmitter, zvariant::Type};

use logilinux_hidpp::features::id as feat_id;
use logilinux_hidpp::profiles::{
    load_profile, save_profile, DeviceProfile, GestureMappings, RemapAction,
};
use logilinux_hidpp::settings::DeviceSettingsSnapshot;
use logilinux_hidpp::{
    detect_conflicting_daemons, discover_hidraw_devices, HidppClient, HidppError, HidrawTransport,
    TransportInfo,
};

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct FeatureSnapshot {
    pub index: u8,
    pub id: u16,
    pub name: String,
    pub version: u8,
    pub hidden: bool,
    pub obsolete: bool,
    pub engineering: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct DeviceSnapshot {
    pub id: String,
    pub path: String,
    pub device_idx: u8,
    pub name: String,
    pub kind: String,
    pub bus: String,
    pub protocol: String,
    pub has_battery: bool,
    pub battery_percent: i32,
    pub battery_level: String,
    pub charging_status: String,
    pub external_power: bool,
    pub features: Vec<FeatureSnapshot>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct ConflictSnapshot {
    pub pid: u32,
    pub name: String,
}

#[derive(Default)]
pub struct DaemonState {
    pub devices: Vec<DeviceSnapshot>,
    pub conflicts: Vec<ConflictSnapshot>,
}

fn parse_device_id(id: &str) -> Result<(String, u8), String> {
    let (path, idx_str) = id
        .rsplit_once(':')
        .ok_or_else(|| format!("Invalid device id: {id}"))?;
    let hex = idx_str.strip_prefix("0x").unwrap_or(idx_str);
    let idx = u8::from_str_radix(hex, 16).map_err(|e| e.to_string())?;
    Ok((path.to_string(), idx))
}

fn daemon_feature_cache() -> &'static Mutex<HashMap<String, (Vec<logilinux_hidpp::FeatureEntry>, String)>> {
    static CACHE: OnceLock<Mutex<HashMap<String, (Vec<logilinux_hidpp::FeatureEntry>, String)>>> =
        OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn with_device_client<F, R>(device_id: &str, f: F) -> Result<R, String>
where
    F: FnOnce(&HidppClient<'_, HidrawTransport>, u8, &[logilinux_hidpp::FeatureEntry], &str) -> Result<R, String>,
{
    let (path, idx) = parse_device_id(device_id)?;
    let endpoints = discover_hidraw_devices().map_err(|e| e.to_string())?;
    let ep = endpoints
        .into_iter()
        .find(|e| e.path == path)
        .ok_or_else(|| format!("Device {path} not found"))?;
    let transport = HidrawTransport::open(ep.clone()).map_err(|e| e.to_string())?;
    let client = HidppClient::new(&transport).with_timeout(Duration::from_millis(1200));

    let cached = daemon_feature_cache().lock().unwrap().get(device_id).cloned();
    let (features, name) = if let Some(pair) = cached {
        pair
    } else {
        let features = client.enumerate_features(idx).map_err(|e| e.to_string())?;
        let name = client
            .get_device_name(idx, &features)
            .ok()
            .flatten()
            .filter(|s| !s.is_empty())
            .unwrap_or(ep.hid_name);
        daemon_feature_cache()
            .lock()
            .unwrap()
            .insert(device_id.to_string(), (features.clone(), name.clone()));
        (features, name)
    };
    f(&client, idx, &features, &name)
}

pub fn scan_all_devices() -> Vec<DeviceSnapshot> {
    let Ok(endpoints) = discover_hidraw_devices() else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for ep in endpoints {
        let indices: Vec<u8> = if ep.is_receiver {
            (1..=6).collect()
        } else {
            vec![0xFF]
        };
        probe_endpoint(&ep, &indices, &mut out);
    }
    out
}

fn probe_endpoint(ep: &TransportInfo, indices: &[u8], out: &mut Vec<DeviceSnapshot>) {
    let Ok(transport) = HidrawTransport::open(ep.clone()) else {
        return;
    };
    let client = HidppClient::new(&transport).with_timeout(Duration::from_millis(1500));

    for &idx in indices {
        let (maj, min) = match client.ping(idx) {
            Ok(v) => v,
            Err(HidppError::Timeout { .. }) => {
                std::thread::sleep(Duration::from_millis(120));
                match client.ping(idx) {
                    Ok(v) => v,
                    Err(_) => continue,
                }
            }
            Err(_) => continue,
        };

        let features = client.enumerate_features(idx).unwrap_or_default();
        let name = client
            .get_device_name(idx, &features)
            .ok()
            .flatten()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| ep.hid_name.clone());
        let kind = client
            .get_device_type(idx, &features)
            .ok()
            .flatten()
            .map(|k| k.to_string())
            .unwrap_or_else(|| "Unknown".into());
        let bat = client.get_battery(idx, &features).ok().flatten();

        let feat_snaps = features
            .iter()
            .map(|f| FeatureSnapshot {
                index: f.index,
                id: f.id,
                name: f.name().to_string(),
                version: f.version,
                hidden: f.flags.is_hidden(),
                obsolete: f.flags.is_obsolete(),
                engineering: f.flags.is_engineering(),
            })
            .collect();

        out.push(DeviceSnapshot {
            id: format!("{}:0x{:02X}", ep.path, idx),
            path: ep.path.clone(),
            device_idx: idx,
            name,
            kind,
            bus: ep.bus.to_string(),
            protocol: format!("{maj}.{min}"),
            has_battery: bat.is_some(),
            battery_percent: bat
                .as_ref()
                .and_then(|b| b.percentage)
                .map(i32::from)
                .unwrap_or(-1),
            battery_level: bat
                .as_ref()
                .and_then(|b| b.level_label)
                .unwrap_or("")
                .to_string(),
            charging_status: bat
                .as_ref()
                .map(|b| b.charging.to_string())
                .unwrap_or_else(|| "Unknown".into()),
            external_power: bat.as_ref().and_then(|b| b.external_power).unwrap_or(false),
            features: feat_snaps,
        });
    }
}

pub fn scan_conflicts() -> Vec<ConflictSnapshot> {
    detect_conflicting_daemons()
        .into_iter()
        .map(|c| ConflictSnapshot {
            pid: c.pid,
            name: c.name,
        })
        .collect()
}

pub struct LogiLinuxDbus {
    state: Arc<RwLock<DaemonState>>,
}

#[interface(name = "org.logilinux.Daemon")]
impl LogiLinuxDbus {
    async fn list_devices(&self) -> Vec<DeviceSnapshot> {
        self.state.read().await.devices.clone()
    }

    async fn get_conflicts(&self) -> Vec<ConflictSnapshot> {
        self.state.read().await.conflicts.clone()
    }

    async fn refresh(&self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) -> Vec<DeviceSnapshot> {
        let devices = tokio::task::spawn_blocking(scan_all_devices)
            .await
            .unwrap_or_default();
        let conflicts = tokio::task::spawn_blocking(scan_conflicts)
            .await
            .unwrap_or_default();

        {
            let mut guard = self.state.write().await;
            guard.devices = devices.clone();
            guard.conflicts = conflicts;
        }
        let _ = Self::devices_changed(&emitter).await;
        devices
    }

    async fn get_device_settings(&self, device_id: String) -> zbus::fdo::Result<String> {
        let snap: DeviceSettingsSnapshot = tokio::task::spawn_blocking(move || {
            with_device_client(&device_id, |client, idx, feats, _| {
                Ok(client.read_device_settings(idx, feats))
            })
        })
        .await
        .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?
        .map_err(zbus::fdo::Error::Failed)?;

        serde_json::to_string(&snap).map_err(|e| zbus::fdo::Error::Failed(e.to_string()))
    }

    async fn set_dpi(&self, device_id: String, dpi: u16) -> zbus::fdo::Result<()> {
        tokio::task::spawn_blocking(move || {
            with_device_client(&device_id, |client, idx, feats, name| {
                client.set_dpi(idx, feats, dpi).map_err(|e| e.to_string())?;
                let mut prof = load_profile(name).unwrap_or(DeviceProfile {
                    device_name: name.to_string(),
                    ..Default::default()
                });
                prof.default_settings.dpi = Some(dpi);
                let _ = save_profile(&prof);
                Ok(())
            })
        })
        .await
        .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?
        .map_err(zbus::fdo::Error::Failed)
    }

    async fn set_smart_shift(
        &self,
        device_id: String,
        ratchet: bool,
        threshold: u8,
    ) -> zbus::fdo::Result<()> {
        tokio::task::spawn_blocking(move || {
            with_device_client(&device_id, |client, idx, feats, name| {
                client
                    .set_smart_shift(idx, feats, ratchet, threshold)
                    .map_err(|e| e.to_string())?;
                let mut prof = load_profile(name).unwrap_or(DeviceProfile {
                    device_name: name.to_string(),
                    ..Default::default()
                });
                prof.default_settings.smart_shift_ratchet = Some(ratchet);
                prof.default_settings.smart_shift_threshold = Some(threshold);
                let _ = save_profile(&prof);
                Ok(())
            })
        })
        .await
        .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?
        .map_err(zbus::fdo::Error::Failed)
    }

    async fn set_hires_wheel(
        &self,
        device_id: String,
        hires: bool,
        invert: bool,
    ) -> zbus::fdo::Result<()> {
        tokio::task::spawn_blocking(move || {
            with_device_client(&device_id, |client, idx, feats, name| {
                client
                    .set_hires_wheel(idx, feats, hires, invert)
                    .map_err(|e| e.to_string())?;
                let mut prof = load_profile(name).unwrap_or(DeviceProfile {
                    device_name: name.to_string(),
                    ..Default::default()
                });
                prof.default_settings.hires_wheel = Some(hires);
                prof.default_settings.invert_scroll = Some(invert);
                let _ = save_profile(&prof);
                Ok(())
            })
        })
        .await
        .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?
        .map_err(zbus::fdo::Error::Failed)
    }

    async fn set_thumb_wheel(
        &self,
        device_id: String,
        divert: bool,
        invert: bool,
    ) -> zbus::fdo::Result<()> {
        tokio::task::spawn_blocking(move || {
            with_device_client(&device_id, |client, idx, feats, name| {
                client
                    .set_thumb_wheel(idx, feats, divert, invert)
                    .map_err(|e| e.to_string())?;
                let mut prof = load_profile(name).unwrap_or(DeviceProfile {
                    device_name: name.to_string(),
                    ..Default::default()
                });
                prof.default_settings.invert_thumb_wheel = Some(invert);
                let _ = save_profile(&prof);
                Ok(())
            })
        })
        .await
        .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?
        .map_err(zbus::fdo::Error::Failed)
    }

    async fn set_gesture_mappings(
        &self,
        device_id: String,
        gestures_json: String,
    ) -> zbus::fdo::Result<()> {
        let gestures: GestureMappings = serde_json::from_str(&gestures_json)
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
        let any_active = gestures.tap.is_some()
            || gestures.up.is_some()
            || gestures.down.is_some()
            || gestures.left.is_some()
            || gestures.right.is_some();

        tokio::task::spawn_blocking(move || {
            with_device_client(&device_id, |client, idx, feats, name| {
                client
                    .set_control_divert_ex(idx, feats, 195, any_active, any_active)
                    .map_err(|e| e.to_string())?;
                let mut prof = load_profile(name).unwrap_or(DeviceProfile {
                    device_name: name.to_string(),
                    ..Default::default()
                });
                prof.default_settings.gestures = gestures;
                let _ = save_profile(&prof);
                Ok(())
            })
        })
        .await
        .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?
        .map_err(zbus::fdo::Error::Failed)
    }

    async fn set_fn_inversion(&self, device_id: String, inverted: bool) -> zbus::fdo::Result<()> {
        tokio::task::spawn_blocking(move || {
            with_device_client(&device_id, |client, idx, feats, name| {
                client
                    .set_fn_inversion(idx, feats, inverted)
                    .map_err(|e| e.to_string())?;
                let mut prof = load_profile(name).unwrap_or(DeviceProfile {
                    device_name: name.to_string(),
                    ..Default::default()
                });
                prof.default_settings.fn_inverted = Some(inverted);
                let _ = save_profile(&prof);
                Ok(())
            })
        })
        .await
        .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?
        .map_err(zbus::fdo::Error::Failed)
    }

    async fn set_os_platform(&self, device_id: String, platform_idx: u8) -> zbus::fdo::Result<()> {
        tokio::task::spawn_blocking(move || {
            with_device_client(&device_id, |client, idx, feats, name| {
                client
                    .set_os_platform(idx, feats, platform_idx)
                    .map_err(|e| e.to_string())?;
                let mut prof = load_profile(name).unwrap_or(DeviceProfile {
                    device_name: name.to_string(),
                    ..Default::default()
                });
                prof.default_settings.os_platform = Some(platform_idx);
                let _ = save_profile(&prof);
                Ok(())
            })
        })
        .await
        .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?
        .map_err(zbus::fdo::Error::Failed)
    }

    async fn set_current_host(&self, device_id: String, host_idx: u8) -> zbus::fdo::Result<()> {
        tokio::task::spawn_blocking(move || {
            with_device_client(&device_id, |client, idx, feats, _| {
                client
                    .set_current_host(idx, feats, host_idx)
                    .map_err(|e| e.to_string())
            })
        })
        .await
        .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?
        .map_err(zbus::fdo::Error::Failed)
    }

    async fn set_control_remap(
        &self,
        device_id: String,
        cid: u16,
        action_json: String,
    ) -> zbus::fdo::Result<()> {
        let action: RemapAction = serde_json::from_str(&action_json)
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
        let divert = !matches!(action, RemapAction::Default);

        tokio::task::spawn_blocking(move || {
            with_device_client(&device_id, |client, idx, feats, name| {
                client
                    .set_control_divert(idx, feats, cid, divert)
                    .map_err(|e| e.to_string())?;
                let mut prof = load_profile(name).unwrap_or(DeviceProfile {
                    device_name: name.to_string(),
                    ..Default::default()
                });
                prof.default_settings.remaps.insert(cid, action);
                let _ = save_profile(&prof);
                Ok(())
            })
        })
        .await
        .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?
        .map_err(zbus::fdo::Error::Failed)
    }

    async fn test_uinput_action(&self, action_json: String) -> zbus::fdo::Result<()> {
        let action: RemapAction = serde_json::from_str(&action_json)
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
        tokio::task::spawn_blocking(move || {
            let mut vdev = uinput::VirtualInput::open().map_err(|e| e.to_string())?;
            vdev.execute_action(&action);
            Ok::<(), String>(())
        })
        .await
        .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?
        .map_err(zbus::fdo::Error::Failed)
    }

    #[zbus(signal)]
    async fn devices_changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let initial_devices = tokio::task::spawn_blocking(scan_all_devices).await?;
    let initial_conflicts = tokio::task::spawn_blocking(scan_conflicts).await?;

    if !initial_conflicts.is_empty() {
        let names: Vec<String> = initial_conflicts
            .iter()
            .map(|c| format!("{} ({})", c.name, c.pid))
            .collect();
        eprintln!("WARNING: Conflicting daemon(s) detected: {}", names.join(", "));
    }

    let state = Arc::new(RwLock::new(DaemonState {
        devices: initial_devices.clone(),
        conflicts: initial_conflicts,
    }));

    let mut active_listeners: HashSet<String> = HashSet::new();
    for dev in &initial_devices {
        let dev_id = dev.id.clone();
        let _ = tokio::task::spawn_blocking(move || {
            let _ = with_device_client(&dev_id, |c, idx, f, name| {
                c.apply_saved_profile(idx, f, name);
                Ok(())
            });
        })
        .await;
        if let Some(reprog) = dev.features.iter().find(|f| f.id == feat_id::REPROG_CONTROLS_V4) {
            active_listeners.insert(dev.id.clone());
            listener::spawn_device_listener(
                dev.path.clone(),
                dev.name.clone(),
                dev.device_idx,
                reprog.index,
            );
        }
    }

    let conn = zbus::connection::Builder::session()?
        .name("org.logilinux.Daemon")?
        .serve_at(
            "/org/logilinux/Daemon",
            LogiLinuxDbus {
                state: Arc::clone(&state),
            },
        )?
        .build()
        .await?;

    println!("logilinuxd listening on session D-Bus (org.logilinux.Daemon)");

    let hotplug_notify = Arc::new(Notify::new());
    hotplug::spawn_hidraw_hotplug_monitor(Arc::clone(&hotplug_notify));

    // Event-driven hot-plug + periodic battery/active-window refresh loop
    let bg_state = Arc::clone(&state);
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(10));
        let mut last_app: Option<String> = None;
        interval.tick().await;
        loop {
            tokio::select! {
                _ = interval.tick() => {}
                _ = hotplug_notify.notified() => {}
            }
            let devices = tokio::task::spawn_blocking(scan_all_devices)
                .await
                .unwrap_or_default();
            let conflicts = tokio::task::spawn_blocking(scan_conflicts)
                .await
                .unwrap_or_default();
            let active_app = tokio::task::spawn_blocking(active_window::detect_active_app)
                .await
                .ok()
                .flatten();

            for dev in &devices {
                if !active_listeners.contains(&dev.id) {
                    if let Some(reprog) =
                        dev.features.iter().find(|f| f.id == feat_id::REPROG_CONTROLS_V4)
                    {
                        active_listeners.insert(dev.id.clone());
                        listener::spawn_device_listener(
                            dev.path.clone(),
                            dev.name.clone(),
                            dev.device_idx,
                            reprog.index,
                        );
                    }
                }
            }

            if active_app != last_app {
                if let Some(ref app) = active_app {
                    for dev in &devices {
                        if let Some(prof) = load_profile(&dev.name) {
                            if let Some(rule) = prof
                                .app_rules
                                .iter()
                                .find(|r| app.to_lowercase().contains(&r.app_match.to_lowercase()))
                            {
                                let dev_id = dev.id.clone();
                                let dpi = rule.settings.dpi;
                                let fn_inv = rule.settings.fn_inverted;
                                let _ = tokio::task::spawn_blocking(move || {
                                    let _ = with_device_client(&dev_id, |c, idx, f, _| {
                                        if let Some(d) = dpi {
                                            let _ = c.set_dpi(idx, f, d);
                                        }
                                        if let Some(inv) = fn_inv {
                                            let _ = c.set_fn_inversion(idx, f, inv);
                                        }
                                        Ok(())
                                    });
                                })
                                .await;
                            }
                        }
                    }
                }
                last_app = active_app;
            }

            let changed = {
                let mut guard = bg_state.write().await;
                let changed = guard.devices.len() != devices.len()
                    || guard.devices.iter().zip(&devices).any(|(a, b)| {
                        a.id != b.id
                            || a.battery_percent != b.battery_percent
                            || a.charging_status != b.charging_status
                            || a.external_power != b.external_power
                    });
                guard.devices = devices;
                guard.conflicts = conflicts;
                changed
            };

            if changed {
                if let Ok(iface_ref) = conn
                    .object_server()
                    .interface::<_, LogiLinuxDbus>("/org/logilinux/Daemon")
                    .await
                {
                    let _ = LogiLinuxDbus::devices_changed(iface_ref.signal_emitter()).await;
                }
            }
        }
    });

    std::future::pending::<()>().await;
    Ok(())
}
