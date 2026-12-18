.PHONY: start daemon build bundle deb test udev cli install install-app install-service uninstall

# Launch the Wasl desktop app (builds UI + runs native Tauri app)
start:
	npm --prefix apps/wasl-ui run build
	cargo run --release --manifest-path apps/wasl-ui/src-tauri/Cargo.toml

# Start the background D-Bus daemon (needed for remapped buttons, gestures and per-app rules)
daemon:
	cargo run --release -p wasl-daemon

# Build all Rust binaries + UI bundle
build:
	npm --prefix apps/wasl-ui run build
	cargo build --release
	cargo build --release --manifest-path apps/wasl-ui/src-tauri/Cargo.toml

# Build installable .deb and .AppImage packages (npx downloads the Tauri CLI if needed)
bundle:
	cargo build --release -p wasl-daemon -p wasl-cli
	cd apps/wasl-ui && npx --yes @tauri-apps/cli@2 build

# A .deb to send to testers: built in Ubuntu 22.04, so it runs on Ubuntu 22.04+ and Debian 12+. Needs Docker
deb:
	packaging/deb/build-in-docker.sh

# Run unit tests (mock HID++ transport)
test:
	cargo test

# Install udev rules for non-root Logitech device access
udev:
	sudo rm -f /etc/udev/rules.d/99-logilinux.rules /etc/udev/rules.d/70-logilinux.rules
	sudo install -m644 udev/70-wasl.rules /etc/udev/rules.d/70-wasl.rules
	sudo udevadm control --reload-rules
	sudo udevadm trigger --subsystem-match=hidraw --subsystem-match=misc

# Install everything for this user: the app in the apps menu, the daemon and the CLI. Run it again to update
install: install-service install-app

BIN = $(HOME)/.cargo/bin
SHARE = $(HOME)/.local/share
ICONS = apps/wasl-ui/src-tauri/icons

install-app:
	npm --prefix apps/wasl-ui install --no-audit --no-fund
	npm --prefix apps/wasl-ui run build
	cargo build --release --manifest-path apps/wasl-ui/src-tauri/Cargo.toml
	install -Dm755 apps/wasl-ui/src-tauri/target/release/wasl $(BIN)/wasl
	install -Dm644 $(ICONS)/icon.png $(SHARE)/icons/hicolor/512x512/apps/wasl.png
	install -Dm644 $(ICONS)/128x128.png $(SHARE)/icons/hicolor/128x128/apps/wasl.png
	mkdir -p $(SHARE)/applications
	sed 's|^Exec=.*|Exec=$(BIN)/wasl|' packaging/wasl.desktop > $(SHARE)/applications/wasl.desktop
	touch $(SHARE)/icons/hicolor
	-update-desktop-database -q $(SHARE)/applications

# Remove what `make install` installed. Settings, backups and history stay
uninstall:
	-systemctl --user disable --now wasld.service
	rm -f $(HOME)/.config/systemd/user/wasld.service
	rm -f $(BIN)/wasld $(BIN)/waslctl $(BIN)/wasl
	rm -f $(SHARE)/applications/wasl.desktop $(SHARE)/icons/hicolor/*/apps/wasl.png
	systemctl --user daemon-reload

# Install wasld & wasl CLI and enable systemd user autostart
install-service:
	cargo build --release -p wasl-daemon -p wasl-cli
	install -Dm755 target/release/wasld $(HOME)/.cargo/bin/wasld
	install -Dm755 target/release/waslctl $(HOME)/.cargo/bin/waslctl
	mkdir -p $(HOME)/.config/systemd/user
	sed 's|^ExecStart=.*|ExecStart=%h/.cargo/bin/wasld|' packaging/systemd/wasld.service \
		> $(HOME)/.config/systemd/user/wasld.service
	systemctl --user daemon-reload
	systemctl --user reenable wasld.service
	systemctl --user restart wasld.service

# Run CLI device list
cli:
	cargo run -p wasl-cli -- list
