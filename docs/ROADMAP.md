# Roadmap: every brand

Wasl shows the battery of every Bluetooth device and, from 0.4.0, remaps keys and buttons of any keyboard or mouse. Settings (DPI, lighting) still only work on Logitech devices. These steps take it to every brand.

| Step | What users get | How | Status |
|---|---|---|---|
| 1 | Remap keys and buttons on **any** keyboard or mouse | Root helper `wasl-input` | In 0.4.0; checked end to end with a virtual keyboard |
| 2 | Settings of gaming mice: DPI steps, report rate, lights | libratbag (`ratbagd`) | In 0.4.0; needs a tester with such a mouse |
| 3 | Settings of Razer devices | OpenRazer | Later |
| 4 | Keymaps of Keychron and other QMK keyboards | VIA protocol | Later |

Steps 2 to 4 need testers with those devices.

## Step 1: the root helper

Remapping a key on any device means reading that device and hiding the original key from the desktop. Only root may do that, so a small system service does it. The user's own programs still cannot read what is typed.

```
keyboard ──> wasl-input (root) ──> virtual keyboard ──> desktop
                 │  remaps only what the user set
                 └─ "run a command" ──> wasld (user) runs it as the user
```

| Rule | Why |
|---|---|
| Only the user of the active session may set remaps | Another user, or a program over SSH, cannot take over the keyboard |
| Remaps stay only while that user's `wasld` is connected | Logging out, or a crash, gives every key back |
| Commands never run as root | The helper only signals `wasld`, which runs them as the user |
| A device is only grabbed while it has a remap | Untouched keyboards stay as they are |
| If the helper stops, the kernel gives the keyboard back | No way to lock someone out |

The helper offers on the system bus (`org.wasl.Input`): the list of keyboards and mice, set or clear a device's remaps, and capture the next key pressed (for "press the key you want to change").

Check it on a real kernel, without touching a real keyboard: `cargo test -p wasl-input -- --ignored` makes a virtual keyboard and goes through list, grab, copy, signal and capture.

## Step 2: settings of gaming mice

| Part | What |
|---|---|
| ratbagd | libratbag's service on the system bus (`org.freedesktop.ratbag1`). The .deb recommends it, so apt installs it. It knows the protocol of each brand |
| `wasld` | Lists the mice ratbagd knows, matches each with its keyboard-and-mouse entry (same USB vendor and product), so a mouse shows up once with its remaps and its settings |
| App | DPI steps (which one is active, and its value), report rate, lights (mode, colour, brightness). Each change is written to the mouse at once (`Commit`) |

Logitech mice that Wasl handles over HID++ are left out. Without ratbagd nothing changes. The client is tested against a fake ratbagd built from libratbag's `doc/dbus.rst`; it still needs a real mouse.
