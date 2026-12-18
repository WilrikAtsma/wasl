use serde::{Deserialize, Serialize};

use crate::client::HidppClient;
use crate::error::{HidppError, Result};
use crate::features::{id, FeatureEntry};
use crate::profiles::{ProfileSettings, GESTURE_BUTTON_CID};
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
pub struct BacklightInfo {
    pub enabled: bool,
    pub level: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostInfo {
    pub num_hosts: u8,
    pub current_host: u8,
    /// One per host, or empty if the device does not tell which computers it is paired with.
    #[serde(default)]
    pub hosts: Vec<PairedHost>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedHost {
    pub paired: bool,
    /// The name of that computer, empty if unknown.
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlInfo {
    pub index: u8,
    pub cid: u16,
    pub task_id: u16,
    pub flags: u8,
    /// 1 for F1, 2 for F2 ..., 0 when it is not in the F-row
    #[serde(default)]
    pub f_key: u8,
    pub diverted: bool,
}

impl ControlInfo {
    pub fn is_divertable(&self) -> bool {
        (self.flags & 0x20) != 0
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceSettingsSnapshot {
    pub dpi: Option<DpiInfo>,
    pub smart_shift: Option<SmartShiftInfo>,
    pub hires_wheel: Option<HiResWheelInfo>,
    pub thumb_wheel: Option<ThumbWheelInfo>,
    pub backlight: Option<BacklightInfo>,
    /// `true`: the top row gives media keys, and F1-F12 need fn (the factory default).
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

        let list_resp = self.call_retry(device_idx, feat.index, 0x01, &[0x00])?;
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

        let cur_resp = self.call_retry(device_idx, feat.index, 0x02, &[0x00])?;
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
        self.call_retry(device_idx, feat.index, 0x03, &[0x00, hi, lo])?;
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

        let resp = self.call_retry(device_idx, feat.index, 0x00, &[])?;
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
        // Third byte is the power-on default threshold; 0 leaves it as it is.
        self.call_retry(device_idx, feat.index, 0x01, &[mode, auto_disengage, 0x00])?;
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

        let resp = self.call_retry(device_idx, feat.index, 0x01, &[])?;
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
        self.call_retry(device_idx, feat.index, 0x02, &[mode])?;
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
        let resp = self.call_retry(device_idx, feat.index, 0x01, &[])?;
        // Same layout as the write: [0] reporting mode, [1] bit 0 = inverted (bit 1 = touched).
        let mode = resp.params.first().copied().unwrap_or(0);
        let flags = resp.params.get(1).copied().unwrap_or(0);
        Ok(Some(ThumbWheelInfo {
            divert: (mode & 0x01) != 0,
            invert: (flags & 0x01) != 0,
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
        self.call_retry(device_idx, feat.index, 0x02, &[mode, flags])?;
        Ok(())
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
        let resp = self.call_retry(device_idx, feat.index, 0x00, &[])?;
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
        self.call_retry(device_idx, feat.index, 0x01, &[en, opts, level])?;
        Ok(())
    }

    pub fn get_fn_inversion(
        &self,
        device_idx: u8,
        features: &[FeatureEntry],
    ) -> Result<Option<bool>> {
        if let Some(feat) = features.iter().find(|f| f.id == id::K375S_FN_INVERSION) {
            feat.require_version(0, 1)?;
            let resp = self.call_retry(device_idx, feat.index, 0x00, &[0xFF])?;
            let state = resp.params.get(1).copied().unwrap_or(0);
            return Ok(Some(state != 0));
        }
        if let Some(feat) = features.iter().find(|f| f.id == id::FN_INVERSION_NEW) {
            feat.require_version(0, 1)?;
            let resp = self.call_retry(device_idx, feat.index, 0x00, &[])?;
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
            self.call_retry(device_idx, feat.index, 0x01, &[0xFF, val])?;
            return Ok(());
        }
        if let Some(feat) = features.iter().find(|f| f.id == id::FN_INVERSION_NEW) {
            feat.require_version(0, 1)?;
            self.call_retry(device_idx, feat.index, 0x01, &[val])?;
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
        let resp = self.call_retry(device_idx, feat.index, 0x00, &[])?;
        let num_hosts = resp.params.first().copied().unwrap_or(0);
        Ok(Some(HostInfo {
            num_hosts,
            current_host: resp.params.get(1).copied().unwrap_or(0),
            hosts: self
                .get_paired_hosts(device_idx, features, num_hosts)
                .unwrap_or_default(),
        }))
    }

    /// Ask which hosts are paired, and their names, via `HostsInfo` (`0x1815`).
    fn get_paired_hosts(
        &self,
        device_idx: u8,
        features: &[FeatureEntry],
        num_hosts: u8,
    ) -> Result<Vec<PairedHost>> {
        const NAME_CHUNK: usize = 14;
        let feat = find_feature(features, id::HOSTS_INFO)?;
        feat.require_version(0, 2)?;

        let mut hosts = Vec::new();
        for host in 0..num_hosts {
            // [host, status (1 = paired), bus, pages, name length, max name length]
            let info = self.call_retry(device_idx, feat.index, 0x01, &[host])?;
            let paired = info.params.get(1) == Some(&1);
            let name_len = usize::from(info.params.get(4).copied().unwrap_or(0)).min(64);

            let mut name = Vec::new();
            while paired && name.len() < name_len {
                let offset = name.len() as u8;
                let part = self.call_retry(device_idx, feat.index, 0x03, &[host, offset])?;
                let take = (name_len - name.len()).min(NAME_CHUNK);
                name.extend(part.params.iter().skip(2).take(take));
            }
            hosts.push(PairedHost {
                paired,
                name: String::from_utf8_lossy(&name).trim_end_matches('\0').to_string(),
            });
        }
        Ok(hosts)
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
        // The device leaves right away, so not getting an answer is normal here
        match self.call(device_idx, feat.index, 0x01, &[host_idx]) {
            Err(e) if !e.is_transient() => Err(e),
            _ => Ok(()),
        }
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
        let resp = self.call_retry(device_idx, feat.index, 0x00, &[])?;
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
        self.call_retry(device_idx, feat.index, 0x03, &[0xFF, platform_idx])?;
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

        let count_resp = self.call_retry(device_idx, feat.index, 0x00, &[])?;
        let count = count_resp.params.first().copied().unwrap_or(0);
        let mut out = Vec::with_capacity(count as usize);

        for idx in 0..count {
            let Ok(info) = self.call_retry(device_idx, feat.index, 0x01, &[idx]) else {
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
            let f_key = info.params.get(5).copied().unwrap_or(0);

            let diverted = self
                .call_retry(device_idx, feat.index, 0x02, &[info.params[0], info.params[1]])
                .map(|r| (r.params.get(2).copied().unwrap_or(0) & 0x01) != 0)
                .unwrap_or(false);

            out.push(ControlInfo {
                index: idx,
                cid,
                task_id,
                flags,
                f_key,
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
        self.call_retry(device_idx, feat.index, 0x03, &[hi, lo, flags, 0x00, 0x00])?;
        Ok(())
    }

    /// Write a profile's settings to the device. A device forgets most of them when it reconnects.
    ///
    /// Settings the device rejects are skipped; a timeout or I/O error is returned so the caller
    /// can retry once the device is awake.
    pub fn apply_profile(
        &self,
        device_idx: u8,
        features: &[FeatureEntry],
        s: &ProfileSettings,
    ) -> Result<()> {
        if let Some(dpi) = s.dpi {
            skip_rejected("DPI", self.set_dpi(device_idx, features, dpi))?;
        }
        if let Some(ratchet) = s.smart_shift_ratchet {
            let threshold = s.smart_shift_threshold.unwrap_or(20);
            skip_rejected(
                "SmartShift",
                self.set_smart_shift(device_idx, features, ratchet, threshold),
            )?;
        }
        if s.hires_wheel.is_some() || s.invert_scroll.is_some() {
            let hires = s.hires_wheel.unwrap_or(true);
            let invert = s.invert_scroll.unwrap_or(false);
            skip_rejected(
                "scroll wheel",
                self.set_hires_wheel(device_idx, features, hires, invert),
            )?;
        }
        if let Some(invert) = s.invert_thumb_wheel {
            skip_rejected(
                "thumb wheel",
                self.set_thumb_wheel(device_idx, features, false, invert),
            )?;
        }
        if let Some(inverted) = s.fn_inverted {
            skip_rejected("Fn keys", self.set_fn_inversion(device_idx, features, inverted))?;
        }
        if let Some(platform) = s.os_platform {
            skip_rejected("OS layout", self.set_os_platform(device_idx, features, platform))?;
        }
        let gesture = [GESTURE_BUTTON_CID];
        for &cid in s.remaps.keys().chain(&gesture) {
            if s.diverts(cid) {
                skip_rejected("button", self.sync_divert(device_idx, features, cid, s))?;
            }
        }
        Ok(())
    }

    /// Divert one control, or hand it back to the OS, depending on what the profile does with it.
    pub fn sync_divert(
        &self,
        device_idx: u8,
        features: &[FeatureEntry],
        cid: u16,
        s: &ProfileSettings,
    ) -> Result<()> {
        let divert = s.diverts(cid);
        let raw_xy = divert && cid == GESTURE_BUTTON_CID;
        self.set_control_divert_ex(device_idx, features, cid, divert, raw_xy)
    }
}

fn skip_rejected(what: &str, result: Result<()>) -> Result<()> {
    match result {
        Err(e) if e.is_transient() => Err(e),
        Err(e) => {
            eprintln!("saved {what} setting not applied: {e}");
            Ok(())
        }
        Ok(()) => Ok(()),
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
            instance: "0005:046D:0000.0001".into(),
            vendor_id: 0x046D,
            product_id: 0xB023,
            bus: BusKind::Bluetooth,
            hid_name: "MX Master 3".into(),
            uniq: String::new(),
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

        // Inverted and not diverted, then: touched only (bit 1 must not read as inverted)
        mock.push_ok_bytes(&long_resp(0xFF, 0x0F, 0x01, &[0x00, 0x01]));
        mock.push_ok_bytes(&long_resp(0xFF, 0x0F, 0x01, &[0x01, 0x02]));
        mock.push_ok_bytes(&long_resp(0xFF, 0x0F, 0x02, &[0x00, 0x00]));
        mock.push_ok_bytes(&long_resp(0xFF, 0x09, 0x03, &[0x00, 0xC3, 0x33, 0x00, 0x00]));

        let client = HidppClient::new(&mock);
        let tw = client.get_thumb_wheel(0xFF, &features).unwrap().unwrap();
        assert!(!tw.divert);
        assert!(tw.invert);
        let tw = client.get_thumb_wheel(0xFF, &features).unwrap().unwrap();
        assert!(tw.divert);
        assert!(!tw.invert);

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

    fn reprog_feature() -> Vec<FeatureEntry> {
        vec![FeatureEntry {
            index: 0x09,
            id: id::REPROG_CONTROLS_V4,
            version: 4,
            flags: FeatureFlags(0),
        }]
    }

    fn profile_with_remap(cid: u16) -> ProfileSettings {
        let mut s = ProfileSettings::default();
        s.remaps.insert(
            cid,
            crate::profiles::RemapAction::Command { cmd: "true".into() },
        );
        s
    }

    #[test]
    fn apply_profile_diverts_remapped_keys() {
        let mock = MockTransport::new(mock_mouse());
        mock.push_ok_bytes(&long_resp(0xFF, 0x09, 0x03, &[0x01, 0xAC, 0x23]));
        let client = HidppClient::new(&mock);
        client
            .apply_profile(0xFF, &reprog_feature(), &profile_with_remap(428))
            .unwrap();

        let sent = mock.sent_reports();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].params[..3], [0x01, 0xAC, 0x23]);
    }

    #[test]
    fn apply_profile_reports_a_sleeping_device_so_it_can_be_retried() {
        let mock = MockTransport::new(mock_mouse()); // no replies queued: every request times out
        let client = HidppClient::new(&mock);
        let err = client
            .apply_profile(0xFF, &reprog_feature(), &profile_with_remap(428))
            .unwrap_err();
        assert!(err.is_transient());

        // A setting this device does not have is skipped, not retried forever
        let unsupported = ProfileSettings {
            fn_inverted: Some(true),
            ..Default::default()
        };
        client.apply_profile(0xFF, &reprog_feature(), &unsupported).unwrap();
    }

    #[test]
    fn smart_shift_keeps_the_power_on_default() {
        let mock = MockTransport::new(mock_mouse());
        let features = vec![FeatureEntry {
            index: 0x0D,
            id: id::SMART_SHIFT,
            version: 0,
            flags: FeatureFlags(0),
        }];
        mock.push_ok_bytes(&long_resp(0xFF, 0x0D, 0x01, &[0x02, 0x1E]));
        HidppClient::new(&mock)
            .set_smart_shift(0xFF, &features, true, 30)
            .unwrap();
        assert_eq!(mock.sent_reports()[0].params[..3], [0x02, 0x1E, 0x00]);
    }

    #[test]
    fn a_change_is_retried_when_the_device_was_asleep() {
        let mock = MockTransport::new(mock_mouse());
        mock.push_response(Err(HidppError::Timeout { device_idx: 0xFF }));
        mock.push_ok_bytes(&long_resp(0xFF, 0x09, 0x03, &[0x01, 0xAD, 0x23]));
        HidppClient::new(&mock)
            .set_control_divert(0xFF, &reprog_feature(), 429, true)
            .unwrap();
        assert_eq!(mock.sent_reports().len(), 2);
    }

    #[test]
    fn reads_names_of_paired_computers() {
        let mock = MockTransport::new(mock_mouse());
        let feature = |index, id| FeatureEntry {
            index,
            id,
            version: 2,
            flags: FeatureFlags(0),
        };
        let features = [feature(0x0A, id::CHANGE_HOST), feature(0x0B, id::HOSTS_INFO)];
        mock.push_ok_bytes(&long_resp(0xFF, 0x0A, 0x00, &[3, 0]));
        // As answered by a K980: this PC, a name of 19 bytes in two parts, and a free slot
        mock.push_ok_bytes(&long_resp(0xFF, 0x0B, 0x01, &[0, 1, 4, 1, 5, 24]));
        mock.push_ok_bytes(&long_resp(0xFF, 0x0B, 0x03, b"\x00\x00my-pc"));
        mock.push_ok_bytes(&long_resp(0xFF, 0x0B, 0x01, &[1, 1, 4, 1, 19, 24]));
        mock.push_ok_bytes(&long_resp(0xFF, 0x0B, 0x03, "\u{1}\0Sam\u{2019}s MacBoo".as_bytes()));
        mock.push_ok_bytes(&long_resp(0xFF, 0x0B, 0x03, b"\x01\x0Ek Air"));
        mock.push_ok_bytes(&long_resp(0xFF, 0x0B, 0x01, &[2, 0, 0, 0, 0, 24]));

        let info = HidppClient::new(&mock).get_host_info(0xFF, &features).unwrap().unwrap();
        let hosts: Vec<_> = info.hosts.iter().map(|h| (h.paired, h.name.as_str())).collect();
        assert_eq!(hosts, [(true, "my-pc"), (true, "Sam\u{2019}s MacBook Air"), (false, "")]);
    }
}
