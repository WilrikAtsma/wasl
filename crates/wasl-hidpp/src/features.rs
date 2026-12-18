use crate::error::{HidppError, Result};

/// Well-known Logitech HID++ 2.0 feature IDs.
pub mod id {
    pub const I_ROOT: u16 = 0x0000;
    pub const I_FEATURE_SET: u16 = 0x0001;
    pub const I_FIRMWARE_INFO: u16 = 0x0003;
    pub const DEVICE_NAME: u16 = 0x0005;
    pub const DEVICE_GROUPS: u16 = 0x0006;
    pub const RESET: u16 = 0x0020;

    pub const BATTERY_LEVEL_STATUS: u16 = 0x1000;
    pub const BATTERY_VOLTAGE: u16 = 0x1001;
    pub const UNIFIED_BATTERY: u16 = 0x1004;

    pub const CHANGE_HOST: u16 = 0x1814;
    pub const HOSTS_INFO: u16 = 0x1815;
    pub const WIRELESS_DEVICE_STATUS: u16 = 0x1D4B;
    pub const BACKLIGHT2: u16 = 0x1982;
    pub const BACKLIGHT3: u16 = 0x1983;
    pub const REPROG_CONTROLS_V4: u16 = 0x1B04;
    pub const PERSISTENT_REMAPPABLE_ACTION: u16 = 0x1C00;

    pub const SMART_SHIFT: u16 = 0x2110;
    pub const SMART_SHIFT_V2: u16 = 0x2111;
    pub const HI_RES_WHEEL: u16 = 0x2121;
    pub const THUMB_WHEEL: u16 = 0x2150;
    pub const ADJUSTABLE_DPI: u16 = 0x2201;
    pub const EXTENDED_ADJUSTABLE_DPI: u16 = 0x2202;

    pub const FN_INVERSION: u16 = 0x40A0;
    pub const FN_INVERSION_NEW: u16 = 0x40A2;
    pub const K375S_FN_INVERSION: u16 = 0x40A3;
    pub const ENCRYPTION: u16 = 0x4100;
    pub const LOCK_KEY_STATE: u16 = 0x4220;
    pub const SOLAR_DASHBOARD: u16 = 0x4301;
    pub const SOLAR_POWER: u16 = 0x4303;
    pub const KEYBOARD_DISABLE_KEYS: u16 = 0x4521;
    pub const MULTIPLATFORM: u16 = 0x4531;
    pub const ONBOARD_PROFILES: u16 = 0x8100;
}

/// Feature flags from `IFeatureSet::getFeatureId` / `IRoot::getFeature`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeatureFlags(pub u8);

impl FeatureFlags {
    pub fn is_obsolete(self) -> bool {
        (self.0 & 0x80) != 0
    }
    pub fn is_hidden(self) -> bool {
        (self.0 & 0x40) != 0
    }
    pub fn is_engineering(self) -> bool {
        (self.0 & 0x20) != 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeatureEntry {
    pub index: u8,
    pub id: u16,
    pub version: u8,
    pub flags: FeatureFlags,
}

impl FeatureEntry {
    /// Enforce that the device's reported feature version falls within `[min, max]`
    /// before issuing any read or write against this feature.
    pub fn require_version(&self, min: u8, max: u8) -> Result<()> {
        if self.version < min || self.version > max {
            return Err(HidppError::UnsupportedFeatureVersion {
                feature_id: self.id,
                actual: self.version,
                min,
                max,
            });
        }
        Ok(())
    }

    pub fn name(&self) -> &'static str {
        feature_name(self.id)
    }
}

/// Human-readable name for known HID++ 2.0 feature IDs.
pub fn feature_name(feature_id: u16) -> &'static str {
    match feature_id {
        id::I_ROOT => "IRoot",
        id::I_FEATURE_SET => "IFeatureSet",
        id::I_FIRMWARE_INFO => "IFirmwareInfo",
        id::DEVICE_NAME => "DeviceName",
        id::DEVICE_GROUPS => "DeviceGroups",
        id::RESET => "Reset",
        id::BATTERY_LEVEL_STATUS => "BatteryLevelStatus",
        id::BATTERY_VOLTAGE => "BatteryVoltage",
        id::UNIFIED_BATTERY => "UnifiedBattery",
        id::CHANGE_HOST => "ChangeHost",
        id::HOSTS_INFO => "HostsInfo",
        id::WIRELESS_DEVICE_STATUS => "WirelessDeviceStatus",
        id::BACKLIGHT2 => "Backlight2",
        id::BACKLIGHT3 => "Backlight3",
        id::REPROG_CONTROLS_V4 => "ReprogControlsV4",
        id::PERSISTENT_REMAPPABLE_ACTION => "PersistentRemappableAction",
        id::SMART_SHIFT => "SmartShift",
        id::SMART_SHIFT_V2 => "SmartShiftV2",
        id::HI_RES_WHEEL => "HiResWheel",
        id::THUMB_WHEEL => "ThumbWheel",
        id::ADJUSTABLE_DPI => "AdjustableDPI",
        id::EXTENDED_ADJUSTABLE_DPI => "ExtendedAdjustableDPI",
        id::FN_INVERSION => "FnInversion",
        id::FN_INVERSION_NEW => "FnInversionNew",
        id::K375S_FN_INVERSION => "MultiHostFnInversion",
        id::ENCRYPTION => "Encryption",
        id::LOCK_KEY_STATE => "LockKeyState",
        id::SOLAR_DASHBOARD => "SolarDashboard",
        id::SOLAR_POWER => "SolarPower",
        id::KEYBOARD_DISABLE_KEYS => "KeyboardDisableKeys",
        id::MULTIPLATFORM => "Multiplatform",
        id::ONBOARD_PROFILES => "OnboardProfiles",
        _ => "UnknownFeature",
    }
}
