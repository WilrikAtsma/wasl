use std::collections::HashSet;
use std::fs::OpenOptions;
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::AsRawFd;

use logilinux_hidpp::profiles::{load_profile, GestureMappings, RemapAction};
use logilinux_hidpp::HidppReport;

use crate::uinput::VirtualInput;

const GESTURE_BUTTON_CID: u16 = 195;
const GESTURE_THRESHOLD: i32 = 40;

#[derive(Default)]
pub struct GestureState {
    pub active: bool,
    pub dx: i32,
    pub dy: i32,
}

pub fn pick_gesture_action(gestures: &GestureMappings, dx: i32, dy: i32) -> Option<&RemapAction> {
    if dx.abs() < GESTURE_THRESHOLD && dy.abs() < GESTURE_THRESHOLD {
        return gestures.tap.as_ref();
    }
    if dy.abs() >= dx.abs() {
        if dy < 0 {
            gestures.up.as_ref()
        } else {
            gestures.down.as_ref()
        }
    } else if dx < 0 {
        gestures.left.as_ref()
    } else {
        gestures.right.as_ref()
    }
}

/// Spawn a background thread listening for diverted `0x1B04` button & `rawXY` events
/// on `hidraw_path` and executing configured `/dev/uinput` actions.
pub fn spawn_device_listener(
    hidraw_path: String,
    device_name: String,
    device_idx: u8,
    reprog_feature_idx: u8,
) {
    std::thread::spawn(move || {
        let Ok(mut file) = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(&hidraw_path)
        else {
            eprintln!("listener: failed to open {hidraw_path}");
            return;
        };
        eprintln!("listener: watching {device_name} on {hidraw_path} (0x1B04 @ idx 0x{reprog_feature_idx:02X})");

        let mut vdev = VirtualInput::open().ok();
        let mut prev_pressed: HashSet<u16> = HashSet::new();
        let mut gesture = GestureState::default();
        let fd = file.as_raw_fd();
        let mut buf = [0u8; 64];

        loop {
            let mut pfd = libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            };
            let rc = unsafe { libc::poll(&mut pfd, 1, 1000) };
            if rc < 0 {
                let err = std::io::Error::last_os_error();
                if err.kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                break;
            }
            if rc == 0 {
                continue;
            }
            if (pfd.revents & (libc::POLLERR | libc::POLLHUP)) != 0 {
                break;
            }

            let n = match file.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
                Err(_) => break,
            };

            let Ok(rep) = HidppReport::from_bytes(&buf[..n]) else {
                continue;
            };

            // Only process unsolicited notifications (sw_id == 0) from our device & 0x1B04 index
            if rep.device_idx != device_idx
                || rep.feature_idx != reprog_feature_idx
                || rep.sw_id != 0
            {
                continue;
            }

            if rep.function_id == 0 {
                // divertedButtonsEvent: up to 4 u16 CIDs in params
                let mut now_pressed = HashSet::new();
                let mut i = 0;
                while i + 1 < rep.params.len() && i < 8 {
                    let cid = u16::from_be_bytes([rep.params[i], rep.params[i + 1]]);
                    if cid != 0 {
                        now_pressed.insert(cid);
                    }
                    i += 2;
                }

                let Some(prof) = load_profile(&device_name) else {
                    prev_pressed = now_pressed;
                    continue;
                };

                // Newly pressed buttons
                for &cid in now_pressed.difference(&prev_pressed) {
                    eprintln!("listener: {device_name} pressed CID {cid}");
                    if cid == GESTURE_BUTTON_CID {
                        gesture = GestureState {
                            active: true,
                            dx: 0,
                            dy: 0,
                        };
                    } else if let Some(action) = prof.default_settings.remaps.get(&cid) {
                        eprintln!("listener: executing {action:?} for CID {cid}");
                        match action {
                            RemapAction::Command { cmd } => {
                                let _ = std::process::Command::new("sh").arg("-c").arg(cmd).spawn();
                            }
                            other => {
                                if let Some(ref mut v) = vdev {
                                    v.execute_action(other);
                                }
                            }
                        }
                    }
                }

                // Released gesture button
                if prev_pressed.contains(&GESTURE_BUTTON_CID)
                    && !now_pressed.contains(&GESTURE_BUTTON_CID)
                    && gesture.active
                {
                    if let Some(action) =
                        pick_gesture_action(&prof.default_settings.gestures, gesture.dx, gesture.dy)
                    {
                        match action {
                            RemapAction::Command { cmd } => {
                                let _ = std::process::Command::new("sh").arg("-c").arg(cmd).spawn();
                            }
                            other => {
                                if let Some(ref mut v) = vdev {
                                    v.execute_action(other);
                                }
                            }
                        }
                    }
                    gesture.active = false;
                }

                prev_pressed = now_pressed;
            } else if rep.function_id == 1 && gesture.active && rep.params.len() >= 4 {
                // divertedRawXYEvent: dx (i16 BE), dy (i16 BE)
                let dx = i16::from_be_bytes([rep.params[0], rep.params[1]]) as i32;
                let dy = i16::from_be_bytes([rep.params[2], rep.params[3]]) as i32;
                gesture.dx += dx;
                gesture.dy += dy;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_4way_and_tap_gestures() {
        let gestures = GestureMappings {
            tap: Some(RemapAction::KeyCombo {
                keys: vec!["Super".into()],
            }),
            up: Some(RemapAction::KeyCombo {
                keys: vec!["Ctrl".into(), "Up".into()],
            }),
            down: Some(RemapAction::KeyCombo {
                keys: vec!["Ctrl".into(), "Down".into()],
            }),
            left: Some(RemapAction::KeyCombo {
                keys: vec!["Ctrl".into(), "Left".into()],
            }),
            right: Some(RemapAction::KeyCombo {
                keys: vec!["Ctrl".into(), "Right".into()],
            }),
        };

        assert_eq!(pick_gesture_action(&gestures, 5, -10), gestures.tap.as_ref());
        assert_eq!(pick_gesture_action(&gestures, 10, -120), gestures.up.as_ref());
        assert_eq!(pick_gesture_action(&gestures, 10, 120), gestures.down.as_ref());
        assert_eq!(pick_gesture_action(&gestures, -120, 10), gestures.left.as_ref());
        assert_eq!(pick_gesture_action(&gestures, 120, 10), gestures.right.as_ref());
    }
}
