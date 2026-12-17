use serde::{Deserialize, Serialize};

use crate::profiles::DeviceProfile;
use crate::settings::{DeviceSettingsSnapshot, ThumbWheelInfo};

/// Bumped to 2 when thumb wheel decoding was fixed: older files hold a wrong thumb wheel state.
const CURRENT_VERSION: u32 = 2;

fn version_before_field_existed() -> u32 {
    1
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceBackup {
    #[serde(default = "version_before_field_existed")]
    version: u32,
    pub settings: DeviceSettingsSnapshot,
    profile: Option<DeviceProfile>,
}

impl DeviceBackup {
    pub fn new(settings: DeviceSettingsSnapshot, profile: Option<DeviceProfile>) -> Self {
        Self {
            version: CURRENT_VERSION,
            settings,
            profile,
        }
    }

    pub fn parse(raw: &str) -> Result<Self, serde_json::Error> {
        // The first backups were a bare settings snapshot, without a profile.
        serde_json::from_str(raw).or_else(|e| {
            serde_json::from_str::<DeviceSettingsSnapshot>(raw)
                .map(|settings| Self {
                    version: 0,
                    settings,
                    profile: None,
                })
                .map_err(|_| e)
        })
    }

    pub fn thumb_wheel(&self) -> Option<&ThumbWheelInfo> {
        self.settings
            .thumb_wheel
            .as_ref()
            .filter(|_| self.version >= CURRENT_VERSION)
    }

    /// The profile to save after restoring. Backups that never recorded a profile keep the current
    /// remaps, gestures and app rules, and only update settings the profile already manages.
    pub fn restored_profile(&self, name: &str, current: Option<DeviceProfile>) -> DeviceProfile {
        if self.version > 0 {
            let mut profile = self
                .profile
                .clone()
                .unwrap_or_else(|| DeviceProfile::blank(name));
            profile.device_name = name.to_string();
            return profile;
        }

        fn replace<T>(saved: &mut Option<T>, restored: Option<T>) {
            if saved.is_some() && restored.is_some() {
                *saved = restored;
            }
        }
        let mut profile = current.unwrap_or_else(|| DeviceProfile::blank(name));
        let p = &mut profile.default_settings;
        let s = &self.settings;
        replace(&mut p.dpi, s.dpi.as_ref().map(|d| d.current));
        if let Some(ss) = &s.smart_shift {
            replace(&mut p.smart_shift_ratchet, Some(ss.ratchet_mode));
            replace(&mut p.smart_shift_threshold, Some(ss.auto_disengage));
        }
        if let Some(hw) = &s.hires_wheel {
            replace(&mut p.hires_wheel, Some(hw.hires));
            replace(&mut p.invert_scroll, Some(hw.invert));
        }
        replace(&mut p.fn_inverted, s.fn_inverted);
        replace(&mut p.os_platform, s.os_platform);
        profile
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::{AppProfileRule, ProfileSettings, RemapAction};

    // Format written by the first version of the app
    const LEGACY: &str = r#"{
        "dpi": {"current": 1000, "default_dpi": 1000, "min": 200, "max": 4000, "step": 50},
        "smart_shift": {"ratchet_mode": false, "auto_disengage": 10, "default_auto_disengage": 10},
        "hires_wheel": {"hires": true, "invert": false},
        "thumb_wheel": {"divert": false, "invert": true},
        "solar": null, "fn_inverted": null,
        "host_info": {"num_hosts": 3, "current_host": 0},
        "os_platform": null, "controls": []
    }"#;

    fn profile() -> DeviceProfile {
        let mut p = DeviceProfile::blank("MX Master 3");
        p.default_settings.dpi = Some(1600);
        p.default_settings.remaps.insert(
            83,
            RemapAction::Command {
                cmd: "firefox".into(),
            },
        );
        p.app_rules.push(AppProfileRule {
            app_match: "blender".into(),
            settings: ProfileSettings::default(),
        });
        p
    }

    #[test]
    fn legacy_backup_keeps_remaps_and_rules_and_ignores_thumb_wheel() {
        let backup = DeviceBackup::parse(LEGACY).unwrap();
        assert!(backup.settings.thumb_wheel.is_some());
        assert_eq!(backup.thumb_wheel(), None);

        let restored = backup.restored_profile("MX Master 3", Some(profile()));
        assert_eq!(restored.default_settings.remaps, profile().default_settings.remaps);
        assert_eq!(restored.app_rules, profile().app_rules);
        assert_eq!(restored.default_settings.dpi, Some(1000));
        // Never managed by the profile, so still not managed
        assert_eq!(restored.default_settings.hires_wheel, None);
    }

    #[test]
    fn new_backup_round_trips_and_replaces_the_profile() {
        let settings = DeviceSettingsSnapshot {
            thumb_wheel: Some(ThumbWheelInfo {
                divert: false,
                invert: true,
            }),
            ..Default::default()
        };
        let json = serde_json::to_string(&DeviceBackup::new(settings, Some(profile()))).unwrap();
        let backup = DeviceBackup::parse(&json).unwrap();
        assert!(backup.thumb_wheel().unwrap().invert);

        let changed = DeviceProfile::blank("MX Master 3");
        assert_eq!(backup.restored_profile("MX Master 3", Some(changed)), profile());
    }

    #[test]
    fn unreadable_backup_is_an_error() {
        assert!(DeviceBackup::parse("{ \"dpi\": ").is_err());
        assert!(DeviceBackup::parse("[]").is_err());
    }
}
