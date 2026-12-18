//! The keyboards and mice of this computer, as the kernel's input devices.

use std::path::PathBuf;

use evdev::{Device, KeyCode, RelativeAxisCode};

/// Virtual devices of Wasl start with this: never remap those, or keys would loop.
pub const OWN_PREFIX: &str = "Wasl ";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputDevice {
    /// Stable across reconnects and reboots, unlike `/dev/input/eventN`
    pub id: String,
    pub path: PathBuf,
    pub name: String,
    pub kind: &'static str,
    /// Bluetooth address, if it has one: lets `wasld` match it with the same device in UPower or HID++
    pub uniq: String,
}

/// A keyboard has letters, a mouse moves and clicks. Hotkey panels, touchpads and the power
/// button are neither.
fn kind(device: &Device) -> Option<&'static str> {
    let keys = device.supported_keys();
    let has = |key: KeyCode| keys.is_some_and(|k| k.contains(key));
    if has(KeyCode::KEY_A) && has(KeyCode::KEY_Z) && has(KeyCode::KEY_SPACE) {
        return Some("Keyboard");
    }
    let moves = device
        .supported_relative_axes()
        .is_some_and(|axes| axes.contains(RelativeAxisCode::REL_X));
    (moves && has(KeyCode::BTN_LEFT)).then_some("Mouse")
}

pub fn id_of(name: &str, uniq: &str, phys: &str) -> String {
    // Bluetooth devices: their address. Wired ones: the port they are plugged into.
    let place = if uniq.is_empty() { phys } else { uniq };
    format!("input:{place}:{name}")
}

pub fn keyboards_and_mice() -> Vec<InputDevice> {
    let mut found: Vec<InputDevice> = evdev::enumerate()
        .filter_map(|(path, device)| {
            let name = device.name().unwrap_or_default().to_string();
            if name.starts_with(OWN_PREFIX) {
                return None;
            }
            let kind = kind(&device)?;
            let uniq = device.unique_name().unwrap_or_default().to_lowercase();
            let phys = device.physical_path().unwrap_or_default();
            Some(InputDevice {
                id: id_of(&name, &uniq, phys),
                path,
                name,
                kind,
                uniq,
            })
        })
        .collect();
    found.sort_by(|a, b| (a.kind, &a.name).cmp(&(b.kind, &b.name)));
    // One device can have several nodes of the same kind: keep the first
    found.dedup_by(|a, b| a.id == b.id);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_survive_a_reconnect() {
        assert_eq!(
            id_of("Keyboard K380", "aa:bb:cc:00:11:22", "c0:3c:59:00:00:01"),
            "input:aa:bb:cc:00:11:22:Keyboard K380"
        );
        assert_eq!(id_of("AT Translated Set 2 keyboard", "", "isa0060/serio0/input0"),
                   "input:isa0060/serio0/input0:AT Translated Set 2 keyboard");
    }

    /// Lists this computer's keyboards and mice: `cargo test -p wasl-input -- --ignored` as root
    #[test]
    #[ignore = "needs access to /dev/input"]
    fn lists_this_computers_devices() {
        for d in keyboards_and_mice() {
            eprintln!("{} | {} | {} | {}", d.kind, d.name, d.path.display(), d.id);
        }
    }
}
