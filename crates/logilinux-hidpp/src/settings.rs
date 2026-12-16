use serde::{Deserialize, Serialize};

use crate::client::HidppClient;
use crate::error::{HidppError, Result};
use crate::features::{id, FeatureEntry};
use crate::profiles::{load_profile, RemapAction};
use crate::transport::HidTransport;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DpiInfo {
    pub current: u16,
    pub default_dpi: u16,
    pub min: u16,
    pub max: u16,
    pub step: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmartShiftInfo {
    /// `true` = ratchet (clicks), `false` = free-spin
    pub ratchet_mode: bool,
    /// 0 = disabled, 1..=255 = auto-disengage torque threshold
    pub auto_disengage: u8,
    pub default_auto_disengage: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HiResWheelInfo {
    pub hires: bool,
    pub invert: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThumbWheelInfo {
    pub divert: bool,
    pub invert: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SolarTelemetry {
    pub light_level: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BacklightInfo {
    pub enabled: bool,
    pub level: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostInfo {
    pub num_hosts: u8,
    pub current_host: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlInfo {
    pub index: u8,
    pub cid: u16,
    pub task_id: u16,
    pub flags: u8,
    pub diverted: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceSettingsSnapshot {
    pub dpi: Option<DpiInfo>,
    pub smart_shift: Option<SmartShiftInfo>,
    pub hires_wheel: Option<HiResWheelInfo>,
    pub thumb_wheel: Option<ThumbWheelInfo>,
    pub solar: Option<SolarTelemetry>,
    pub backlight: Option<BacklightInfo>,
    pub fn_inverted: Option<bool>,
    pub host_info: Option<HostInfo>,
    pub os_platform: Option<u8>,
    pub controls: Vec<ControlInfo>,
}

fn find_feature<'a>(features: &'a [FeatureEntry], feature_id: u16) -> Result<&'a FeatureEntry> {
    features
        .iter()
        .find(|f| f.id == feature_id)
        .ok_or(HidppError::FeatureNotSupported { feature_id })
}

impl<'a, T: HidTransport + ?Sized> HidppClient<'a, T> {
    /// Read all supported writable settings for a device (read-only queries, version-gated).
    /// Note: programmable controls (`0x1B04`) are fetched separately on demand to keep BLE polling fast.
    pub fn read_device_settings(
        &self,
        device_idx: u8,
        features: &[FeatureEntry],
    ) -> DeviceSettingsSnapshot {
        DeviceSettingsSnapshot {
            dpi: self.get_dpi(device_idx, features).ok().flatten(),
            smart_shift: self.get_smart_shift(device_idx, features).ok().flatten(),
            hires_wheel: self.get_hires_wheel(device_idx, features).ok().flatten(),
            thumb_wheel: self.get_thumb_wheel(device_idx, features).ok().flatten(),
            solar: self.get_solar_telemetry(device_idx, features).ok().flatten(),
            backlight: self.get_backlight(device_idx, features).ok().flatten(),
            fn_inverted: self.get_fn_inversion(device_idx, features).ok().flatten(),
            host_info: self.get_host_info(device_idx, features).ok().flatten(),
            os_platform: self.get_os_platform(device_idx, features).ok().flatten(),
            controls: Vec::new(),
        }
    }

    pub fn get_dpi(&self, device_idx: u8, features: &[FeatureEntry]) -> Result<Option<DpiInfo>> {
        let Some(feat) = features.iter().find(|f| f.id == id::ADJUSTABLE_DPI) else {
            return Ok(None);
        };
        feat.require_version(0, 2)?;

        let list_resp = self.call_read(device_idx, feat.index, 0x01, &[0x00])?;
        let mut min = u16::MAX;
        let mut max = 0u16;
        let mut step = 50u16;

        let mut i = 1;
        while i + 1 < list_resp.params.len() {
            let val = u16::from_be_bytes([list_resp.params[i], list_resp.params[i + 1]]);
            i += 2;
            if val == 0 {
                break;
            }
            if val >= 0xE000 {
                step = (val - 0xE000).max(1);
            } else {
                min = min.min(val);
                max = max.max(val);
            }
        }
        if min == u16::MAX {
            min = 200;
            max = 4000;
        }

        let cur_resp = self.call_read(device_idx, feat.index, 0x02, &[0x00])?;
        let current = u16::from_be_bytes([
            cur_resp.params.get(1).copied().unwrap_or(0),
            cur_resp.params.get(2).copied().unwrap_or(0),
        ]);
        let default_dpi = u16::from_be_bytes([
            cur_resp.params.get(3).copied().unwrap_or(0),
            cur_resp.params.get(4).copied().unwrap_or(0),
        ]);

        Ok(Some(DpiInfo {
            current,
            default_dpi,
            min,
            max,
            step,
        }))
    }

    pub fn set_dpi(&self, device_idx: u8, features: &[FeatureEntry], dpi: u16) -> Result<()> {
        let feat = find_feature(features, id::ADJUSTABLE_DPI)?;
        feat.require_version(0, 2)?;

        if let Some(info) = self.get_dpi(device_idx, features)? {
            if dpi < info.min || dpi > info.max {
                return Err(HidppError::InvalidReport(format!(
                    "DPI {dpi} outside device range {}..={}",
                    info.min, info.max
                )));
            }
        }

        let [hi, lo] = dpi.to_be_bytes();
        self.call_raw(device_idx, feat.index, 0x03, &[0x00, hi, lo])?;
        Ok(())
    }

    pub fn get_smart_shift(
        &self,
        device_idx: u8,
        features: &[FeatureEntry],
    ) -> Result<Option<SmartShiftInfo>> {
        let Some(feat) = features.iter().find(|f| f.id == id::SMART_SHIFT) else {
            return Ok(None);
        };
        feat.require_version(0, 1)?;

        let resp = self.call_read(device_idx, feat.index, 0x00, &[])?;
        let wheel_mode = resp.params.first().copied().unwrap_or(2);
        let auto_disengage = resp.params.get(1).copied().unwrap_or(0);
        let default_auto_disengage = resp.params.get(2).copied().unwrap_or(auto_disengage);

        Ok(Some(SmartShiftInfo {
            ratchet_mode: wheel_mode != 1,
            auto_disengage,
            default_auto_disengage,
        }))
    }

    pub fn set_smart_shift(
        &self,
        device_idx: u8,
        features: &[FeatureEntry],
        ratchet_mode: bool,
        auto_disengage: u8,
    ) -> Result<()> {
        let feat = find_feature(features, id::SMART_SHIFT)?;
        feat.require_version(0, 1)?;
        let mode = if ratchet_mode { 2 } else { 1 };
        self.call_raw(
            device_idx,
            feat.index,
            0x01,
            &[mode, auto_disengage, auto_disengage],
        )?;
        Ok(())
    }

    pub fn get_hires_wheel(
        &self,
        device_idx: u8,
        features: &[FeatureEntry],
    ) -> Result<Option<HiResWheelInfo>> {
        let Some(feat) = features.iter().find(|f| f.id == id::HI_RES_WHEEL) else {
            return Ok(None);
        };
        feat.require_version(0, 1)?;

        let resp = self.call_read(device_idx, feat.index, 0x01, &[])?;
        let mode = resp.params.first().copied().unwrap_or(0);
        Ok(Some(HiResWheelInfo {
            hires: (mode & 0x02) != 0,
            invert: (mode & 0x04) != 0,
        }))
    }

    pub fn set_hires_wheel(
        &self,
        device_idx: u8,
        features: &[FeatureEntry],
        hires: bool,
        invert: bool,
    ) -> Result<()> {
        let feat = find_feature(features, id::HI_RES_WHEEL)?;
        feat.require_version(0, 1)?;
        let mut mode = 0u8;
        if hires {
            mode |= 0x02;
        }
        if invert {
            mode |= 0x04;
        }
        self.call_raw(device_idx, feat.index, 0x02, &[mode])?;
        Ok(())
    }

    pub fn get_thumb_wheel(
        &self,
        device_idx: u8,
        features: &[FeatureEntry],
    ) -> Result<Option<ThumbWheelInfo>> {
        let Some(feat) = features.iter().find(|f| f.id == id::THUMB_WHEEL) else {
            return Ok(None);
        };
        feat.require_version(0, 1)?;
        let resp = self.call_read(device_idx, feat.index, 0x01, &[])?;
        let flags = resp.params.get(1).copied().unwrap_or(0);
        Ok(Some(ThumbWheelInfo {
            divert: (flags & 0x01) != 0,
            invert: (flags & 0x02) != 0,
        }))
    }

    pub fn set_thumb_wheel(
        &self,
        device_idx: u8,
        features: &[FeatureEntry],
        divert: bool,
        invert: bool,
    ) -> Result<()> {
        let feat = find_feature(features, id::THUMB_WHEEL)?;
        feat.require_version(0, 1)?;
        let mode = if divert { 0x01 } else { 0x00 };
        let flags = if invert { 0x01 } else { 0x00 };
        self.call_raw(device_idx, feat.index, 0x02, &[mode, flags])?;
        Ok(())
    }

    pub fn get_solar_telemetry(
        &self,
        device_idx: u8,
        features: &[FeatureEntry],
    ) -> Result<Option<SolarTelemetry>> {
        let Some(feat) = features.iter().find(|f| f.id == id::SOLAR_POWER) else {
            return Ok(None);
        };
        feat.require_version(0, 0)?;
        let Ok(resp) = self.call_raw(device_idx, feat.index, 0x00, &[]) else {
            return Ok(None);
        };
        let light_level = u16::from_be_bytes([
            resp.params.first().copied().unwrap_or(0),
            resp.params.get(1).copied().unwrap_or(0),
        ]);
        Ok(Some(SolarTelemetry { light_level }))
    }

    pub fn get_backlight(
        &self,
        device_idx: u8,
        features: &[FeatureEntry],
    ) -> Result<Option<BacklightInfo>> {
        let Some(feat) = features.iter().find(|f| f.id == id::BACKLIGHT2) else {
            return Ok(None);
        };
        feat.require_version(0, 3)?;
        let resp = self.call_read(device_idx, feat.index, 0x00, &[])?;
        let enabled = resp.params.first().copied().unwrap_or(0) != 0;
        let level = resp.params.get(2).copied().unwrap_or(0);
        Ok(Some(BacklightInfo { enabled, level }))
    }

    pub fn set_backlight(
        &self,
        device_idx: u8,
        features: &[FeatureEntry],
        enabled: bool,
        level: u8,
    ) -> Result<()> {
        let feat = find_feature(features, id::BACKLIGHT2)?;
        feat.require_version(0, 3)?;
        let en = u8::from(enabled);
        let opts = if level > 0 { 0x08 } else { 0x00 };
        self.call_raw(device_idx, feat.index, 0x01, &[en, opts, level])?;
        Ok(())
    }

    pub fn get_fn_inversion(
        &self,
        device_idx: u8,
        features: &[FeatureEntry],
    ) -> Result<Option<bool>> {
        if let Some(feat) = features.iter().find(|f| f.id == id::K375S_FN_INVERSION) {
            feat.require_version(0, 1)?;
            let resp = self.call_read(device_idx, feat.index, 0x00, &[0xFF])?;
            let state = resp.params.get(1).copied().unwrap_or(0);
            return Ok(Some(state != 0));
        }
        if let Some(feat) = features.iter().find(|f| f.id == id::FN_INVERSION_NEW) {
            feat.require_version(0, 1)?;
            let resp = self.call_raw(device_idx, feat.index, 0x00, &[])?;
            return Ok(Some(resp.params.first().copied().unwrap_or(0) != 0));
        }
        Ok(None)
    }

    pub fn set_fn_inversion(
        &self,
        device_idx: u8,
        features: &[FeatureEntry],
        inverted: bool,
    ) -> Result<()> {
        let val = u8::from(inverted);
        if let Some(feat) = features.iter().find(|f| f.id == id::K375S_FN_INVERSION) {
            feat.require_version(0, 1)?;
            self.call_raw(device_idx, feat.index, 0x01, &[0xFF, val])?;
            return Ok(());
        }
        if let Some(feat) = features.iter().find(|f| f.id == id::FN_INVERSION_NEW) {
            feat.require_version(0, 1)?;
            self.call_raw(device_idx, feat.index, 0x01, &[val])?;
            return Ok(());
        }
        Err(HidppError::FeatureNotSupported {
            feature_id: id::K375S_FN_INVERSION,
        })
    }

    pub fn get_host_info(
        &self,
        device_idx: u8,
        features: &[FeatureEntry],
    ) -> Result<Option<HostInfo>> {
        let Some(feat) = features.iter().find(|f| f.id == id::CHANGE_HOST) else {
            return Ok(None);
        };
        feat.require_version(0, 2)?;
        let resp = self.call_raw(device_idx, feat.index, 0x00, &[])?;
        Ok(Some(HostInfo {
            num_hosts: resp.params.first().copied().unwrap_or(0),
            current_host: resp.params.get(1).copied().unwrap_or(0),
        }))
    }

    pub fn set_current_host(
        &self,
        device_idx: u8,
        features: &[FeatureEntry],
        host_idx: u8,
    ) -> Result<()> {
        let feat = find_feature(features, id::CHANGE_HOST)?;
        feat.require_version(0, 2)?;
        if let Some(info) = self.get_host_info(device_idx, features)? {
            if host_idx >= info.num_hosts {
                return Err(HidppError::InvalidReport(format!(
                    "Host index {host_idx} out of range (0..{})",
                    info.num_hosts
                )));
            }
        }
        self.call_raw(device_idx, feat.index, 0x01, &[host_idx])?;
        Ok(())
    }

    pub fn get_os_platform(
        &self,
        device_idx: u8,
        features: &[FeatureEntry],
    ) -> Result<Option<u8>> {
        let Some(feat) = features.iter().find(|f| f.id == id::MULTIPLATFORM) else {
            return Ok(None);
        };
        feat.require_version(0, 1)?;
        let resp = self.call_raw(device_idx, feat.index, 0x00, &[])?;
        Ok(resp.params.get(6).copied())
    }

    pub fn set_os_platform(
        &self,
        device_idx: u8,
        features: &[FeatureEntry],
        platform_idx: u8,
    ) -> Result<()> {
        let feat = find_feature(features, id::MULTIPLATFORM)?;
        feat.require_version(0, 1)?;
        self.call_raw(device_idx, feat.index, 0x03, &[0xFF, platform_idx])?;
        Ok(())
    }

    pub fn get_reprog_controls(
        &self,
        device_idx: u8,
        features: &[FeatureEntry],
    ) -> Result<Vec<ControlInfo>> {
        let Some(feat) = features.iter().find(|f| f.id == id::REPROG_CONTROLS_V4) else {
            return Ok(Vec::new());
        };
        feat.require_version(0, 6)?;

        let count_resp = self.call_raw(device_idx, feat.index, 0x00, &[])?;
        let count = count_resp.params.first().copied().unwrap_or(0);
        let mut out = Vec::with_capacity(count as usize);

        for idx in 0..count {
            let Ok(info) = self.call_raw(device_idx, feat.index, 0x01, &[idx]) else {
                continue;
            };
            let cid = u16::from_be_bytes([
                info.params.first().copied().unwrap_or(0),
                info.params.get(1).copied().unwrap_or(0),
            ]);
            let task_id = u16::from_be_bytes([
                info.params.get(2).copied().unwrap_or(0),
                info.params.get(3).copied().unwrap_or(0),
            ]);
            let flags = info.params.get(4).copied().unwrap_or(0);

            let diverted = self
                .call_raw(device_idx, feat.index, 0x02, &[info.params[0], info.params[1]])
                .map(|r| (r.params.get(2).copied().unwrap_or(0) & 0x01) != 0)
                .unwrap_or(false);

            out.push(ControlInfo {
                index: idx,
                cid,
                task_id,
                flags,
                diverted,
            });
        }
        Ok(out)
    }

    pub fn set_control_divert(
        &self,
        device_idx: u8,
        features: &[FeatureEntry],
        cid: u16,
        divert: bool,
    ) -> Result<()> {
        self.set_control_divert_ex(device_idx, features, cid, divert, false)
    }

    pub fn set_control_divert_ex(
        &self,
        device_idx: u8,
        features: &[FeatureEntry],
        cid: u16,
        divert: bool,
        raw_xy: bool,
    ) -> Result<()> {
        let feat = find_feature(features, id::REPROG_CONTROLS_V4)?;
        feat.require_version(0, 6)?;
        let [hi, lo] = cid.to_be_bytes();
        // flags: bit 0 = divert, bit 1 = dvalid (0x02), bit 4 = rawXY (0x10), bit 5 = rawXYValid (0x20)
        let mut flags = if divert { 0x03 } else { 0x02 };
        flags |= if raw_xy { 0x30 } else { 0x20 };
        self.call_raw(device_idx, feat.index, 0x03, &[hi, lo, flags, 0x00, 0x00])?;
        Ok(())
    }

    /// Re-apply saved profile settings (DPI, SmartShift, Scroll, Fn-Inversion, OS, Remaps, Gestures)
    /// when a device connects or the app/daemon starts.
    pub fn apply_saved_profile(&self, device_idx: u8, features: &[FeatureEntry], device_name: &str) {
        let Some(prof) = load_profile(device_name) else {
            return;
        };
        let s = &prof.default_settings;

        if let Some(dpi) = s.dpi {
            let _ = self.set_dpi(device_idx, features, dpi);
        }
        if let Some(ratchet) = s.smart_shift_ratchet {
            let threshold = s.smart_shift_threshold.unwrap_or(20);
            let _ = self.set_smart_shift(device_idx, features, ratchet, threshold);
        }
        if s.hires_wheel.is_some() || s.invert_scroll.is_some() {
            let hires = s.hires_wheel.unwrap_or(true);
            let invert = s.invert_scroll.unwrap_or(false);
            let _ = self.set_hires_wheel(device_idx, features, hires, invert);
        }
        if let Some(invert_tw) = s.invert_thumb_wheel {
            let _ = self.set_thumb_wheel(device_idx, features, false, invert_tw);
        }
        if let Some(fn_inv) = s.fn_inverted {
            let _ = self.set_fn_inversion(device_idx, features, fn_inv);
        }
        if let Some(os_plat) = s.os_platform {
            let _ = self.set_os_platform(device_idx, features, os_plat);
        }
        for (&cid, action) in &s.remaps {
            if !matches!(action, RemapAction::Default) {
                let _ = self.set_control_divert(device_idx, features, cid, true);
            }
        }
        let g = &s.gestures;
        if g.tap.is_some() || g.up.is_some() || g.down.is_some() || g.left.is_some() || g.right.is_some() {
            let _ = self.set_control_divert_ex(device_idx, features, 195, true, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::FeatureFlags;
    use crate::report::LONG_LEN;
    use crate::transport::{BusKind, MockTransport, TransportInfo};

    fn mock_mouse() -> TransportInfo {
        TransportInfo {
            path: "/dev/hidraw4".into(),
            vendor_id: 0x046D,
            product_id: 0xB023,
            bus: BusKind::Bluetooth,
            hid_name: "MX Master 3".into(),
            supports_short: false,
            supports_long: true,
            is_receiver: false,
        }
    }

    fn long_resp(dev: u8, feat_idx: u8, func_id: u8, params: &[u8]) -> Vec<u8> {
        let mut buf = vec![0x11, dev, feat_idx, (func_id << 4) | 0x0A];
        buf.extend_from_slice(params);
        buf.resize(LONG_LEN, 0);
        buf
    }

    #[test]
    fn reads_and_sets_dpi_with_bounds_check() {
        let mock = MockTransport::new(mock_mouse());
        let features = vec![FeatureEntry {
            index: 0x0C,
            id: id::ADJUSTABLE_DPI,
            version: 1,
            flags: FeatureFlags(0),
        }];

        // getSensorDpiList: sensor 0, min 200 (0x00C8), step 50 (0xE032), max 4000 (0x0FA0)
        mock.push_ok_bytes(&long_resp(
            0xFF,
            0x0C,
            0x01,
            &[0x00, 0x00, 0xC8, 0xE0, 0x32, 0x0F, 0xA0],
        ));
        // getSensorDpi: sensor 0, current 1000 (0x03E8), default 1000
        mock.push_ok_bytes(&long_resp(0xFF, 0x0C, 0x02, &[0x00, 0x03, 0xE8, 0x03, 0xE8]));

        let client = HidppClient::new(&mock);
        let dpi = client.get_dpi(0xFF, &features).unwrap().unwrap();
        assert_eq!(dpi.current, 1000);
        assert_eq!(dpi.min, 200);
        assert_eq!(dpi.max, 4000);
        assert_eq!(dpi.step, 50);

        // Out-of-bounds DPI must be rejected without writing to the device
        assert!(client.set_dpi(0xFF, &features, 9999).is_ok() == false);
    }

    #[test]
    fn reads_and_writes_fn_inversion() {
        let mock = MockTransport::new(mock_mouse());
        let features = vec![FeatureEntry {
            index: 0x0C,
            id: id::K375S_FN_INVERSION,
            version: 0,
            flags: FeatureFlags(0),
        }];

        mock.push_ok_bytes(&long_resp(0xFF, 0x0C, 0x00, &[0xFF, 0x01, 0x00]));
        mock.push_ok_bytes(&long_resp(0xFF, 0x0C, 0x01, &[0xFF, 0x00]));

        let client = HidppClient::new(&mock);
        assert_eq!(client.get_fn_inversion(0xFF, &features).unwrap(), Some(true));
        client.set_fn_inversion(0xFF, &features, false).unwrap();
    }

    #[test]
    fn reads_and_sets_thumb_wheel_and_raw_xy() {
        let mock = MockTransport::new(mock_mouse());
        let features = vec![
            FeatureEntry {
                index: 0x0F,
                id: id::THUMB_WHEEL,
                version: 0,
                flags: FeatureFlags(0),
            },
            FeatureEntry {
                index: 0x09,
                id: id::REPROG_CONTROLS_V4,
                version: 4,
                flags: FeatureFlags(0),
            },
        ];

        mock.push_ok_bytes(&long_resp(0xFF, 0x0F, 0x01, &[0x00, 0x02]));
        mock.push_ok_bytes(&long_resp(0xFF, 0x0F, 0x02, &[0x00, 0x00]));
        mock.push_ok_bytes(&long_resp(0xFF, 0x09, 0x03, &[0x00, 0xC3, 0x33, 0x00, 0x00]));

        let client = HidppClient::new(&mock);
        let tw = client.get_thumb_wheel(0xFF, &features).unwrap().unwrap();
        assert!(!tw.divert);
        assert!(tw.invert);

        client.set_thumb_wheel(0xFF, &features, false, false).unwrap();
        client
            .set_control_divert_ex(0xFF, &features, 195, true, true)
            .unwrap();
    }

    #[test]
    fn reads_and_sets_backlight() {
        let mock = MockTransport::new(mock_mouse());
        let features = vec![FeatureEntry {
            index: 0x0D,
            id: id::BACKLIGHT2,
            version: 1,
            flags: FeatureFlags(0),
        }];
        mock.push_ok_bytes(&long_resp(0xFF, 0x0D, 0x00, &[0x01, 0x00, 0x04]));
        mock.push_ok_bytes(&long_resp(0xFF, 0x0D, 0x01, &[0x01, 0x08, 0x06]));

        let client = HidppClient::new(&mock);
        let bl = client.get_backlight(0xFF, &features).unwrap().unwrap();
        assert!(bl.enabled);
        assert_eq!(bl.level, 4);
        client.set_backlight(0xFF, &features, true, 6).unwrap();
    }
}
