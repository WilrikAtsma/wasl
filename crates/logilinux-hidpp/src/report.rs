use crate::error::{Hidpp2ErrorCode, HidppError, Result};

pub const REPORT_ID_SHORT: u8 = 0x10;
pub const REPORT_ID_LONG: u8 = 0x11;
pub const REPORT_ID_VERY_LONG: u8 = 0x12;

pub const SHORT_LEN: usize = 7;
pub const LONG_LEN: usize = 20;
pub const VERY_LONG_LEN: usize = 64;

/// Default software ID nibble. The live transport replaces it with a fresh one per request.
pub const SOFTWARE_ID: u8 = 0x0A;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportKind {
    Short,
    Long,
    VeryLong,
}

impl ReportKind {
    pub fn report_id(self) -> u8 {
        match self {
            Self::Short => REPORT_ID_SHORT,
            Self::Long => REPORT_ID_LONG,
            Self::VeryLong => REPORT_ID_VERY_LONG,
        }
    }

    pub fn total_len(self) -> usize {
        match self {
            Self::Short => SHORT_LEN,
            Self::Long => LONG_LEN,
            Self::VeryLong => VERY_LONG_LEN,
        }
    }

    pub fn from_report_id(id: u8) -> Option<Self> {
        match id {
            REPORT_ID_SHORT => Some(Self::Short),
            REPORT_ID_LONG => Some(Self::Long),
            REPORT_ID_VERY_LONG => Some(Self::VeryLong),
            _ => None,
        }
    }
}

/// A decoded HID++ 2.0 report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HidppReport {
    pub kind: ReportKind,
    pub device_idx: u8,
    pub feature_idx: u8,
    pub function_id: u8,
    pub sw_id: u8,
    pub params: Vec<u8>,
}

impl HidppReport {
    pub fn new(
        kind: ReportKind,
        device_idx: u8,
        feature_idx: u8,
        function_id: u8,
        params: &[u8],
    ) -> Result<Self> {
        let max_params = kind.total_len() - 4;
        if params.len() > max_params {
            return Err(HidppError::InvalidReport(format!(
                "params length {} exceeds max {} for {:?}",
                params.len(),
                max_params,
                kind
            )));
        }
        let mut padded = vec![0u8; max_params];
        padded[..params.len()].copy_from_slice(params);

        Ok(Self {
            kind,
            device_idx,
            feature_idx,
            function_id: function_id & 0x0F,
            sw_id: SOFTWARE_ID,
            params: padded,
        })
    }

    /// Serialize into wire bytes (7, 20, or 64 bytes).
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(self.kind.total_len());
        buf.push(self.kind.report_id());
        buf.push(self.device_idx);
        buf.push(self.feature_idx);
        buf.push(((self.function_id & 0x0F) << 4) | (self.sw_id & 0x0F));
        buf.extend_from_slice(&self.params);
        buf.resize(self.kind.total_len(), 0);
        buf
    }

    /// Parse raw bytes read from `/dev/hidraw*`.
    pub fn from_bytes(raw: &[u8]) -> Result<Self> {
        if raw.len() < 4 {
            return Err(HidppError::InvalidReport(format!(
                "report too short: {} bytes",
                raw.len()
            )));
        }
        let kind = ReportKind::from_report_id(raw[0]).ok_or_else(|| {
            HidppError::InvalidReport(format!("unknown report ID 0x{:02X}", raw[0]))
        })?;
        if raw.len() < kind.total_len() {
            return Err(HidppError::InvalidReport(format!(
                "expected at least {} bytes for {:?}, got {}",
                kind.total_len(),
                kind,
                raw.len()
            )));
        }

        let device_idx = raw[1];
        let feature_idx = raw[2];
        let func_sw = raw[3];
        let function_id = (func_sw >> 4) & 0x0F;
        let sw_id = func_sw & 0x0F;
        let params = raw[4..kind.total_len()].to_vec();

        Ok(Self {
            kind,
            device_idx,
            feature_idx,
            function_id,
            sw_id,
            params,
        })
    }

    /// Check if this report represents an HID++ 1.0 or 2.0 error and convert it.
    pub fn check_error(&self) -> Result<()> {
        // HID++ 2.0 error: feature_idx == 0xFF
        if self.feature_idx == 0xFF && self.params.len() >= 3 {
            let offending_feature = self.function_id;
            // In HID++ 2.0 error responses, byte 2 is 0xFF, byte 3 is offending feature index,
            // byte 4 (params[0]) is offending func_sw, byte 5 (params[1]) is error code.
            // Wait: standard HID++ 2.0 error packet layout:
            // [report_id, device_idx, 0xFF, offending_feature_idx, offending_func_sw, error_code, ...]
            let offending_func_sw = self.params[0];
            let err_code = self.params[1];
            return Err(HidppError::Protocol20 {
                feature_idx: (offending_feature << 4) | self.sw_id,
                function_id: (offending_func_sw >> 4) & 0x0F,
                code: Hidpp2ErrorCode::from(err_code),
            });
        }

        // HID++ 1.0 error: sub_id == 0x8F
        if self.feature_idx == 0x8F && self.params.len() >= 2 {
            let sub_id = (self.function_id << 4) | self.sw_id;
            let code = self.params[1];
            return Err(HidppError::Protocol10 { sub_id, code });
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_short_report() {
        let rep = HidppReport::new(ReportKind::Short, 0xFF, 0x00, 0x01, &[0x00, 0x00, 0xAA]).unwrap();
        let bytes = rep.to_bytes();
        assert_eq!(bytes.len(), SHORT_LEN);
        assert_eq!(bytes, vec![0x10, 0xFF, 0x00, 0x1A, 0x00, 0x00, 0xAA]);

        let parsed = HidppReport::from_bytes(&bytes).unwrap();
        assert_eq!(parsed, rep);
    }

    #[test]
    fn roundtrip_long_report() {
        let rep = HidppReport::new(ReportKind::Long, 0x01, 0x05, 0x00, &[0x10, 0x04]).unwrap();
        let bytes = rep.to_bytes();
        assert_eq!(bytes.len(), LONG_LEN);
        assert_eq!(bytes[0], 0x11);
        assert_eq!(bytes[1], 0x01);
        assert_eq!(bytes[2], 0x05);
        assert_eq!(bytes[3], 0x0A);
        assert_eq!(bytes[4], 0x10);
        assert_eq!(bytes[5], 0x04);
        assert!(bytes[6..].iter().all(|&b| b == 0));

        let parsed = HidppReport::from_bytes(&bytes).unwrap();
        assert_eq!(parsed, rep);
    }

    #[test]
    fn detects_hidpp20_error() {
        // [0x11, dev=0xFF, 0xFF, offending_feat=0x03, offending_func_sw=0x1A, err=0x06 (InvalidFeatureIndex), ...]
        let mut raw = vec![0x11, 0xFF, 0xFF, 0x03, 0x1A, 0x06];
        raw.resize(LONG_LEN, 0);
        let parsed = HidppReport::from_bytes(&raw).unwrap();
        let err = parsed.check_error().unwrap_err();
        match err {
            HidppError::Protocol20 {
                feature_idx,
                function_id,
                code,
            } => {
                assert_eq!(feature_idx, 0x03);
                assert_eq!(function_id, 0x01);
                assert_eq!(code, Hidpp2ErrorCode::InvalidFeatureIndex);
            }
            other => panic!("unexpected error: {other:?}"),
        }
    }
}
