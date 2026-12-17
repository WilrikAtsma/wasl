# What Solaar can do that LogiLinux can't (yet)

Compared on 2026-12-17: Solaar 1.1.19 against LogiLinux, on an MX Master 3 (mouse) and a Signature Slim Solar+ (keyboard), both over Bluetooth.

## Build first

| # | Feature | Today | What is needed |
|---|---|---|---|
| 1 | **Any shortcut on any key** | Fixed list of actions, or a custom command | App: a field that records a shortcut. Daemon: more key names (F1–F12, digits, Delete, Home…) |
| 2 | **Side wheel for volume** (or another action) | Can only reverse its direction | Daemon: handle the wheel's events. Profile and app: an action per direction |
| 3 | **Turn off Caps Lock, Num Lock, Scroll Lock, Insert or the Windows key** | Not available | Read and write feature `0x4521`, save it in the profile, add toggles in the app |

### Where to start in the code

1. **Shortcuts:** `RemapAction::KeyCombo` already exists and is sent by `send_combo`. Add names in `key_name_to_code` (`crates/logilinux-daemon/src/uinput.rs`); the list in the app is `BASIC_ACTIONS` (`App.tsx`). Unknown names are now skipped silently: show an error instead.
2. **Side wheel:** `set_thumb_wheel` can already divert the wheel, but `listen` (`listener.rs`) ignores its events, and `apply_profile` always sets divert to `false`. In Solaar, event 0 of feature `0x2150` starts with the movement as a signed 16-bit number. While diverted, the wheel no longer scrolls sideways.
3. **Turn off keys:** the keyboard does this itself, no daemon needed. In Solaar: function 0 = which keys can be turned off, 1 = read, 2 = write. Bits: Caps Lock `0x01`, Num Lock `0x02`, Scroll Lock `0x04`, Insert `0x08`, Windows `0x10`. The ID is already in `features.rs` (`KEYBOARD_DISABLE_KEYS`).

## Maybe later

| Feature | Today |
|---|---|
| Mouse click as a key action | Not available |
| A different key action per app | Per app: only mouse speed and F-keys / media keys |
| Slider for when the scroll wheel switches to free spin | Saved in the profile (`smart_shift_threshold`), not shown in the app |
| Firmware version | Not shown |

## Not planned

| Feature | Why |
|---|---|
| Advanced rules (several steps, delays, conditions) | A custom command covers most of it |
| Pairing with a USB receiver | Both devices use Bluetooth |
| Backlight, RGB, gaming keys and profiles, headset sound, vibration | These devices don't have them |
