//! Every connected Bluetooth device, as BlueZ knows it. UPower only lists devices whose battery it
//! reads, so without this a mouse that reports no battery is not shown at all. Logitech devices
//! are left out, because Wasl talks to those itself.

use std::collections::HashMap;

use wasl_hidpp::{BatteryInfo, ChargingStatus};
use zbus::zvariant::OwnedValue;

use crate::upower::{BatteryDevice, ID_PREFIX};

/// The BlueZ properties this needs.
#[derive(Debug, Default, Clone)]
struct Properties {
    address: String,
    alias: String,
    icon: String,
    connected: bool,
    /// From BlueZ's Battery1, when the device reports one
    battery: Option<u8>,
}

/// Connected Bluetooth devices, except those in `skip` (addresses Wasl already handles itself).
pub async fn connected_devices(bus: &zbus::Connection, skip: &[String]) -> zbus::Result<Vec<BatteryDevice>> {
    let objects = zbus::fdo::ObjectManagerProxy::builder(bus)
        .destination("org.bluez")?
        .path("/")?
        .build()
        .await?
        .get_managed_objects()
        .await?;
    let mut found: Vec<BatteryDevice> = objects
        .values()
        .filter_map(|interfaces| {
            let find = |name: &str| interfaces.iter().find(|(i, _)| i.as_str() == name).map(|(_, p)| p);
            let device = find("org.bluez.Device1")?;
            from_properties(&read(device, find("org.bluez.Battery1")), skip)
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(found)
}

fn read(device: &HashMap<String, OwnedValue>, battery: Option<&HashMap<String, OwnedValue>>) -> Properties {
    fn get<T: TryFrom<OwnedValue>>(all: &HashMap<String, OwnedValue>, key: &str) -> Option<T> {
        T::try_from(all.get(key)?.try_clone().ok()?).ok()
    }
    Properties {
        address: get(device, "Address").unwrap_or_default(),
        alias: get::<String>(device, "Alias")
            .filter(|a| !a.is_empty())
            .or_else(|| get(device, "Name"))
            .unwrap_or_default(),
        icon: get(device, "Icon").unwrap_or_default(),
        connected: get(device, "Connected").unwrap_or_default(),
        battery: battery.and_then(|b| get(b, "Percentage")),
    }
}

fn from_properties(p: &Properties, skip: &[String]) -> Option<BatteryDevice> {
    let address = p.address.to_lowercase();
    if !p.connected || address.is_empty() || skip.iter().any(|s| s.eq_ignore_ascii_case(&address)) {
        return None;
    }
    Some(BatteryDevice {
        id: format!("{ID_PREFIX}{address}"),
        name: if p.alias.is_empty() { "Bluetooth device".into() } else { p.alias.clone() },
        kind: kind_name(&p.icon),
        battery: BatteryInfo {
            percentage: p.battery.map(|b| b.min(100)),
            level_label: None,
            voltage_mv: None,
            charging: ChargingStatus::Unknown(0),
            rechargeable: None,
            external_power: None,
            source_feature: 0,
        },
    })
}

/// BlueZ's icon names, as the app names the kinds (the same names as for UPower).
fn kind_name(icon: &str) -> &'static str {
    match icon {
        "input-mouse" => "Mouse",
        "input-keyboard" => "Keyboard",
        "input-gaming" => "Game controller",
        "input-tablet" => "Tablet",
        "audio-headset" => "Headset",
        "audio-headphones" => "Headphones",
        "audio-card" => "Speaker",
        "phone" => "Phone",
        _ => "Device",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mouse() -> Properties {
        Properties {
            address: "AA:BB:CC:00:11:22".into(),
            alias: "Example Mouse".into(),
            icon: "input-mouse".into(),
            connected: true,
            battery: None,
        }
    }

    #[test]
    fn shows_a_mouse_that_reports_no_battery() {
        let d = from_properties(&mouse(), &[]).unwrap();
        assert_eq!(d.id, "bluetooth:aa:bb:cc:00:11:22");
        assert_eq!((d.name.as_str(), d.kind), ("Example Mouse", "Mouse"));
        assert!(!d.has_battery());
    }

    #[test]
    fn uses_the_battery_bluez_reports() {
        let d = from_properties(&Properties { battery: Some(64), ..mouse() }, &[]).unwrap();
        assert_eq!(d.battery.percentage, Some(64));
        assert!(d.has_battery());
    }

    #[test]
    fn leaves_out_logitech_and_devices_that_are_not_connected() {
        assert!(from_properties(&mouse(), &["aa:bb:cc:00:11:22".into()]).is_none());
        assert!(from_properties(&Properties { connected: false, ..mouse() }, &[]).is_none());
    }

    /// Against this computer's BlueZ: `cargo test -p wasl-daemon -- --ignored`
    #[tokio::test]
    #[ignore]
    async fn reads_this_computers_bluez() {
        let bus = zbus::Connection::system().await.unwrap();
        for d in connected_devices(&bus, &[]).await.unwrap() {
            eprintln!("{} | {} | {} | battery {:?}", d.id, d.name, d.kind, d.battery.percentage);
        }
    }

    #[test]
    fn a_device_without_a_name_still_gets_one() {
        let d = from_properties(&Properties { alias: String::new(), icon: String::new(), ..mouse() }, &[]).unwrap();
        assert_eq!((d.name.as_str(), d.kind), ("Bluetooth device", "Device"));
    }
}
