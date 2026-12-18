//! Settings that gaming mice of many brands store in themselves (SteelSeries, Roccat, ASUS,
//! Glorious, Logitech G and more): DPI steps, report rate and lights. Wasl reads and changes them
//! through ratbagd, the service of libratbag, which knows each brand's protocol. Without ratbagd
//! there is simply nothing here.
//!
//! The D-Bus API is libratbag's doc/dbus.rst: set properties of the active profile, then
//! `Device.Commit()` writes them to the mouse.

use serde::{Deserialize, Serialize};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

/// Starts the ID of a mouse that only ratbagd knows (no keyboard or mouse node of the helper).
pub const ID_PREFIX: &str = "ratbag:";
const SERVICE: &str = "org.freedesktop.ratbag1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RatbagDevice {
    pub path: OwnedObjectPath,
    pub name: String,
    /// "USB" or "Bluetooth"
    pub bus: &'static str,
    pub vendor: u16,
    pub product: u16,
}

impl RatbagDevice {
    pub fn id(&self) -> String {
        format!("{ID_PREFIX}{}", self.path.as_str())
    }
}

/// What the app shows and changes: the settings of the active profile.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// The DPI steps the mouse switches between with its DPI button
    pub resolutions: Vec<Resolution>,
    /// The values a step may have, ascending. Empty: the steps cannot be changed.
    pub dpi_choices: Vec<u32>,
    /// Hz, if it can be read
    pub report_rate: Option<u32>,
    pub report_rates: Vec<u32>,
    pub leds: Vec<Led>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resolution {
    pub index: u32,
    /// The x value when x and y differ
    pub dpi: u32,
    pub active: bool,
    pub disabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Led {
    pub index: u32,
    /// 0 off, 1 on, 2 colour cycle, 3 breathing
    pub mode: u32,
    pub modes: Vec<u32>,
    pub color: [u32; 3],
    /// 0 one colour only (no colour to choose), 1 8 bits per colour, 2 1 bit per colour
    pub color_depth: u32,
    pub brightness: u32,
}

/// One change from the app. Each is written to the mouse at once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Change {
    Dpi { resolution: u32, dpi: u32 },
    ActiveResolution { resolution: u32 },
    ReportRate { hz: u32 },
    Led { led: u32, mode: u32, color: [u32; 3], brightness: u32 },
}

async fn proxy<'a>(bus: &zbus::Connection, path: ObjectPath<'a>, interface: &'static str) -> zbus::Result<zbus::Proxy<'a>> {
    zbus::Proxy::new(bus, SERVICE, path, interface).await
}

fn iface(name: &str) -> &'static str {
    match name {
        "Manager" => "org.freedesktop.ratbag1.Manager",
        "Device" => "org.freedesktop.ratbag1.Device",
        "Profile" => "org.freedesktop.ratbag1.Profile",
        "Resolution" => "org.freedesktop.ratbag1.Resolution",
        _ => "org.freedesktop.ratbag1.Led",
    }
}

/// The mice ratbagd knows. An error when ratbagd is not installed or not running.
pub async fn devices(bus: &zbus::Connection) -> zbus::Result<Vec<RatbagDevice>> {
    let manager = proxy(bus, ObjectPath::from_static_str_unchecked("/org/freedesktop/ratbag1"), iface("Manager")).await?;
    let paths: Vec<OwnedObjectPath> = manager.get_property("Devices").await?;
    let mut found = Vec::new();
    for path in paths {
        let device = proxy(bus, path.as_ref(), iface("Device")).await?;
        let Ok(name) = device.get_property::<String>("Name").await else {
            continue; // gone in the meantime
        };
        let model: String = device.get_property("Model").await.unwrap_or_default();
        let Some((bus_name, vendor, product)) = parse_model(&model) else {
            continue;
        };
        found.push(RatbagDevice { path, name, bus: bus_name, vendor, product });
    }
    Ok(found)
}

/// "usb:046d:c08b:0" → USB, 0x046d, 0xc08b. Other forms, such as "unknown", give None.
fn parse_model(model: &str) -> Option<(&'static str, u16, u16)> {
    let mut parts = model.split(':');
    let bus = match parts.next()? {
        "usb" => "USB",
        "bluetooth" => "Bluetooth",
        _ => return None,
    };
    let vendor = u16::from_str_radix(parts.next()?, 16).ok()?;
    let product = u16::from_str_radix(parts.next()?, 16).ok()?;
    Some((bus, vendor, product))
}

async fn active_profile<'a>(bus: &zbus::Connection, device: &'a ObjectPath<'a>) -> zbus::Result<zbus::Proxy<'static>> {
    let device = proxy(bus, device.clone(), iface("Device")).await?;
    let profiles: Vec<OwnedObjectPath> = device.get_property("Profiles").await?;
    for path in profiles {
        let profile = proxy(bus, ObjectPath::from(path).into_owned(), iface("Profile")).await?;
        if profile.get_property::<bool>("IsActive").await.unwrap_or(false) {
            return Ok(profile);
        }
    }
    Err(zbus::Error::Failure("the mouse has no active profile".into()))
}

/// A Resolution is `u`, or `(uu)` when x and y can differ. D-Bus may hand it over wrapped once more.
fn dpi_of(value: &Value<'_>) -> Option<u32> {
    match value {
        Value::U32(dpi) => Some(*dpi),
        Value::Structure(s) => match s.fields() {
            [Value::U32(x), Value::U32(_)] => Some(*x),
            _ => None,
        },
        Value::Value(inner) => dpi_of(inner),
        _ => None,
    }
}

/// The same form as the mouse has: `u`, or `(uu)` with x and y alike.
fn dpi_value(old: &Value<'_>, dpi: u32) -> Value<'static> {
    let new = match old {
        Value::Value(inner) => return dpi_value(inner, dpi),
        Value::Structure(_) => Value::from((dpi, dpi)),
        _ => Value::U32(dpi),
    };
    // The property's type is `v`: the value goes in a variant of its own
    Value::Value(Box::new(new))
}

pub async fn settings(bus: &zbus::Connection, device: &ObjectPath<'_>) -> zbus::Result<Settings> {
    let profile = active_profile(bus, device).await?;
    let mut settings = Settings {
        report_rate: profile.get_property::<u32>("ReportRate").await.ok().filter(|hz| *hz > 0),
        report_rates: profile.get_property("ReportRates").await.unwrap_or_default(),
        ..Settings::default()
    };
    let resolutions: Vec<OwnedObjectPath> = profile.get_property("Resolutions").await.unwrap_or_default();
    for path in resolutions {
        let r = proxy(bus, ObjectPath::from(path).into_owned(), iface("Resolution")).await?;
        let value: OwnedValue = r.get_property("Resolution").await?;
        let Some(dpi) = dpi_of(&value) else {
            continue;
        };
        if settings.dpi_choices.is_empty() {
            settings.dpi_choices = r.get_property("Resolutions").await.unwrap_or_default();
        }
        settings.resolutions.push(Resolution {
            index: r.get_property("Index").await?,
            dpi,
            active: r.get_property("IsActive").await.unwrap_or(false),
            disabled: r.get_property("IsDisabled").await.unwrap_or(false),
        });
    }
    let leds: Vec<OwnedObjectPath> = profile.get_property("Leds").await.unwrap_or_default();
    for path in leds {
        let l = proxy(bus, ObjectPath::from(path).into_owned(), iface("Led")).await?;
        let (r, g, b): (u32, u32, u32) = l.get_property("Color").await.unwrap_or_default();
        settings.leds.push(Led {
            index: l.get_property("Index").await?,
            mode: l.get_property("Mode").await.unwrap_or(0),
            modes: l.get_property("Modes").await.unwrap_or_default(),
            color: [r, g, b],
            color_depth: l.get_property("ColorDepth").await.unwrap_or(0),
            brightness: l.get_property("Brightness").await.unwrap_or(255),
        });
    }
    Ok(settings)
}

/// The object of the active profile's resolution or light with this index.
async fn part(bus: &zbus::Connection, profile: &zbus::Proxy<'_>, list: &str, index: u32, kind: &str) -> zbus::Result<zbus::Proxy<'static>> {
    let paths: Vec<OwnedObjectPath> = profile.get_property(list).await?;
    for path in paths {
        let p = proxy(bus, ObjectPath::from(path).into_owned(), iface(kind)).await?;
        if p.get_property::<u32>("Index").await? == index {
            return Ok(p);
        }
    }
    Err(zbus::Error::Failure(format!("the mouse has no {kind} {index}")))
}

/// Make one change and write it to the mouse.
pub async fn apply(bus: &zbus::Connection, device: &ObjectPath<'_>, change: &Change) -> zbus::Result<()> {
    let profile = active_profile(bus, device).await?;
    match change {
        Change::Dpi { resolution, dpi } => {
            let r = part(bus, &profile, "Resolutions", *resolution, "Resolution").await?;
            let old: OwnedValue = r.get_property("Resolution").await?;
            r.set_property("Resolution", dpi_value(&old, *dpi)).await?;
        }
        Change::ActiveResolution { resolution } => {
            let r = part(bus, &profile, "Resolutions", *resolution, "Resolution").await?;
            r.call::<_, _, ()>("SetActive", &()).await?;
        }
        Change::ReportRate { hz } => profile.set_property("ReportRate", *hz).await?,
        Change::Led { led, mode, color, brightness } => {
            let l = part(bus, &profile, "Leds", *led, "Led").await?;
            l.set_property("Mode", *mode).await?;
            if l.get_property::<u32>("ColorDepth").await.unwrap_or(0) != 0 {
                l.set_property("Color", (color[0], color[1], color[2])).await?;
            }
            l.set_property("Brightness", (*brightness).min(255)).await?;
        }
    }
    proxy(bus, device.clone(), iface("Device")).await?.call::<_, _, ()>("Commit", &()).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_model() {
        assert_eq!(parse_model("usb:1038:1836:0"), Some(("USB", 0x1038, 0x1836)));
        assert_eq!(parse_model("bluetooth:046d:b023:0"), Some(("Bluetooth", 0x046d, 0xb023)));
        assert_eq!(parse_model("unknown"), None);
        assert_eq!(parse_model("usb:zz:1:0"), None);
    }

    #[test]
    fn a_resolution_keeps_its_form() {
        assert_eq!(dpi_of(&Value::U32(800)), Some(800));
        assert_eq!(dpi_of(&Value::from((1600u32, 1200u32))), Some(1600));
        assert_eq!(dpi_of(&Value::Value(Box::new(Value::U32(400)))), Some(400));
        assert_eq!(dpi_value(&Value::U32(800), 1200), Value::Value(Box::new(Value::U32(1200))));
        assert_eq!(
            dpi_value(&Value::from((800u32, 800u32)), 1600),
            Value::Value(Box::new(Value::from((1600u32, 1600u32))))
        );
        assert_eq!(dpi_value(&Value::Value(Box::new(Value::U32(800))), 400), Value::Value(Box::new(Value::U32(400))));
    }

    #[test]
    fn a_change_from_the_app_reads() {
        let change: Change = serde_json::from_str(r#"{"type": "dpi", "resolution": 1, "dpi": 1600}"#).unwrap();
        assert_eq!(change, Change::Dpi { resolution: 1, dpi: 1600 });
        let change: Change =
            serde_json::from_str(r#"{"type": "led", "led": 0, "mode": 1, "color": [255, 0, 0], "brightness": 200}"#).unwrap();
        assert_eq!(change, Change::Led { led: 0, mode: 1, color: [255, 0, 0], brightness: 200 });
    }

    /// A ratbagd with one mouse, as libratbag's doc/dbus.rst describes it, over a private connection.
    mod fake {
        use std::sync::{Arc, Mutex};

        use zbus::interface;
        use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

        #[derive(Debug, Default)]
        pub struct Written {
            pub commits: u32,
            pub dpi: Vec<(u32, u32)>,
            pub active: Option<u32>,
            pub report_rate: Option<u32>,
            pub led: Option<(u32, (u32, u32, u32), u32)>,
        }
        pub type Shared = Arc<Mutex<Written>>;

        fn path(p: &str) -> OwnedObjectPath {
            OwnedObjectPath::try_from(p).unwrap()
        }

        pub struct Manager;
        #[interface(name = "org.freedesktop.ratbag1.Manager")]
        impl Manager {
            #[zbus(property)]
            fn devices(&self) -> Vec<OwnedObjectPath> {
                vec![path("/org/freedesktop/ratbag1/device/event9")]
            }
        }

        pub struct Device(pub Shared);
        #[interface(name = "org.freedesktop.ratbag1.Device")]
        impl Device {
            #[zbus(property)]
            fn name(&self) -> String {
                "Example Gaming Mouse".into()
            }
            #[zbus(property)]
            fn model(&self) -> String {
                "usb:1038:1836:0".into()
            }
            #[zbus(property)]
            fn profiles(&self) -> Vec<OwnedObjectPath> {
                vec![path("/org/freedesktop/ratbag1/profile/event9/p0"), path("/org/freedesktop/ratbag1/profile/event9/p1")]
            }
            fn commit(&self) {
                self.0.lock().unwrap().commits += 1;
            }
        }

        pub struct Profile {
            pub active: bool,
            pub written: Shared,
        }
        #[interface(name = "org.freedesktop.ratbag1.Profile")]
        impl Profile {
            #[zbus(property)]
            fn is_active(&self) -> bool {
                self.active
            }
            #[zbus(property)]
            fn resolutions(&self) -> Vec<OwnedObjectPath> {
                vec![path("/org/freedesktop/ratbag1/resolution/event9/p1/r0"), path("/org/freedesktop/ratbag1/resolution/event9/p1/r1")]
            }
            #[zbus(property)]
            fn leds(&self) -> Vec<OwnedObjectPath> {
                vec![path("/org/freedesktop/ratbag1/led/event9/p1/l0")]
            }
            #[zbus(property)]
            fn report_rate(&self) -> u32 {
                1000
            }
            #[zbus(property)]
            fn set_report_rate(&mut self, hz: u32) {
                self.written.lock().unwrap().report_rate = Some(hz);
            }
            #[zbus(property)]
            fn report_rates(&self) -> Vec<u32> {
                vec![125, 500, 1000]
            }
        }

        pub struct Resolution {
            pub index: u32,
            /// `u`, or `(uu)` for the second step
            pub value: OwnedValue,
            pub written: Shared,
        }
        #[interface(name = "org.freedesktop.ratbag1.Resolution")]
        impl Resolution {
            #[zbus(property)]
            fn index(&self) -> u32 {
                self.index
            }
            #[zbus(property)]
            fn resolution(&self) -> OwnedValue {
                self.value.try_clone().unwrap()
            }
            #[zbus(property)]
            fn set_resolution(&mut self, value: OwnedValue) {
                let dpi = super::dpi_of(&value).expect("a resolution the mouse understands");
                // ratbagd refuses a u for a (uu) step and the other way round
                let same_form = matches!(
                    (Value::from(self.value.try_clone().unwrap()), Value::from(value)),
                    (Value::U32(_), Value::U32(_) | Value::Value(_)) | (Value::Structure(_), Value::Structure(_) | Value::Value(_))
                );
                assert!(same_form, "the form of the resolution changed");
                self.written.lock().unwrap().dpi.push((self.index, dpi));
            }
            #[zbus(property)]
            fn resolutions(&self) -> Vec<u32> {
                vec![400, 800, 1600, 3200]
            }
            #[zbus(property)]
            fn is_active(&self) -> bool {
                self.index == 0
            }
            #[zbus(property)]
            fn is_disabled(&self) -> bool {
                false
            }
            fn set_active(&self) {
                self.written.lock().unwrap().active = Some(self.index);
            }
        }

        pub struct Led(pub Shared);
        #[interface(name = "org.freedesktop.ratbag1.Led")]
        impl Led {
            #[zbus(property)]
            fn index(&self) -> u32 {
                0
            }
            #[zbus(property)]
            fn mode(&self) -> u32 {
                1
            }
            #[zbus(property)]
            fn set_mode(&mut self, mode: u32) {
                let mut w = self.0.lock().unwrap();
                w.led = Some((mode, w.led.map_or((0, 0, 0), |l| l.1), w.led.map_or(0, |l| l.2)));
            }
            #[zbus(property)]
            fn modes(&self) -> Vec<u32> {
                vec![0, 1, 2, 3]
            }
            #[zbus(property)]
            fn color(&self) -> (u32, u32, u32) {
                (0, 128, 255)
            }
            #[zbus(property)]
            fn set_color(&mut self, color: (u32, u32, u32)) {
                let mut w = self.0.lock().unwrap();
                let led = w.led.get_or_insert((0, (0, 0, 0), 0));
                led.1 = color;
            }
            #[zbus(property)]
            fn color_depth(&self) -> u32 {
                1
            }
            #[zbus(property)]
            fn brightness(&self) -> u32 {
                200
            }
            #[zbus(property)]
            fn set_brightness(&mut self, brightness: u32) {
                let mut w = self.0.lock().unwrap();
                let led = w.led.get_or_insert((0, (0, 0, 0), 0));
                led.2 = brightness;
            }
        }
    }

    async fn connect_to_fake() -> (zbus::Connection, zbus::Connection, fake::Shared) {
        let written = fake::Shared::default();
        let (server_end, client_end) = tokio::net::UnixStream::pair().unwrap();
        let guid = zbus::Guid::generate();
        let r = |index: u32, value: Value<'static>| fake::Resolution {
            index,
            value: OwnedValue::try_from(value).unwrap(),
            written: written.clone(),
        };
        let server = zbus::connection::Builder::unix_stream(server_end)
            .server(guid)
            .unwrap()
            .p2p()
            .serve_at("/org/freedesktop/ratbag1", fake::Manager)
            .unwrap()
            .serve_at("/org/freedesktop/ratbag1/device/event9", fake::Device(written.clone()))
            .unwrap()
            .serve_at("/org/freedesktop/ratbag1/profile/event9/p0", fake::Profile { active: false, written: written.clone() })
            .unwrap()
            .serve_at("/org/freedesktop/ratbag1/profile/event9/p1", fake::Profile { active: true, written: written.clone() })
            .unwrap()
            .serve_at("/org/freedesktop/ratbag1/resolution/event9/p1/r0", r(0, Value::U32(800)))
            .unwrap()
            .serve_at("/org/freedesktop/ratbag1/resolution/event9/p1/r1", r(1, Value::from((1600u32, 1600u32))))
            .unwrap()
            .serve_at("/org/freedesktop/ratbag1/led/event9/p1/l0", fake::Led(written.clone()))
            .unwrap()
            .build();
        let client = zbus::connection::Builder::unix_stream(client_end).p2p().build();
        let (server, client) = tokio::join!(server, client);
        (server.unwrap(), client.unwrap(), written)
    }

    #[tokio::test]
    async fn reads_and_changes_a_mouse_through_ratbagd() {
        let (_server, bus, written) = connect_to_fake().await;

        let found = devices(&bus).await.unwrap();
        assert_eq!(found.len(), 1);
        let mouse = &found[0];
        assert_eq!((mouse.name.as_str(), mouse.bus, mouse.vendor, mouse.product), ("Example Gaming Mouse", "USB", 0x1038, 0x1836));
        assert_eq!(mouse.id(), "ratbag:/org/freedesktop/ratbag1/device/event9");

        let s = settings(&bus, &mouse.path.as_ref()).await.unwrap();
        assert_eq!(
            s.resolutions,
            vec![
                Resolution { index: 0, dpi: 800, active: true, disabled: false },
                Resolution { index: 1, dpi: 1600, active: false, disabled: false },
            ]
        );
        assert_eq!(s.dpi_choices, vec![400, 800, 1600, 3200]);
        assert_eq!((s.report_rate, s.report_rates.clone()), (Some(1000), vec![125, 500, 1000]));
        assert_eq!(s.leds, vec![Led { index: 0, mode: 1, modes: vec![0, 1, 2, 3], color: [0, 128, 255], color_depth: 1, brightness: 200 }]);

        let device = mouse.path.as_ref();
        apply(&bus, &device, &Change::Dpi { resolution: 0, dpi: 1600 }).await.unwrap();
        apply(&bus, &device, &Change::Dpi { resolution: 1, dpi: 3200 }).await.unwrap();
        apply(&bus, &device, &Change::ActiveResolution { resolution: 1 }).await.unwrap();
        apply(&bus, &device, &Change::ReportRate { hz: 500 }).await.unwrap();
        apply(&bus, &device, &Change::Led { led: 0, mode: 3, color: [255, 0, 0], brightness: 999 }).await.unwrap();

        let w = written.lock().unwrap();
        assert_eq!(w.dpi, vec![(0, 1600), (1, 3200)]);
        assert_eq!(w.active, Some(1));
        assert_eq!(w.report_rate, Some(500));
        assert_eq!(w.led, Some((3, (255, 0, 0), 255)));
        assert_eq!(w.commits, 5, "every change is written to the mouse");
    }
}
