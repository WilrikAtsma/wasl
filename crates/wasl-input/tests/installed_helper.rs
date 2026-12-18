//! Against the installed helper (wasl-input, running as root on the system bus):
//! `cargo test -p wasl-input -- --ignored --nocapture`
//!
//! It makes a virtual keyboard, so no real keyboard is touched, and checks the whole way through the
//! helper: it lists the keyboard, grabs it, makes its copy, turns a key into a signal and captures a
//! key. Only F23 and F24 are pressed: keys no desktop uses.

use std::time::Duration;

use evdev::uinput::VirtualDevice;
use evdev::{AttributeSet, EventType, InputEvent, KeyCode};
use futures_util::StreamExt;

const NAME: &str = "Virtual Test Keyboard";

fn press(keyboard: &mut VirtualDevice, key: KeyCode) {
    keyboard.emit(&[InputEvent::new(EventType::KEY.0, key.0, 1)]).unwrap();
    keyboard.emit(&[InputEvent::new(EventType::KEY.0, key.0, 0)]).unwrap();
}

type Listed = Vec<(String, String, String, String, bool)>;

async fn listed(helper: &zbus::Proxy<'_>) -> Option<(String, bool)> {
    let devices: Listed = helper.call("ListDevices", &()).await.unwrap();
    devices.into_iter().find(|d| d.1 == NAME).map(|d| (d.0, d.4))
}

async fn wait_for(what: &str, mut ok: impl AsyncFnMut() -> bool) {
    for _ in 0..40 {
        if ok().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    panic!("timed out waiting for: {what}");
}

#[tokio::test]
#[ignore]
async fn the_installed_helper_remaps_a_virtual_keyboard() {
    let mut keys = AttributeSet::<KeyCode>::new();
    for key in [KeyCode::KEY_A, KeyCode::KEY_Z, KeyCode::KEY_SPACE, KeyCode::KEY_F23, KeyCode::KEY_F24] {
        keys.insert(key);
    }
    let mut keyboard = VirtualDevice::builder().unwrap().name(NAME).with_keys(&keys).unwrap().build().unwrap();

    let bus = zbus::Connection::system().await.unwrap();
    let helper = zbus::Proxy::new(&bus, "org.wasl.Input", "/org/wasl/Input", "org.wasl.Input").await.unwrap();

    wait_for("the helper lists the virtual keyboard", async || listed(&helper).await.is_some()).await;
    let (id, _) = listed(&helper).await.unwrap();
    eprintln!("listed as {id}");

    let mut triggered = helper.receive_signal("Triggered").await.unwrap();
    let remaps = format!(r#"{{"{}": {{"type": "signal"}}}}"#, KeyCode::KEY_F24.0);
    helper.call::<_, _, ()>("SetRemaps", &(id.as_str(), remaps.as_str())).await.unwrap();
    wait_for("the helper grabs it", async || listed(&helper).await.is_some_and(|(_, remapped)| remapped)).await;
    eprintln!("grabbed");

    let copy = format!("Name=\"Wasl {NAME}\"");
    let devices = std::fs::read_to_string("/proc/bus/input/devices").unwrap();
    assert!(devices.contains(&copy), "no virtual copy {copy}");
    eprintln!("copy made");

    press(&mut keyboard, KeyCode::KEY_F24);
    let signal = tokio::time::timeout(Duration::from_secs(5), triggered.next())
        .await
        .expect("no Triggered signal for F24")
        .unwrap();
    let (device, code): (String, u16) = signal.body().deserialize().unwrap();
    assert_eq!((device.as_str(), code), (id.as_str(), KeyCode::KEY_F24.0));
    eprintln!("F24 became a signal");

    let args = (id.as_str(),);
    let capture = helper.call::<_, _, u16>("CaptureKey", &args);
    let pressing = async {
        tokio::time::sleep(Duration::from_millis(700)).await;
        press(&mut keyboard, KeyCode::KEY_F23);
    };
    let (code, ()) = tokio::join!(capture, pressing);
    assert_eq!(code.unwrap(), KeyCode::KEY_F23.0);
    eprintln!("F23 captured");

    helper.call::<_, _, ()>("SetRemaps", &(id.as_str(), "{}")).await.unwrap();
    wait_for("the helper lets it go", async || listed(&helper).await.is_some_and(|(_, remapped)| !remapped)).await;
    eprintln!("released");
}
