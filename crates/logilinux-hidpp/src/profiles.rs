use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RemapAction {
    Default,
    KeyCombo { keys: Vec<String> },
    Command { cmd: String },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GestureMappings {
    pub tap: Option<RemapAction>,
    pub up: Option<RemapAction>,
    pub down: Option<RemapAction>,
    pub left: Option<RemapAction>,
    pub right: Option<RemapAction>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileSettings {
    pub dpi: Option<u16>,
    pub smart_shift_ratchet: Option<bool>,
    pub smart_shift_threshold: Option<u8>,
    pub hires_wheel: Option<bool>,
    pub invert_scroll: Option<bool>,
    pub invert_thumb_wheel: Option<bool>,
    pub fn_inverted: Option<bool>,
    pub os_platform: Option<u8>,
    #[serde(default)]
    pub remaps: HashMap<u16, RemapAction>,
    #[serde(default)]
    pub gestures: GestureMappings,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppProfileRule {
    pub app_match: String,
    pub settings: ProfileSettings,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceProfile {
    pub device_name: String,
    pub default_settings: ProfileSettings,
    #[serde(default)]
    pub app_rules: Vec<AppProfileRule>,
}

pub fn profiles_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join("logilinux").join("profiles")
}

fn profile_path(device_name: &str) -> PathBuf {
    let slug: String = device_name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
        .collect();
    profiles_dir().join(format!("{slug}.json"))
}

pub fn load_profile(device_name: &str) -> Option<DeviceProfile> {
    let path = profile_path(device_name);
    let data = fs::read_to_string(path).ok()?;
    serde_json::from_str(&data).ok()
}

pub fn save_profile(profile: &DeviceProfile) -> std::io::Result<()> {
    let dir = profiles_dir();
    fs::create_dir_all(&dir)?;
    let path = profile_path(&profile.device_name);
    let json = serde_json::to_string_pretty(profile)?;
    fs::write(path, json)
}
