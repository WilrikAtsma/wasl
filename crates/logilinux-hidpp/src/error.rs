use thiserror::Error;

/// Standard HID++ 2.0 error codes returned in `feature_idx == 0xFF` responses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hidpp2ErrorCode {
    Unknown,
    InvalidArgument,
    OutOfRange,
    HardwareError,
    LogitechInternal,
    InvalidFeatureIndex,
    InvalidFunctionId,
    Busy,
    Unsupported,
    Other(u8),
}

impl From<u8> for Hidpp2ErrorCode {
    fn from(code: u8) -> Self {
        match code {
            0x01 => Self::Unknown,
            0x02 => Self::InvalidArgument,
            0x03 => Self::OutOfRange,
            0x04 => Self::HardwareError,
            0x05 => Self::LogitechInternal,
            0x06 => Self::InvalidFeatureIndex,
            0x07 => Self::InvalidFunctionId,
            0x08 => Self::Busy,
            0x09 => Self::Unsupported,
            other => Self::Other(other),
        }
    }
}

impl std::fmt::Display for Hidpp2ErrorCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unknown => write!(f, "Unknown error (0x01)"),
            Self::InvalidArgument => write!(f, "Invalid argument (0x02)"),
            Self::OutOfRange => write!(f, "Out of range (0x03)"),
            Self::HardwareError => write!(f, "Hardware error (0x04)"),
            Self::LogitechInternal => write!(f, "Logitech internal error (0x05)"),
            Self::InvalidFeatureIndex => write!(f, "Invalid feature index (0x06)"),
            Self::InvalidFunctionId => write!(f, "Invalid function ID (0x07)"),
            Self::Busy => write!(f, "Device busy (0x08)"),
            Self::Unsupported => write!(f, "Unsupported (0x09)"),
            Self::Other(c) => write!(f, "HID++ 2.0 error (0x{c:02X})"),
        }
    }
}

#[derive(Debug, Error)]
pub enum HidppError {
    #[error("I/O error on {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("Permission denied opening {path}. Install the udev rules (udev/70-logilinux.rules) or run with appropriate group permissions.")]
    PermissionDenied { path: String },

    #[error("Timed out waiting for HID++ response from device index 0x{device_idx:02X}")]
    Timeout { device_idx: u8 },

    #[error("Timed out waiting for {path}: another LogiLinux process is using the device")]
    DeviceBusy { path: String },

    #[error("Malformed HID++ report: {0}")]
    InvalidReport(String),

    #[error("HID++ 2.0 error from feature index 0x{feature_idx:02X} fn 0x{function_id:02X}: {code}")]
    Protocol20 {
        feature_idx: u8,
        function_id: u8,
        code: Hidpp2ErrorCode,
    },

    #[error("HID++ 1.0 error on register/sub 0x{sub_id:02X}: 0x{code:02X}")]
    Protocol10 { sub_id: u8, code: u8 },

    #[error("Device only supports HID++ 1.0 (protocol {major}.{minor}); HID++ 2.0+ is required")]
    LegacyProtocol { major: u8, minor: u8 },

    #[error("Feature 0x{feature_id:04X} is not supported by this device")]
    FeatureNotSupported { feature_id: u16 },

    #[error("Feature 0x{feature_id:04X} version {actual} is outside supported range [{min}, {max}]")]
    UnsupportedFeatureVersion {
        feature_id: u16,
        actual: u8,
        min: u8,
        max: u8,
    },
}

impl HidppError {
    /// The device was asleep, still connecting or just gone: the same request may work later.
    pub fn is_transient(&self) -> bool {
        matches!(
            self,
            Self::Timeout { .. }
                | Self::DeviceBusy { .. }
                | Self::Io { .. }
                | Self::PermissionDenied { .. }
                | Self::Protocol20 {
                    code: Hidpp2ErrorCode::Busy,
                    ..
                }
        )
    }
}

pub type Result<T> = std::result::Result<T, HidppError>;
