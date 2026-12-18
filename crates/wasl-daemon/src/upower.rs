//! Battery of Bluetooth devices of any brand, as UPower knows it. Wasl can only show these:
//! changing their settings needs each brand's own protocol. Logitech devices are left out, because
//! Wasl talks to those itself.

use std::collections::HashMap;

use wasl_hidpp::{BatteryInfo, ChargingStatus};
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

/// Starts the ID of every device from this module, so the app knows it has a battery and nothing else.
pub const ID_PREFIX: &str = "bluetooth:";

#[derive(Debug, Clone, PartialEq)]
pub struct BatteryDevice {
    /// `bluetooth:` and the device's address
    pub id: String,
    pub name: String,
    pub kind: &'static str,
    /// In the same form as for HID++ devices, so the app and the history treat both alike
    pub battery: BatteryInfo,
}

impl BatteryDevice {
    pub fn address(&self) -> &str {
        &self.id[ID_PREFIX.len()..]
    }

    /// False for a device BlueZ found that reports no battery.
    pub fn has_battery(&self) -> bool {
        self.battery.percentage.is_some() || self.battery.level_label.is_some()
    }
}

/// The UPower properties this needs.
#[derive(Debug, Default, Clone)]
struct Properties {
    native_path: String,
    model: String,
    serial: String,
    kind: u32,
    power_supply: bool,
    is_present: bool,
    percentage: f64,
    state: u32,
    level: u32,
}

/// All devices with a battery that UPower knows, except the computer's own and those in `skip`
/// (Bluetooth addresses Wasl already handles itself).
pub async fn battery_devices(bus: &zbus::Connection, skip: &[String]) -> zbus::Result<Vec<BatteryDevice>> {
    let mut found: Vec<BatteryDevice> = all_devices(bus)
        .await?
        .iter()
        .filter_map(|p| from_properties(p, skip))
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(found)
}

async fn all_devices(bus: &zbus::Connection) -> zbus::Result<Vec<Properties>> {
    let upower = zbus::Proxy::new(
        bus,
        "org.freedesktop.UPower",
        "/org/freedesktop/UPower",
        "org.freedesktop.UPower",
    )
    .await?;
    let paths: Vec<OwnedObjectPath> = upower.call("EnumerateDevices", &()).await?;

    let mut found = Vec::new();
    for path in paths {
        let properties = zbus::fdo::PropertiesProxy::builder(bus)
            .destination("org.freedesktop.UPower")?
            .path(path)?
            .build()
            .await?;
        let Ok(all) = properties
            .get_all("org.freedesktop.UPower.Device".try_into()?)
            .await
        else {
            continue; // removed in the meantime
        };
        found.push(read(&all));
    }
    Ok(found)
}

fn read(all: &HashMap<String, OwnedValue>) -> Properties {
    fn get<T: TryFrom<OwnedValue>>(all: &HashMap<String, OwnedValue>, key: &str) -> Option<T> {
        T::try_from(all.get(key)?.try_clone().ok()?).ok()
    }
    Properties {
        native_path: get(all, "NativePath").unwrap_or_default(),
        model: get(all, "Model").unwrap_or_default(),
        serial: get(all, "Serial").unwrap_or_default(),
        kind: get(all, "Type").unwrap_or_default(),
        power_supply: get(all, "PowerSupply").unwrap_or_default(),
        is_present: get(all, "IsPresent").unwrap_or_default(),
        percentage: get(all, "Percentage").unwrap_or_default(),
        state: get(all, "State").unwrap_or_default(),
        level: get(all, "BatteryLevel").unwrap_or_default(),
    }
}

fn from_properties(p: &Properties, skip: &[String]) -> Option<BatteryDevice> {
    let address = p.serial.to_lowercase();
    let is_bluetooth = address.len() == 17 && address.split(':').all(|part| part.len() == 2);
    // The kernel's HID++ driver: Logitech devices, which Wasl reads itself
    let logitech = p.native_path.starts_with("hidpp_battery") || skip.iter().any(|s| s.eq_ignore_ascii_case(&address));
    if p.power_supply || !p.is_present || !is_bluetooth || logitech {
        return None;
    }

    // UPower's BatteryLevel: 1 = none (the percentage is real), otherwise steps
    let level = match p.level {
        8 => Some("Full"),
        6 | 7 => Some("Good"),
        3 => Some("Low"),
        4 => Some("Critical"),
        _ => None,
    };
    Some(BatteryDevice {
        id: format!("{ID_PREFIX}{address}"),
        name: if p.model.is_empty() { "Bluetooth device".into() } else { p.model.clone() },
        kind: kind_name(p.kind),
        battery: BatteryInfo {
            percentage: (p.level <= 1 && p.percentage > 0.0).then(|| p.percentage.round().min(100.0) as u8),
            level_label: level,
            voltage_mv: None,
            charging: match p.state {
                1 => ChargingStatus::Charging,
                4 => ChargingStatus::Complete,
                2 | 3 | 5 | 6 => ChargingStatus::Discharging,
                other => ChargingStatus::Unknown(other as u8),
            },
            rechargeable: None,
            external_power: None,
            source_feature: 0,
        },
    })
}

/// UPower's device types, as the app names them.
fn kind_name(kind: u32) -> &'static str {
    match kind {
        5 => "Mouse",
        6 => "Keyboard",
        8 => "Phone",
        10 => "Tablet",
        12 => "Game controller",
        13 => "Pen",
        14 => "Touchpad",
        17 => "Headset",
        18 => "Speaker",
        19 => "Headphones",
        22 => "Remote control",
        26 => "Watch",
        _ => "Device",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headset() -> Properties {
        Properties {
            native_path: "/org/bluez/hci0/dev_AA_BB_CC_00_11_22".into(),
            model: "Example Headset".into(),
            serial: "AA:BB:CC:00:11:22".into(),
            kind: 17,
            is_present: true,
            percentage: 70.0,
            state: 2,
            level: 1,
            ..Default::default()
        }
    }

    #[test]
    fn shows_a_bluetooth_headset() {
        let d = from_properties(&headset(), &[]).unwrap();
        assert_eq!(d.id, "bluetooth:aa:bb:cc:00:11:22");
        assert_eq!(d.address(), "aa:bb:cc:00:11:22");
        assert_eq!((d.name.as_str(), d.kind), ("Example Headset", "Headset"));
        let b = &d.battery;
        assert_eq!((b.percentage, b.level_label, b.charging), (Some(70), None, ChargingStatus::Discharging));
    }

    #[test]
    fn devices_with_steps_have_no_percentage() {
        let d = from_properties(&Properties { level: 8, percentage: 100.0, state: 4, ..headset() }, &[]).unwrap();
        let b = &d.battery;
        assert_eq!((b.percentage, b.level_label, b.charging), (None, Some("Full"), ChargingStatus::Complete));
        let d = from_properties(&Properties { state: 1, ..headset() }, &[]).unwrap();
        assert_eq!(d.battery.charging, ChargingStatus::Charging);
    }

    #[test]
    fn leaves_out_logitech_the_laptop_and_disconnected_devices() {
        let skip = ["aa:bb:cc:00:11:22".to_string()];
        assert_eq!(from_properties(&headset(), &skip), None);
        let hidpp = Properties { native_path: "hidpp_battery_1".into(), ..headset() };
        assert_eq!(from_properties(&hidpp, &[]), None);
        let laptop = Properties { native_path: "BAT0".into(), serial: "990".into(), power_supply: true, kind: 2, ..headset() };
        assert_eq!(from_properties(&laptop, &[]), None);
        assert_eq!(from_properties(&Properties { is_present: false, ..headset() }, &[]), None);
    }

    /// Against this computer's UPower: `cargo test -p wasl-daemon -- --ignored`
    #[tokio::test]
    #[ignore]
    async fn reads_this_computers_upower() {
        let bus = zbus::Connection::system().await.unwrap();
        let all = all_devices(&bus).await.unwrap();
        for p in &all {
            eprintln!("{} | {} | {} | type {} | {}% | level {} | state {} | present {} | supply {}",
                p.native_path, p.model, p.serial, p.kind, p.percentage, p.level, p.state, p.is_present, p.power_supply);
        }
        assert!(all.iter().any(|p| p.power_supply), "no line power or laptop battery read");
        eprintln!("shown: {:?}", battery_devices(&bus, &[]).await.unwrap());
    }

    #[test]
    fn reads_upower_values() {
        let all: HashMap<String, OwnedValue> = [
            ("Model", OwnedValue::try_from(zbus::zvariant::Value::from("Buds")).unwrap()),
            ("Type", OwnedValue::from(19u32)),
            ("Percentage", OwnedValue::from(42.0f64)),
            ("IsPresent", OwnedValue::from(true)),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        let p = read(&all);
        assert_eq!((p.model.as_str(), p.kind, p.percentage, p.is_present), ("Buds", 19, 42.0, true));
    }
}
