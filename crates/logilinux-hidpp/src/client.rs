use std::time::Duration;

use crate::error::{HidppError, Result};
use crate::features::{id, FeatureEntry, FeatureFlags};
use crate::report::HidppReport;
use crate::transport::HidTransport;

const DEFAULT_TIMEOUT: Duration = Duration::from_millis(1000);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceKind {
    Keyboard,
    RemoteControl,
    Numpad,
    Mouse,
    Trackpad,
    Trackball,
    Presenter,
    Receiver,
    Headset,
    Other(u8),
}

impl From<u8> for DeviceKind {
    fn from(v: u8) -> Self {
        match v {
            0 => Self::Keyboard,
            1 => Self::RemoteControl,
            2 => Self::Numpad,
            3 => Self::Mouse,
            4 => Self::Trackpad,
            5 => Self::Trackball,
            6 => Self::Presenter,
            7 => Self::Receiver,
            8 => Self::Headset,
            other => Self::Other(other),
        }
    }
}

impl std::fmt::Display for DeviceKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Keyboard => write!(f, "Keyboard"),
            Self::RemoteControl => write!(f, "Remote Control"),
            Self::Numpad => write!(f, "Numpad"),
            Self::Mouse => write!(f, "Mouse"),
            Self::Trackpad => write!(f, "Trackpad"),
            Self::Trackball => write!(f, "Trackball"),
            Self::Presenter => write!(f, "Presenter"),
            Self::Receiver => write!(f, "Receiver"),
            Self::Headset => write!(f, "Headset"),
            Self::Other(id) => write!(f, "Device({id})"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChargingStatus {
    Discharging,
    Charging,
    SlowCharging,
    Complete,
    Error,
    Unknown(u8),
}

impl std::fmt::Display for ChargingStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Discharging => write!(f, "Discharging"),
            Self::Charging => write!(f, "Charging"),
            Self::SlowCharging => write!(f, "Slow Charging"),
            Self::Complete => write!(f, "Full / Complete"),
            Self::Error => write!(f, "Charging Error"),
            Self::Unknown(v) => write!(f, "Unknown ({v})"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatteryInfo {
    pub percentage: Option<u8>,
    pub level_label: Option<&'static str>,
    pub voltage_mv: Option<u16>,
    pub charging: ChargingStatus,
    pub rechargeable: Option<bool>,
    pub external_power: Option<bool>,
    pub source_feature: u16,
}

pub struct HidppClient<'a, T: HidTransport + ?Sized> {
    transport: &'a T,
    timeout: Duration,
}

impl<'a, T: HidTransport + ?Sized> HidppClient<'a, T> {
    pub fn new(transport: &'a T) -> Self {
        Self {
            transport,
            timeout: DEFAULT_TIMEOUT,
        }
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Send a request, and once more if the device did not answer: an idle device often misses the
    /// first one while it wakes up. Safe for writes too, because they all set an absolute value.
    pub(crate) fn call_retry(
        &self,
        device_idx: u8,
        feature_idx: u8,
        function_id: u8,
        params: &[u8],
    ) -> Result<HidppReport> {
        match self.call(device_idx, feature_idx, function_id, params) {
            Err(HidppError::Timeout { .. }) => {
                std::thread::sleep(Duration::from_millis(50));
                self.call(device_idx, feature_idx, function_id, params)
            }
            other => other,
        }
    }

    pub(crate) fn call(
        &self,
        device_idx: u8,
        feature_idx: u8,
        function_id: u8,
        params: &[u8],
    ) -> Result<HidppReport> {
        let kind = self.transport.preferred_report_kind();
        let req = HidppReport::new(kind, device_idx, feature_idx, function_id, params)?;
        self.transport.request(&req, self.timeout)
    }

    /// Ping a device index using `IRoot::getProtocolVersion` (`0x0000`, fn 1).
    /// Returns `(major, minor)` protocol version, rejecting HID++ 1.0 devices.
    pub fn ping(&self, device_idx: u8) -> Result<(u8, u8)> {
        let ping_byte = 0xAA;
        let resp = self.call(device_idx, 0x00, 0x01, &[0x00, 0x00, ping_byte])?;
        if resp.params.len() < 3 {
            return Err(HidppError::InvalidReport(
                "ping response shorter than 3 parameter bytes".into(),
            ));
        }
        let major = resp.params[0];
        let minor = resp.params[1];
        if major < 2 {
            return Err(HidppError::LegacyProtocol { major, minor });
        }
        Ok((major, minor))
    }

    /// Resolve a feature ID to its runtime index, type flags, and version via `IRoot::getFeature`.
    pub fn get_feature(&self, device_idx: u8, feature_id: u16) -> Result<Option<FeatureEntry>> {
        let [hi, lo] = feature_id.to_be_bytes();
        let resp = self.call_retry(device_idx, 0x00, 0x00, &[hi, lo, 0x00])?;
        if resp.params.len() < 3 {
            return Err(HidppError::InvalidReport(
                "getFeature response shorter than 3 parameter bytes".into(),
            ));
        }
        let index = resp.params[0];
        if index == 0 {
            return Ok(None);
        }
        Ok(Some(FeatureEntry {
            index,
            id: feature_id,
            flags: FeatureFlags(resp.params[1]),
            version: resp.params[2],
        }))
    }

    /// Enumerate the device's full HID++ 2.0 feature table via `IFeatureSet` (`0x0001`).
    pub fn enumerate_features(&self, device_idx: u8) -> Result<Vec<FeatureEntry>> {
        let fset = self
            .get_feature(device_idx, id::I_FEATURE_SET)?
            .ok_or(HidppError::FeatureNotSupported {
                feature_id: id::I_FEATURE_SET,
            })?;
        fset.require_version(0, 2)?;

        let count_resp = self.call(device_idx, fset.index, 0x00, &[])?;
        let count = count_resp.params.first().copied().unwrap_or(0);

        let mut features = Vec::with_capacity(count as usize + 1);
        for idx in 0..=count {
            let resp = match self.call(device_idx, fset.index, 0x01, &[idx]) {
                Ok(r) => r,
                Err(HidppError::Timeout { .. }) => {
                    std::thread::sleep(Duration::from_millis(60));
                    self.call(device_idx, fset.index, 0x01, &[idx])?
                }
                Err(e) => return Err(e),
            };
            if resp.params.len() < 4 {
                return Err(HidppError::InvalidReport(
                    "getFeatureID response shorter than 4 parameter bytes".into(),
                ));
            }
            let fid = u16::from_be_bytes([resp.params[0], resp.params[1]]);
            let flags = FeatureFlags(resp.params[2]);
            let version = resp.params[3];
            features.push(FeatureEntry {
                index: idx,
                id: fid,
                version,
                flags,
            });
        }

        Ok(features)
    }

    /// Read the marketing/friendly device name via `DeviceName` (`0x0005`).
    pub fn get_device_name(
        &self,
        device_idx: u8,
        features: &[FeatureEntry],
    ) -> Result<Option<String>> {
        let Some(feat) = features.iter().find(|f| f.id == id::DEVICE_NAME) else {
            return Ok(None);
        };
        feat.require_version(0, 5)?;

        let len_resp = self.call_retry(device_idx, feat.index, 0x00, &[])?;
        let total_len = len_resp.params.first().copied().unwrap_or(0) as usize;
        if total_len == 0 || total_len > 64 {
            return Ok(None);
        }

        let mut name_bytes = Vec::with_capacity(total_len);
        while name_bytes.len() < total_len {
            let offset = name_bytes.len() as u8;
            let chunk_resp = self.call_retry(device_idx, feat.index, 0x01, &[offset])?;
            let remaining = total_len - name_bytes.len();
            let take = remaining.min(chunk_resp.params.len());
            if take == 0 {
                break;
            }
            name_bytes.extend_from_slice(&chunk_resp.params[..take]);
        }

        let trimmed = name_bytes
            .iter()
            .copied()
            .take_while(|&b| b != 0)
            .collect::<Vec<u8>>();
        let Ok(name) = String::from_utf8(trimmed) else {
            return Ok(None);
        };
        if name.chars().any(|c| c.is_control()) {
            return Ok(None);
        }
        Ok(Some(name))
    }

    /// Read the device type via `DeviceName::getDeviceType` (`0x0005`, fn 2).
    pub fn get_device_type(
        &self,
        device_idx: u8,
        features: &[FeatureEntry],
    ) -> Result<Option<DeviceKind>> {
        let Some(feat) = features.iter().find(|f| f.id == id::DEVICE_NAME) else {
            return Ok(None);
        };
        feat.require_version(0, 5)?;
        let resp = self.call(device_idx, feat.index, 0x02, &[])?;
        Ok(resp.params.first().copied().map(DeviceKind::from))
    }

    /// Read battery status using `UnifiedBattery` (`0x1004`), `BatteryLevelStatus` (`0x1000`),
    /// or `BatteryVoltage` (`0x1001`), validating feature versions before reading.
    pub fn get_battery(
        &self,
        device_idx: u8,
        features: &[FeatureEntry],
    ) -> Result<Option<BatteryInfo>> {
        if let Some(feat) = features.iter().find(|f| f.id == id::UNIFIED_BATTERY) {
            feat.require_version(0, 5)?;
            let caps = self.call(device_idx, feat.index, 0x00, &[])?;
            let flags = caps.params.get(1).copied().unwrap_or(0);
            let rechargeable = (flags & 0x01) != 0;
            let has_soc = (flags & 0x02) != 0;

            let status = self.call(device_idx, feat.index, 0x01, &[])?;
            let soc = status.params.first().copied().unwrap_or(0);
            let level_mask = status.params.get(1).copied().unwrap_or(0);
            let chg_raw = status.params.get(2).copied().unwrap_or(0);
            let ext_pwr = status.params.get(3).copied().unwrap_or(0) != 0;

            let level_label = match level_mask {
                m if (m & 0x08) != 0 => Some("Full"),
                m if (m & 0x04) != 0 => Some("Good"),
                m if (m & 0x02) != 0 => Some("Low"),
                m if (m & 0x01) != 0 => Some("Critical"),
                _ => None,
            };

            let charging = match chg_raw {
                0 => ChargingStatus::Discharging,
                1 => ChargingStatus::Charging,
                2 => ChargingStatus::SlowCharging,
                3 => ChargingStatus::Complete,
                4 => ChargingStatus::Error,
                other => ChargingStatus::Unknown(other),
            };

            return Ok(Some(BatteryInfo {
                percentage: if has_soc { Some(soc) } else { None },
                level_label,
                voltage_mv: None,
                charging,
                rechargeable: Some(rechargeable),
                external_power: Some(ext_pwr),
                source_feature: id::UNIFIED_BATTERY,
            }));
        }

        if let Some(feat) = features.iter().find(|f| f.id == id::BATTERY_LEVEL_STATUS) {
            feat.require_version(0, 1)?;
            let caps = self.call(device_idx, feat.index, 0x01, &[])?;
            let resp = self.call(device_idx, feat.index, 0x00, &[])?;
            let param = |r: &HidppReport, i: usize| r.params.get(i).copied().unwrap_or(0);

            let charging = match param(&resp, 2) {
                0 => ChargingStatus::Discharging,
                1 | 2 => ChargingStatus::Charging, // 2: final stage
                3 => ChargingStatus::Complete,
                4 => ChargingStatus::SlowCharging,
                5..=7 => ChargingStatus::Error,
                other => ChargingStatus::Unknown(other),
            };
            // Only known while discharging: in every other state the device reports 0.
            let charge = match (charging, param(&resp, 0)) {
                (ChargingStatus::Complete, 0) => Some(100),
                (_, 0) => None,
                (_, charge) => Some(charge),
            };
            // Most devices know a few steps only. Then 100 means "full", not 100%.
            let in_percent = param(&caps, 0) >= 10 && (param(&caps, 1) & 0x02) != 0;
            return Ok(Some(BatteryInfo {
                percentage: charge.filter(|_| in_percent),
                level_label: charge.filter(|_| !in_percent).map(|c| match c {
                    0..=10 => "Critical",
                    11..=30 => "Low",
                    31..=80 => "Good",
                    _ => "Full",
                }),
                voltage_mv: None,
                charging,
                rechargeable: Some((param(&caps, 1) & 0x04) != 0),
                external_power: None,
                source_feature: id::BATTERY_LEVEL_STATUS,
            }));
        }

        if let Some(feat) = features.iter().find(|f| f.id == id::BATTERY_VOLTAGE) {
            feat.require_version(0, 1)?;
            let resp = self.call(device_idx, feat.index, 0x00, &[])?;
            let mv = u16::from_be_bytes([
                resp.params.first().copied().unwrap_or(0),
                resp.params.get(1).copied().unwrap_or(0),
            ]);
            let flags = resp.params.get(2).copied().unwrap_or(0);
            let charging = if (flags & 0x80) != 0 {
                ChargingStatus::Charging
            } else {
                ChargingStatus::Discharging
            };
            return Ok(Some(BatteryInfo {
                percentage: None,
                level_label: None,
                voltage_mv: Some(mv),
                charging,
                rechargeable: None,
                external_power: None,
                source_feature: id::BATTERY_VOLTAGE,
            }));
        }

        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::LONG_LEN;
    use crate::transport::{BusKind, MockTransport, TransportInfo};

    fn mock_info() -> TransportInfo {
        TransportInfo {
            path: "/dev/hidraw99".into(),
            instance: "0005:046D:0000.0001".into(),
            vendor_id: 0x046D,
            product_id: 0xB371,
            bus: BusKind::Bluetooth,
            hid_name: "Slim Solar+ K980".into(),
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
    fn ping_and_enumerate_features_mock() {
        let mock = MockTransport::new(mock_info());
        // 1. ping response: HID++ 4.5
        mock.push_ok_bytes(&long_resp(0xFF, 0x00, 0x01, &[0x04, 0x05, 0xAA]));
        // 2. getFeature(0x0001) -> index 1, flags 0, version 0
        mock.push_ok_bytes(&long_resp(0xFF, 0x00, 0x00, &[0x01, 0x00, 0x00]));
        // 3. IFeatureSet::getCount -> 3 features (indices 0..=3)
        mock.push_ok_bytes(&long_resp(0xFF, 0x01, 0x00, &[0x03]));
        // 4. feature 0: IRoot (0x0000)
        mock.push_ok_bytes(&long_resp(0xFF, 0x01, 0x01, &[0x00, 0x00, 0x00, 0x00]));
        // 5. feature 1: IFeatureSet (0x0001)
        mock.push_ok_bytes(&long_resp(0xFF, 0x01, 0x01, &[0x00, 0x01, 0x00, 0x00]));
        // 6. feature 2: DeviceName (0x0005)
        mock.push_ok_bytes(&long_resp(0xFF, 0x01, 0x01, &[0x00, 0x05, 0x00, 0x00]));
        // 7. feature 3: UnifiedBattery (0x1004) v1
        mock.push_ok_bytes(&long_resp(0xFF, 0x01, 0x01, &[0x10, 0x04, 0x00, 0x01]));

        let client = HidppClient::new(&mock);
        let (maj, min) = client.ping(0xFF).unwrap();
        assert_eq!((maj, min), (4, 5));

        let features = client.enumerate_features(0xFF).unwrap();
        assert_eq!(features.len(), 4);
        assert_eq!(features[2].id, id::DEVICE_NAME);
        assert_eq!(features[3].id, id::UNIFIED_BATTERY);
        assert_eq!(features[3].version, 1);
    }

    #[test]
    fn reads_unified_battery_and_device_name() {
        let mock = MockTransport::new(mock_info());
        let features = vec![
            FeatureEntry {
                index: 2,
                id: id::DEVICE_NAME,
                version: 0,
                flags: FeatureFlags(0),
            },
            FeatureEntry {
                index: 3,
                id: id::UNIFIED_BATTERY,
                version: 1,
                flags: FeatureFlags(0),
            },
        ];

        // DeviceName::getCount -> 16 bytes ("Slim Solar+ K980")
        mock.push_ok_bytes(&long_resp(0xFF, 0x02, 0x00, &[16]));
        // DeviceName::getName(0) -> 16 bytes
        mock.push_ok_bytes(&long_resp(0xFF, 0x02, 0x01, b"Slim Solar+ K980"));
        // UnifiedBattery::getCapabilities -> levels=0x0F, flags=0x03 (rechargeable + SOC)
        mock.push_ok_bytes(&long_resp(0xFF, 0x03, 0x00, &[0x0F, 0x03]));
        // UnifiedBattery::getStatus -> 87%, level=Good(0x04), Charging(1), ext_pwr=1
        mock.push_ok_bytes(&long_resp(0xFF, 0x03, 0x01, &[87, 0x04, 0x01, 0x01]));

        let client = HidppClient::new(&mock);
        let name = client.get_device_name(0xFF, &features).unwrap();
        assert_eq!(name.as_deref(), Some("Slim Solar+ K980"));

        let bat = client.get_battery(0xFF, &features).unwrap().unwrap();
        assert_eq!(bat.percentage, Some(87));
        assert_eq!(bat.level_label, Some("Good"));
        assert_eq!(bat.charging, ChargingStatus::Charging);
        assert_eq!(bat.rechargeable, Some(true));
        assert_eq!(bat.external_power, Some(true));
    }

    #[test]
    fn rejects_unsupported_feature_version() {
        let mock = MockTransport::new(mock_info());
        let features = vec![FeatureEntry {
            index: 3,
            id: id::UNIFIED_BATTERY,
            version: 9, // unsupported future version
            flags: FeatureFlags(0),
        }];

        let client = HidppClient::new(&mock);
        let err = client.get_battery(0xFF, &features).unwrap_err();
        assert!(matches!(
            err,
            HidppError::UnsupportedFeatureVersion {
                feature_id: id::UNIFIED_BATTERY,
                actual: 9,
                min: 0,
                max: 5
            }
        ));
        assert!(mock.sent_reports().is_empty());
    }

    #[test]
    fn rejects_legacy_hidpp10() {
        let mock = MockTransport::new(mock_info());
        mock.push_ok_bytes(&long_resp(0xFF, 0x00, 0x01, &[0x01, 0x00, 0xAA]));

        let client = HidppClient::new(&mock);
        let err = client.ping(0xFF).unwrap_err();
        assert!(matches!(
            err,
            HidppError::LegacyProtocol { major: 1, minor: 0 }
        ));
    }

    #[test]
    fn step_battery_has_no_percentage_and_no_level_while_charging() {
        let features = vec![FeatureEntry {
            index: 8,
            id: id::BATTERY_LEVEL_STATUS,
            version: 1,
            flags: FeatureFlags(0),
        }];
        // (charge, status) as sent by an MX Master 3, which knows 4 steps
        let read = |charge: u8, status: u8| {
            let mock = MockTransport::new(mock_info());
            mock.push_ok_bytes(&long_resp(0xFF, 0x08, 0x01, &[4, 0x04, 0xC0, 0x78]));
            mock.push_ok_bytes(&long_resp(0xFF, 0x08, 0x00, &[charge, 0, status]));
            let b = HidppClient::new(&mock).get_battery(0xFF, &features).unwrap().unwrap();
            assert_eq!(b.percentage, None);
            (b.level_label, b.charging)
        };
        assert_eq!(read(100, 0), (Some("Full"), ChargingStatus::Discharging));
        assert_eq!(read(20, 0), (Some("Low"), ChargingStatus::Discharging));
        assert_eq!(read(0, 1), (None, ChargingStatus::Charging));
        assert_eq!(read(0, 3), (Some("Full"), ChargingStatus::Complete));
    }
}
