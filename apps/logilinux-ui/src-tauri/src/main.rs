#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

#[derive(Clone)]
struct CachedDeviceMeta {
    name: String,
    kind: String,
    protocol: String,
    features: Vec<FeatureEntry>,
}

fn device_cache() -> &'static Mutex<HashMap<String, CachedDeviceMeta>> {
    static CACHE: OnceLock<Mutex<HashMap<String, CachedDeviceMeta>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

use serde::{Deserialize, Serialize};
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    Manager, WindowEvent,
};
use zbus::{proxy, zvariant::Type};

use logilinux_hidpp::profiles::{
    load_profile, profiles_dir, save_profile, AppProfileRule, DeviceProfile, GestureMappings,
    ProfileSettings, RemapAction,
};
use logilinux_hidpp::settings::DeviceSettingsSnapshot;
use logilinux_hidpp::{
    detect_conflicting_daemons, discover_hidraw_devices, FeatureEntry, HidppClient, HidppError,
    HidrawTransport, TransportInfo,
};

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct FeatureView {
    pub index: u8,
    pub id: u16,
    pub name: String,
    pub version: u8,
    pub hidden: bool,
    pub obsolete: bool,
    pub engineering: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct DeviceView {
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
    pub features: Vec<FeatureView>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct ConflictView {
    pub pid: u32,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardPayload {
    pub daemon_connected: bool,
    pub devices: Vec<DeviceView>,
    pub conflicts: Vec<ConflictView>,
}

#[proxy(
    interface = "org.logilinux.Daemon",
    default_service = "org.logilinux.Daemon",
    default_path = "/org/logilinux/Daemon"
)]
trait LogiLinuxDaemon {
    async fn list_devices(&self) -> zbus::Result<Vec<DeviceView>>;
    async fn get_conflicts(&self) -> zbus::Result<Vec<ConflictView>>;
    async fn refresh(&self) -> zbus::Result<Vec<DeviceView>>;
    async fn get_device_settings(&self, device_id: &str) -> zbus::Result<String>;
    async fn set_dpi(&self, device_id: &str, dpi: u16) -> zbus::Result<()>;
    async fn set_smart_shift(&self, device_id: &str, ratchet: bool, threshold: u8) -> zbus::Result<()>;
    async fn set_hires_wheel(&self, device_id: &str, hires: bool, invert: bool) -> zbus::Result<()>;
    async fn set_thumb_wheel(&self, device_id: &str, divert: bool, invert: bool) -> zbus::Result<()>;
    async fn set_gesture_mappings(&self, device_id: &str, gestures_json: &str) -> zbus::Result<()>;
    async fn set_fn_inversion(&self, device_id: &str, inverted: bool) -> zbus::Result<()>;
    async fn set_os_platform(&self, device_id: &str, platform_idx: u8) -> zbus::Result<()>;
    async fn set_current_host(&self, device_id: &str, host_idx: u8) -> zbus::Result<()>;
    async fn set_control_remap(&self, device_id: &str, cid: u16, action_json: &str) -> zbus::Result<()>;
}

fn parse_device_id(id: &str) -> Result<(String, u8), String> {
    let (path, idx_str) = id
        .rsplit_once(':')
        .ok_or_else(|| format!("Invalid device id: {id}"))?;
    let hex = idx_str.strip_prefix("0x").unwrap_or(idx_str);
    let idx = u8::from_str_radix(hex, 16).map_err(|e| e.to_string())?;
    Ok((path.to_string(), idx))
}

fn with_direct_client<F, R>(device_id: &str, f: F) -> Result<R, String>
where
    F: FnOnce(&HidppClient<'_, HidrawTransport>, u8, &[FeatureEntry], &str) -> Result<R, String>,
{
    let (path, idx) = parse_device_id(device_id)?;
    let endpoints = discover_hidraw_devices().map_err(|e| e.to_string())?;
    let ep = endpoints
        .into_iter()
        .find(|e| e.path == path)
        .ok_or_else(|| format!("Device {path} not found"))?;
    let transport = HidrawTransport::open(ep.clone()).map_err(|e| e.to_string())?;
    let client = HidppClient::new(&transport).with_timeout(Duration::from_millis(1200));

    let cached = device_cache().lock().unwrap().get(device_id).cloned();
    let (features, name) = if let Some(meta) = cached {
        (meta.features, meta.name)
    } else {
        let features = client.enumerate_features(idx).map_err(|e| e.to_string())?;
        let name = client
            .get_device_name(idx, &features)
            .ok()
            .flatten()
            .filter(|s| !s.is_empty())
            .unwrap_or(ep.hid_name);
        (features, name)
    };
    f(&client, idx, &features, &name)
}

fn direct_scan_devices() -> Vec<DeviceView> {
    let Ok(endpoints) = discover_hidraw_devices() else {
        return Vec::new();
    };
    let mut results: Vec<Vec<DeviceView>> = std::thread::scope(|s| {
        let handles: Vec<_> = endpoints
            .into_iter()
            .map(|ep| {
                s.spawn(move || {
                    let mut local = Vec::new();
                    let indices: Vec<u8> = if ep.is_receiver {
                        (1..=6).collect()
                    } else {
                        vec![0xFF]
                    };
                    probe_endpoint(&ep, &indices, &mut local);
                    local
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or_default())
            .collect()
    });
    let mut out = Vec::new();
    for r in results.drain(..) {
        out.extend(r);
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

fn probe_endpoint(ep: &TransportInfo, indices: &[u8], out: &mut Vec<DeviceView>) {
    let Ok(transport) = HidrawTransport::open(ep.clone()) else {
        return;
    };
    let client = HidppClient::new(&transport).with_timeout(Duration::from_millis(1200));

    for &idx in indices {
        let dev_key = format!("{}:0x{:02X}", ep.path, idx);
        let cached = device_cache().lock().unwrap().get(&dev_key).cloned();

        let (maj_min, features, name, kind) = if let Some(meta) = cached {
            (meta.protocol, meta.features, meta.name, meta.kind)
        } else {
            let (maj, min) = match client.ping(idx) {
                Ok(v) => v,
                Err(HidppError::Timeout { .. }) => {
                    std::thread::sleep(Duration::from_millis(100));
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
            let proto = format!("{maj}.{min}");

            if !features.is_empty() {
                device_cache().lock().unwrap().insert(
                    dev_key.clone(),
                    CachedDeviceMeta {
                        name: name.clone(),
                        kind: kind.clone(),
                        protocol: proto.clone(),
                        features: features.clone(),
                    },
                );
            }
            (proto, features, name, kind)
        };

        static APPLIED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
        let applied = APPLIED.get_or_init(|| Mutex::new(HashSet::new()));
        if applied.lock().unwrap().insert(dev_key.clone()) {
            client.apply_saved_profile(idx, &features, &name);
        }

        let bat = client.get_battery(idx, &features).ok().flatten();

        out.push(DeviceView {
            id: dev_key,
            path: ep.path.clone(),
            device_idx: idx,
            name,
            kind,
            bus: ep.bus.to_string(),
            protocol: maj_min,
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
            features: features
                .iter()
                .map(|f| FeatureView {
                    index: f.index,
                    id: f.id,
                    name: f.name().to_string(),
                    version: f.version,
                    hidden: f.flags.is_hidden(),
                    obsolete: f.flags.is_obsolete(),
                    engineering: f.flags.is_engineering(),
                })
                .collect(),
        });
    }
}

fn direct_scan_conflicts() -> Vec<ConflictView> {
    detect_conflicting_daemons()
        .into_iter()
        .map(|c| ConflictView {
            pid: c.pid,
            name: c.name,
        })
        .collect()
}

async fn try_daemon_proxy() -> Option<LogiLinuxDaemonProxy<'static>> {
    let conn = zbus::Connection::session().await.ok()?;
    LogiLinuxDaemonProxy::new(&conn).await.ok()
}

#[tauri::command]
async fn get_dashboard_state() -> Result<DashboardPayload, String> {
    if let Some(proxy) = try_daemon_proxy().await {
        if let (Ok(devices), Ok(conflicts)) =
            (proxy.list_devices().await, proxy.get_conflicts().await)
        {
            return Ok(DashboardPayload {
                daemon_connected: true,
                devices,
                conflicts,
            });
        }
    }

    let devices = tokio::task::spawn_blocking(direct_scan_devices)
        .await
        .map_err(|e| e.to_string())?;
    let conflicts = tokio::task::spawn_blocking(direct_scan_conflicts)
        .await
        .map_err(|e| e.to_string())?;

    Ok(DashboardPayload {
        daemon_connected: false,
        devices,
        conflicts,
    })
}

#[tauri::command]
async fn refresh_dashboard() -> Result<DashboardPayload, String> {
    if let Some(proxy) = try_daemon_proxy().await {
        if let (Ok(devices), Ok(conflicts)) =
            (proxy.refresh().await, proxy.get_conflicts().await)
        {
            return Ok(DashboardPayload {
                daemon_connected: true,
                devices,
                conflicts,
            });
        }
    }

    let devices = tokio::task::spawn_blocking(direct_scan_devices)
        .await
        .map_err(|e| e.to_string())?;
    let conflicts = tokio::task::spawn_blocking(direct_scan_conflicts)
        .await
        .map_err(|e| e.to_string())?;

    Ok(DashboardPayload {
        daemon_connected: false,
        devices,
        conflicts,
    })
}

#[tauri::command]
async fn get_device_settings(device_id: String) -> Result<DeviceSettingsSnapshot, String> {
    if let Some(proxy) = try_daemon_proxy().await {
        if let Ok(json) = proxy.get_device_settings(&device_id).await {
            if let Ok(parsed) = serde_json::from_str::<DeviceSettingsSnapshot>(&json) {
                return Ok(parsed);
            }
        }
    }

    tokio::task::spawn_blocking(move || {
        with_direct_client(&device_id, |client, idx, feats, _| {
            Ok(client.read_device_settings(idx, feats))
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn get_device_controls(
    device_id: String,
) -> Result<Vec<logilinux_hidpp::settings::ControlInfo>, String> {
    tokio::task::spawn_blocking(move || {
        let (path, idx) = parse_device_id(&device_id)?;
        let endpoints = discover_hidraw_devices().map_err(|e| e.to_string())?;
        let ep = endpoints
            .into_iter()
            .find(|e| e.path == path)
            .ok_or_else(|| format!("Device {path} not found"))?;
        let transport = HidrawTransport::open(ep).map_err(|e| e.to_string())?;
        let client = HidppClient::new(&transport).with_timeout(Duration::from_millis(1500));
        let Some(reprog) = client
            .get_feature(idx, logilinux_hidpp::features::id::REPROG_CONTROLS_V4)
            .map_err(|e| e.to_string())?
        else {
            return Ok(Vec::new());
        };
        client
            .get_reprog_controls(idx, &[reprog])
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn set_dpi(device_id: String, dpi: u16) -> Result<(), String> {
    if let Some(proxy) = try_daemon_proxy().await {
        if proxy.set_dpi(&device_id, dpi).await.is_ok() {
            return Ok(());
        }
    }

    tokio::task::spawn_blocking(move || {
        with_direct_client(&device_id, |client, idx, feats, name| {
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
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn set_smart_shift(device_id: String, ratchet: bool, threshold: u8) -> Result<(), String> {
    if let Some(proxy) = try_daemon_proxy().await {
        if proxy.set_smart_shift(&device_id, ratchet, threshold).await.is_ok() {
            return Ok(());
        }
    }

    tokio::task::spawn_blocking(move || {
        with_direct_client(&device_id, |client, idx, feats, name| {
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
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn set_hires_wheel(device_id: String, hires: bool, invert: bool) -> Result<(), String> {
    if let Some(proxy) = try_daemon_proxy().await {
        if proxy.set_hires_wheel(&device_id, hires, invert).await.is_ok() {
            return Ok(());
        }
    }

    tokio::task::spawn_blocking(move || {
        with_direct_client(&device_id, |client, idx, feats, name| {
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
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn set_thumb_wheel(device_id: String, divert: bool, invert: bool) -> Result<(), String> {
    if let Some(proxy) = try_daemon_proxy().await {
        if proxy.set_thumb_wheel(&device_id, divert, invert).await.is_ok() {
            return Ok(());
        }
    }

    tokio::task::spawn_blocking(move || {
        with_direct_client(&device_id, |client, idx, feats, name| {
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
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn set_gesture_mappings(
    device_id: String,
    gestures: GestureMappings,
) -> Result<(), String> {
    let json = serde_json::to_string(&gestures).map_err(|e| e.to_string())?;
    if let Some(proxy) = try_daemon_proxy().await {
        if proxy.set_gesture_mappings(&device_id, &json).await.is_ok() {
            return Ok(());
        }
    }

    let any_active = gestures.tap.is_some()
        || gestures.up.is_some()
        || gestures.down.is_some()
        || gestures.left.is_some()
        || gestures.right.is_some();

    tokio::task::spawn_blocking(move || {
        with_direct_client(&device_id, |client, idx, feats, name| {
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
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn set_fn_inversion(device_id: String, inverted: bool) -> Result<(), String> {
    if let Some(proxy) = try_daemon_proxy().await {
        if proxy.set_fn_inversion(&device_id, inverted).await.is_ok() {
            return Ok(());
        }
    }

    tokio::task::spawn_blocking(move || {
        with_direct_client(&device_id, |client, idx, feats, name| {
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
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn set_os_platform(device_id: String, platform_idx: u8) -> Result<(), String> {
    if let Some(proxy) = try_daemon_proxy().await {
        if proxy.set_os_platform(&device_id, platform_idx).await.is_ok() {
            return Ok(());
        }
    }

    tokio::task::spawn_blocking(move || {
        with_direct_client(&device_id, |client, idx, feats, name| {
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
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn set_current_host(device_id: String, host_idx: u8) -> Result<(), String> {
    if let Some(proxy) = try_daemon_proxy().await {
        if proxy.set_current_host(&device_id, host_idx).await.is_ok() {
            return Ok(());
        }
    }

    tokio::task::spawn_blocking(move || {
        with_direct_client(&device_id, |client, idx, feats, _| {
            client
                .set_current_host(idx, feats, host_idx)
                .map_err(|e| e.to_string())
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn set_control_remap(
    device_id: String,
    cid: u16,
    action: RemapAction,
) -> Result<(), String> {
    let json = serde_json::to_string(&action).map_err(|e| e.to_string())?;
    if let Some(proxy) = try_daemon_proxy().await {
        if proxy.set_control_remap(&device_id, cid, &json).await.is_ok() {
            return Ok(());
        }
    }

    let divert = !matches!(action, RemapAction::Default);
    tokio::task::spawn_blocking(move || {
        with_direct_client(&device_id, |client, idx, feats, name| {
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
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn get_device_profile(device_name: String) -> Result<DeviceProfile, String> {
    Ok(load_profile(&device_name).unwrap_or(DeviceProfile {
        device_name,
        ..Default::default()
    }))
}

#[tauri::command]
async fn add_app_rule(
    device_name: String,
    app_match: String,
    dpi: Option<u16>,
    fn_inverted: Option<bool>,
) -> Result<DeviceProfile, String> {
    let mut prof = load_profile(&device_name).unwrap_or(DeviceProfile {
        device_name,
        ..Default::default()
    });
    prof.app_rules.retain(|r| r.app_match != app_match);
    prof.app_rules.push(AppProfileRule {
        app_match,
        settings: ProfileSettings {
            dpi,
            fn_inverted,
            ..Default::default()
        },
    });
    save_profile(&prof).map_err(|e| e.to_string())?;
    Ok(prof)
}

#[tauri::command]
async fn remove_app_rule(device_name: String, app_match: String) -> Result<DeviceProfile, String> {
    let mut prof = load_profile(&device_name).unwrap_or(DeviceProfile {
        device_name,
        ..Default::default()
    });
    prof.app_rules.retain(|r| r.app_match != app_match);
    save_profile(&prof).map_err(|e| e.to_string())?;
    Ok(prof)
}

fn backup_file_path(device_name: &str) -> std::path::PathBuf {
    let slug: String = device_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    profiles_dir()
        .parent()
        .unwrap_or(&profiles_dir())
        .join("backups")
        .join(format!("{slug}.backup.json"))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DeviceBackup {
    settings: DeviceSettingsSnapshot,
    profile: Option<DeviceProfile>,
}

#[tauri::command]
async fn backup_device_config(device_id: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        with_direct_client(&device_id, |client, idx, feats, name| {
            let mut snap = client.read_device_settings(idx, feats);
            snap.controls = client.get_reprog_controls(idx, feats).unwrap_or_default();
            let backup = DeviceBackup {
                settings: snap,
                profile: load_profile(name),
            };
            let path = backup_file_path(name);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let json = serde_json::to_string_pretty(&backup).map_err(|e| e.to_string())?;
            std::fs::write(&path, json).map_err(|e| e.to_string())?;
            Ok(path.display().to_string())
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn restore_device_backup(device_id: String, device_name: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        with_direct_client(&device_id, |client, idx, feats, name| {
            let path = backup_file_path(&device_name);
            let mut restored_profile: Option<DeviceProfile> = None;

            if let Ok(raw) = std::fs::read_to_string(&path) {
                let (snap_opt, prof_opt) =
                    if let Ok(full) = serde_json::from_str::<DeviceBackup>(&raw) {
                        (Some(full.settings), full.profile)
                    } else if let Ok(legacy) = serde_json::from_str::<DeviceSettingsSnapshot>(&raw)
                    {
                        (Some(legacy), None)
                    } else {
                        (None, None)
                    };

                if let Some(snap) = snap_opt {
                    if let Some(dpi) = snap.dpi {
                        let _ = client.set_dpi(idx, feats, dpi.current);
                    }
                    if let Some(ss) = snap.smart_shift {
                        let _ = client.set_smart_shift(idx, feats, ss.ratchet_mode, ss.auto_disengage);
                    }
                    if let Some(hw) = snap.hires_wheel {
                        let _ = client.set_hires_wheel(idx, feats, hw.hires, hw.invert);
                    }
                    if let Some(tw) = snap.thumb_wheel {
                        let _ = client.set_thumb_wheel(idx, feats, false, tw.invert);
                    }
                    if let Some(inv) = snap.fn_inverted {
                        let _ = client.set_fn_inversion(idx, feats, inv);
                    }
                    if let Some(os) = snap.os_platform {
                        let _ = client.set_os_platform(idx, feats, os);
                    }
                    for c in &snap.controls {
                        if (c.flags & 0x20) != 0 {
                            let _ = client.set_control_divert_ex(idx, feats, c.cid, c.diverted, false);
                        }
                    }
                }
                restored_profile = prof_opt;
            }

            if let Some(prof) = restored_profile {
                let _ = save_profile(&prof);
                client.apply_saved_profile(idx, feats, name);
            } else {
                if let Ok(ctrls) = client.get_reprog_controls(idx, feats) {
                    for c in ctrls {
                        if (c.flags & 0x20) != 0 {
                            let _ = client.set_control_divert_ex(idx, feats, c.cid, false, false);
                        }
                    }
                }
                let clean = DeviceProfile {
                    device_name: name.to_string(),
                    ..Default::default()
                };
                let _ = save_profile(&clean);
            }
            Ok(())
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let show_item = MenuItem::with_id(app, "show", "Show / Hide LogiLinux", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &quit_item])?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("LogiLinux")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(win) = app.get_webview_window("main") {
                            if win.is_visible().unwrap_or(false) {
                                let _ = win.hide();
                            } else {
                                let _ = win.show();
                                let _ = win.set_focus();
                            }
                        }
                    }
                    "quit" => {
                        app.exit(0);
                    }
                    _ => {}
                });

            if let Some(icon) = app.default_window_icon().cloned() {
                tray_builder = tray_builder.icon(icon);
            }
            let _tray = tray_builder.build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_dashboard_state,
            refresh_dashboard,
            get_device_settings,
            get_device_controls,
            set_dpi,
            set_smart_shift,
            set_hires_wheel,
            set_thumb_wheel,
            set_gesture_mappings,
            set_fn_inversion,
            set_os_platform,
            set_current_host,
            set_control_remap,
            get_device_profile,
            add_app_rule,
            remove_app_rule,
            backup_device_config,
            restore_device_backup
        ])
        .run(tauri::generate_context!())
        .expect("error while running LogiLinux");
}
