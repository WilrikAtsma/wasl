# LogiLinux

Standalone, open-source Linux companion for Logitech mice and keyboards using the HID++ 2.0 protocol directly over `/dev/hidraw*` — no Solaar, `logiops`, or `ratbagd` required.

## Quick Start

### 1. One-time udev setup (non-root access)
```bash
make udev
```

### 2. Launch the Desktop App
```bash
make start
```

*(Optional)* Run the background D-Bus daemon in another terminal:
```bash
make daemon
```

## Build Installable Packages (`.deb` / `.AppImage`)

```bash
make bundle
```

Generated installers will be placed in:
- `apps/logilinux-ui/src-tauri/target/release/bundle/deb/`
- `apps/logilinux-ui/src-tauri/target/release/bundle/appimage/`

## CLI & Tests

```bash
make test                                  # Run mock HID++ unit tests
cargo run -p logilinux-cli -- list         # List connected devices
cargo run -p logilinux-cli -- features     # Dump HID++ 2.0 feature table
cargo run -p logilinux-cli -- battery      # Read detailed battery status
```
