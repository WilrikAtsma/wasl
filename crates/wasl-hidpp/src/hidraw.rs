use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::error::{HidppError, Result};
use crate::lock::FileLock;
use crate::report::{HidppReport, REPORT_ID_LONG, REPORT_ID_SHORT};
use crate::transport::{BusKind, HidTransport, TransportInfo};

pub const LOGITECH_VID: u16 = 0x046D;

/// Known Logitech Unifying & Bolt USB receiver PIDs.
const RECEIVER_PIDS: &[u16] = &[
    0xC52B, // Unifying
    0xC52E, // Unifying
    0xC52F, // Unifying
    0xC532, // Unifying
    0xC534, // Unifying
    0xC539, // Lightspeed / Unifying
    0xC53A, // Lightspeed
    0xC548, // Logi Bolt
];

#[derive(Debug, Default)]
struct DescriptorCaps {
    has_hidpp_usage_page: bool,
    supports_short: bool,
    supports_long: bool,
}

/// Walk a binary HID report descriptor item-by-item to detect HID++ usage pages
/// (`0xFF00` / `0xFF43`) and Report IDs (`0x10` / `0x11`).
fn parse_report_descriptor(bytes: &[u8]) -> DescriptorCaps {
    let mut caps = DescriptorCaps::default();
    let mut i = 0;

    while i < bytes.len() {
        let header = bytes[i];
        i += 1;

        // Long item (0xFE)
        if header == 0xFE {
            if i >= bytes.len() {
                break;
            }
            let data_len = bytes[i] as usize;
            i = i.saturating_add(2 + data_len);
            continue;
        }

        let size_code = header & 0x03;
        let data_len = match size_code {
            0 => 0,
            1 => 1,
            2 => 2,
            3 => 4,
            _ => unreachable!(),
        };

        if i + data_len > bytes.len() {
            break;
        }

        let tag_type = header & 0xFC;
        let data = &bytes[i..i + data_len];
        i += data_len;

        match tag_type {
            // Global Usage Page (0x04)
            0x04 if data_len == 2 => {
                let page = u16::from_le_bytes([data[0], data[1]]);
                if page == 0xFF00 || page == 0xFF43 {
                    caps.has_hidpp_usage_page = true;
                }
            }
            // Global Report ID (0x84)
            0x84 if data_len == 1 => {
                if data[0] == REPORT_ID_SHORT {
                    caps.supports_short = true;
                } else if data[0] == REPORT_ID_LONG {
                    caps.supports_long = true;
                }
            }
            _ => {}
        }
    }

    caps
}

fn parse_hid_id(uevent: &str) -> Option<(BusKind, u16, u16, String)> {
    let mut hid_id = None;
    let mut hid_name = String::new();

    for line in uevent.lines() {
        if let Some(val) = line.strip_prefix("HID_ID=") {
            hid_id = Some(val.trim());
        } else if let Some(val) = line.strip_prefix("HID_NAME=") {
            hid_name = val.trim().to_string();
        }
    }

    let id_str = hid_id?;
    let mut parts = id_str.split(':');
    let bus_num = u16::from_str_radix(parts.next()?, 16).ok()?;
    let vid = u16::from_str_radix(parts.next()?, 16).ok()?;
    let pid = u16::from_str_radix(parts.next()?, 16).ok()?;

    let bus = match bus_num {
        0x0003 => BusKind::Usb,
        0x0005 => BusKind::Bluetooth,
        other => BusKind::Unknown(other),
    };

    Some((bus, vid, pid, hid_name))
}

/// Discover all Logitech HID++ capable `/dev/hidraw*` endpoints on the system.
pub fn discover_hidraw_devices() -> Result<Vec<TransportInfo>> {
    let sys_hidraw = Path::new("/sys/class/hidraw");
    let entries = match fs::read_dir(sys_hidraw) {
        Ok(e) => e,
        Err(err) => {
            return Err(HidppError::Io {
                path: sys_hidraw.display().to_string(),
                source: err,
            });
        }
    };

    let mut found = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        let dev_dir = entry.path().join("device");

        let uevent_path = dev_dir.join("uevent");
        let Ok(uevent) = fs::read_to_string(&uevent_path) else {
            continue;
        };

        let Some((bus, vid, pid, hid_name)) = parse_hid_id(&uevent) else {
            continue;
        };

        if vid != LOGITECH_VID {
            continue;
        }

        let rdesc_path = dev_dir.join("report_descriptor");
        let Ok(rdesc) = fs::read(&rdesc_path) else {
            continue;
        };

        let caps = parse_report_descriptor(&rdesc);
        if !caps.has_hidpp_usage_page && !caps.supports_short && !caps.supports_long {
            continue;
        }

        // `device` links to the HID device of this connection: .../0005:046D:B391.0007
        let Some(instance) = fs::canonicalize(&dev_dir)
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        else {
            continue; // unplugged while we were looking
        };

        let dev_path = PathBuf::from("/dev").join(&*name_str);
        found.push(TransportInfo {
            path: dev_path.display().to_string(),
            instance,
            vendor_id: vid,
            product_id: pid,
            bus,
            hid_name,
            uniq: uevent
                .lines()
                .find_map(|line| line.strip_prefix("HID_UNIQ="))
                .unwrap_or_default()
                .to_string(),
            supports_short: caps.supports_short,
            supports_long: caps.supports_long,
            is_receiver: bus == BusKind::Usb && RECEIVER_PIDS.contains(&pid),
        });
    }

    found.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(found)
}

/// Software ID for the next request, rotating through 2..=15 so a late reply to an earlier request
/// is not mistaken for ours. 0 marks device notifications and 1 belongs to the kernel driver.
fn next_software_id() -> u8 {
    static NEXT: OnceLock<AtomicU32> = OnceLock::new();
    let n = NEXT
        .get_or_init(|| AtomicU32::new(std::process::id()))
        .fetch_add(1, Ordering::Relaxed);
    2 + (n % 14) as u8
}

/// Live Linux `/dev/hidraw*` transport.
pub struct HidrawTransport {
    info: TransportInfo,
    file: Mutex<File>,
}

impl HidrawTransport {
    pub fn open(info: TransportInfo) -> Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(&info.path)
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::PermissionDenied {
                    HidppError::PermissionDenied {
                        path: info.path.clone(),
                    }
                } else {
                    HidppError::Io {
                        path: info.path.clone(),
                        source: e,
                    }
                }
            })?;

        Ok(Self {
            info,
            file: Mutex::new(file),
        })
    }
}

impl HidTransport for HidrawTransport {
    fn info(&self) -> &TransportInfo {
        &self.info
    }

    fn request(&self, req: &HidppReport, timeout: Duration) -> Result<HidppReport> {
        let guard = self.file.lock().unwrap();
        let mut file: &File = &guard;

        // Every process that opens the device sees every reply, so allow one request at a time.
        let _lock = FileLock::acquire(file, timeout + Duration::from_secs(2)).ok_or_else(|| {
            HidppError::DeviceBusy {
                path: self.info.path.clone(),
            }
        })?;

        let mut req = req.clone();
        req.sw_id = next_software_id();
        let func_sw = (req.function_id << 4) | req.sw_id;
        let bytes = req.to_bytes();

        // Drain any stale queued notifications/responses before sending our request.
        let mut drain_buf = [0u8; 64];
        while file.read(&mut drain_buf).is_ok() {}

        file.write_all(&bytes).map_err(|e| HidppError::Io {
            path: self.info.path.clone(),
            source: e,
        })?;

        let deadline = Instant::now() + timeout;
        let fd = file.as_raw_fd();
        let mut buf = [0u8; 64];

        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(HidppError::Timeout {
                    device_idx: req.device_idx,
                });
            }

            let timeout_ms = remaining.as_millis().min(i32::MAX as u128) as i32;
            let mut pfd = libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            };

            let rc = unsafe { libc::poll(&mut pfd, 1, timeout_ms) };
            if rc < 0 {
                let err = std::io::Error::last_os_error();
                if err.kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(HidppError::Io {
                    path: self.info.path.clone(),
                    source: err,
                });
            }
            if rc == 0 {
                return Err(HidppError::Timeout {
                    device_idx: req.device_idx,
                });
            }

            let n = match file.read(&mut buf) {
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
                Err(e) => {
                    return Err(HidppError::Io {
                        path: self.info.path.clone(),
                        source: e,
                    })
                }
            };

            let Ok(resp) = HidppReport::from_bytes(&buf[..n]) else {
                continue;
            };

            if resp.device_idx != req.device_idx {
                continue;
            }

            // Errors (HID++ 2.0: 0xFF, 1.0: 0x8F) echo the feature index and function/software ID.
            if resp.feature_idx == 0xFF || resp.feature_idx == 0x8F {
                let offending_feat = (resp.function_id << 4) | resp.sw_id;
                if offending_feat == req.feature_idx && resp.params.first() == Some(&func_sw) {
                    resp.check_error()?;
                }
                continue;
            }
            if resp.sw_id == req.sw_id
                && resp.feature_idx == req.feature_idx
                && resp.function_id == req.function_id
            {
                return Ok(resp);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hidpp_report_descriptor() {
        // Usage Page (0xFF00), Usage (0x01), Collection (App), Report ID (0x10), Report ID (0x11)
        let desc = [
            0x06, 0x00, 0xFF, // Usage Page (0xFF00)
            0x09, 0x01,       // Usage (0x01)
            0xA1, 0x01,       // Collection (Application)
            0x85, 0x10,       // Report ID (0x10)
            0x85, 0x11,       // Report ID (0x11)
            0xC0,             // End Collection
        ];
        let caps = parse_report_descriptor(&desc);
        assert!(caps.has_hidpp_usage_page);
        assert!(caps.supports_short);
        assert!(caps.supports_long);
    }

    #[test]
    fn software_ids_rotate_and_avoid_reserved_values() {
        let ids: Vec<u8> = (0..28).map(|_| next_software_id()).collect();
        assert!(ids.iter().all(|id| (2..=15).contains(id)));
        assert!(ids.windows(2).all(|w| w[0] != w[1]));
    }

    #[test]
    fn ignores_non_hidpp_descriptor() {
        let desc = [
            0x05, 0x01, // Usage Page (Generic Desktop)
            0x09, 0x06, // Usage (Keyboard)
            0xA1, 0x01,
            0xC0,
        ];
        let caps = parse_report_descriptor(&desc);
        assert!(!caps.has_hidpp_usage_page);
        assert!(!caps.supports_short);
        assert!(!caps.supports_long);
    }
}
