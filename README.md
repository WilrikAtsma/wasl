# LogiLinux

Configure Logitech mice and keyboards on Linux. Talks HID++ 2.0 directly to `/dev/hidraw*`, so it does not need Solaar, `logiops` or `ratbagd`.

## Quick start

```bash
make udev      # once: access without root (asks for your password)
make install   # LogiLinux in your apps menu, and the background daemon
```

Then open **LogiLinux** from your apps. Run `make install` again to update, or `make uninstall` to remove it (your settings stay). Closing the window keeps it in the tray.

`make start` runs the app from this folder without installing it, for development.

| Part | What it does |
|---|---|
| App | Change settings, back up and restore |
| Daemon | Remapped buttons, gestures and per-app rules; applies your settings again when a device reconnects |
| CLI | Inspect devices |

The app also works without the daemon, but then remapped buttons, gestures and app rules do nothing.

## Per-app rules

| Desktop | Works for |
|---|---|
| X11 | All apps (needs `xprop`) |
| GNOME on Wayland | All apps, with the extension below. Without it: X11 apps only |
| Other Wayland desktops | X11 apps only |

To install the extension, click **Turn on** in the app (Buttons & Apps), then log out and in once. It shares only the name of the focused app, never window titles.

## Packages

```bash
make bundle   # .deb and .AppImage in apps/logilinux-ui/src-tauri/target/release/bundle/
```

Building needs `libayatana-appindicator3-dev` (tray icon).

- **.deb**: includes the app, daemon, CLI, udev rule and GNOME extension. The daemon starts at the next login.
- **AppImage**: app only. Run `make udev` once, and `make install` for the daemon.
- **AUR** (`packaging/aur`): enable the daemon with `systemctl --user enable --now logilinuxd`.

## Files

| Path in `~/.config/logilinux/` | Content |
|---|---|
| `profiles/<device>.json` | Saved settings. A damaged file is reported, never overwritten |
| `backups/<device>.backup.json` | Your last backup |
| `backups/<device>.before-restore.json` | State just before the last restore |

The battery history is in `~/.local/share/logilinux/battery/<device>.csv` (time, %, charging, lux). Older history comes from UPower. It stays on your computer.

## CLI and tests

```bash
make test
cargo run -p logilinux-cli -- list       # connected devices
cargo run -p logilinux-cli -- features   # HID++ feature table
cargo run -p logilinux-cli -- battery    # battery status
journalctl --user -u logilinuxd -f       # what the daemon is doing
```
