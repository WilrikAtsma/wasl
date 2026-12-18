# Roadmap: every brand

Wasl shows the battery of every Bluetooth device and, from 0.4.0, remaps keys and buttons of any keyboard or mouse. Settings (DPI, lighting) still only work on Logitech devices. These steps take it to every brand.

| Step | What users get | How | Status |
|---|---|---|---|
| 1 | Remap keys and buttons on **any** keyboard or mouse | Root helper `wasl-input` | In 0.4.0, testing |
| 2 | Settings of gaming mice: DPI, buttons, lighting | libratbag (`ratbagd`) | Next |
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
