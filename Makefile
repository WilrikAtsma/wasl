.PHONY: start daemon build bundle test udev cli install install-app install-service uninstall

# Launch the LogiLinux desktop app (builds UI + runs native Tauri app)
start:
	npm --prefix apps/logilinux-ui run build
	cargo run --release --manifest-path apps/logilinux-ui/src-tauri/Cargo.toml

# Start the background D-Bus daemon (needed for remapped buttons, gestures and per-app rules)
daemon:
	cargo run --release -p logilinux-daemon

# Build all Rust binaries + UI bundle
build:
	npm --prefix apps/logilinux-ui run build
	cargo build --release
	cargo build --release --manifest-path apps/logilinux-ui/src-tauri/Cargo.toml

# Build installable .deb and .AppImage packages (npx downloads the Tauri CLI if needed)
bundle:
	cargo build --release -p logilinux-daemon -p logilinux-cli
	cd apps/logilinux-ui && npx --yes @tauri-apps/cli@2 build

# Run unit tests (mock HID++ transport)
test:
	cargo test

# Install udev rules for non-root Logitech device access
udev:
	sudo rm -f /etc/udev/rules.d/99-logilinux.rules
	sudo install -m644 udev/70-logilinux.rules /etc/udev/rules.d/70-logilinux.rules
	sudo udevadm control --reload-rules
	sudo udevadm trigger --subsystem-match=hidraw --subsystem-match=misc

# Install everything for this user: the app in the apps menu, the daemon and the CLI. Run it again to update
install: install-service install-app

BIN = $(HOME)/.cargo/bin
SHARE = $(HOME)/.local/share
ICONS = apps/logilinux-ui/src-tauri/icons

install-app:
	npm --prefix apps/logilinux-ui install --no-audit --no-fund
	npm --prefix apps/logilinux-ui run build
	cargo build --release --manifest-path apps/logilinux-ui/src-tauri/Cargo.toml
	install -Dm755 apps/logilinux-ui/src-tauri/target/release/logilinux-ui $(BIN)/logilinux-ui
	install -Dm644 $(ICONS)/icon.png $(SHARE)/icons/hicolor/512x512/apps/logilinux.png
	install -Dm644 $(ICONS)/128x128.png $(SHARE)/icons/hicolor/128x128/apps/logilinux.png
	mkdir -p $(SHARE)/applications
	sed 's|^Exec=.*|Exec=$(BIN)/logilinux-ui|' packaging/logilinux.desktop > $(SHARE)/applications/logilinux.desktop
	touch $(SHARE)/icons/hicolor
	-update-desktop-database -q $(SHARE)/applications

# Remove what `make install` installed. Settings, backups and history stay
uninstall:
	-systemctl --user disable --now logilinuxd.service
	rm -f $(HOME)/.config/systemd/user/logilinuxd.service
	rm -f $(BIN)/logilinuxd $(BIN)/logilinux $(BIN)/logilinux-ui
	rm -f $(SHARE)/applications/logilinux.desktop $(SHARE)/icons/hicolor/*/apps/logilinux.png
	systemctl --user daemon-reload

# Install logilinuxd & logilinux CLI and enable systemd user autostart
install-service:
	cargo build --release -p logilinux-daemon -p logilinux-cli
	install -Dm755 target/release/logilinuxd $(HOME)/.cargo/bin/logilinuxd
	install -Dm755 target/release/logilinux $(HOME)/.cargo/bin/logilinux
	mkdir -p $(HOME)/.config/systemd/user
	sed 's|^ExecStart=.*|ExecStart=%h/.cargo/bin/logilinuxd|' packaging/systemd/logilinuxd.service \
		> $(HOME)/.config/systemd/user/logilinuxd.service
	systemctl --user daemon-reload
	systemctl --user reenable logilinuxd.service
	systemctl --user restart logilinuxd.service

# Run CLI device list
cli:
	cargo run -p logilinux-cli -- list
