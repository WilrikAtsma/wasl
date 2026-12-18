use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::Duration;

use crate::error::{HidppError, Result};
use crate::report::{HidppReport, ReportKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BusKind {
    Usb,
    Bluetooth,
    Unknown(u16),
}

impl std::fmt::Display for BusKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Usb => write!(f, "USB"),
            Self::Bluetooth => write!(f, "Bluetooth"),
            Self::Unknown(id) => write!(f, "Bus(0x{id:04X})"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct TransportInfo {
    pub path: String,
    /// Kernel name of this connection (e.g. `0005:046D:B391.0007`). `/dev/hidrawN` numbers are
    /// reused, but this changes on every (re)connect, so use it to key anything that is cached.
    pub instance: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub bus: BusKind,
    pub hid_name: String,
    /// Serial number or Bluetooth address, empty if the kernel does not know it.
    pub uniq: String,
    pub supports_short: bool,
    pub supports_long: bool,
    pub is_receiver: bool,
}

/// Abstraction over a Logitech HID++ transport (`/dev/hidraw*` or a mock for testing).
pub trait HidTransport: Send + Sync {
    fn info(&self) -> &TransportInfo;

    /// Preferred outgoing report kind for this transport.
    fn preferred_report_kind(&self) -> ReportKind {
        if self.info().supports_long {
            ReportKind::Long
        } else {
            ReportKind::Short
        }
    }

    /// Send an HID++ request and wait for the matching response (ignoring unrelated notifications).
    fn request(&self, req: &HidppReport, timeout: Duration) -> Result<HidppReport>;
}

/// Deterministic in-memory mock transport for unit testing without hardware.
pub struct MockTransport {
    info: TransportInfo,
    sent: Mutex<Vec<HidppReport>>,
    responses: Mutex<VecDeque<Result<HidppReport>>>,
}

impl MockTransport {
    pub fn new(info: TransportInfo) -> Self {
        Self {
            info,
            sent: Mutex::new(Vec::new()),
            responses: Mutex::new(VecDeque::new()),
        }
    }

    pub fn push_response(&self, resp: Result<HidppReport>) {
        self.responses.lock().unwrap().push_back(resp);
    }

    pub fn push_ok_bytes(&self, bytes: &[u8]) {
        let rep = HidppReport::from_bytes(bytes).expect("valid mock response bytes");
        self.push_response(Ok(rep));
    }

    pub fn sent_reports(&self) -> Vec<HidppReport> {
        self.sent.lock().unwrap().clone()
    }
}

impl HidTransport for MockTransport {
    fn info(&self) -> &TransportInfo {
        &self.info
    }

    fn request(&self, req: &HidppReport, _timeout: Duration) -> Result<HidppReport> {
        self.sent.lock().unwrap().push(req.clone());
        self.responses
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(Err(HidppError::Timeout {
                device_idx: req.device_idx,
            }))
    }
}
