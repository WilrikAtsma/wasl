.PHONY: start daemon build bundle test udev cli install-service

# Launch the LogiLinux desktop app (builds UI + runs native Tauri app)
start:
	npm --prefix apps/logilinux-ui run build
	cargo run --release --manifest-path apps/logilinux-ui/src-tauri/Cargo.toml

# Start the background D-Bus daemon (optional; app also works in direct mode)
daemon:
	cargo run --release -p logilinux-daemon

# Build all Rust binaries + UI bundle
build:
	npm --prefix apps/logilinux-ui run build
	cargo build --release
	cargo build --release --manifest-path apps/logilinux-ui/src-tauri/Cargo.toml

# Build installable .deb and .AppImage packages (requires `npm i -g @tauri-apps/cli` or `npx @tauri-apps/cli`)
bundle:
	cd apps/logilinux-ui && npx @tauri-apps/cli build

# Run unit tests (mock HID++ transport)
test:
	cargo test

# Install udev rules for non-root Logitech device access
udev:
	sudo cp udev/99-logilinux.rules /etc/udev/rules.d/
	sudo udevadm control --reload-rules && sudo udevadm trigger

# Install logilinuxd & logilinux CLI and enable systemd user autostart
install-service:
	cargo build --release -p logilinux-daemon -p logilinux-cli
	install -Dm755 target/release/logilinuxd $(HOME)/.cargo/bin/logilinuxd
	install -Dm755 target/release/logilinux $(HOME)/.cargo/bin/logilinux
	install -Dm644 packaging/systemd/logilinuxd.service $(HOME)/.config/systemd/user/logilinuxd.service
	systemctl --user daemon-reload
	systemctl --user enable logilinuxd.service
	systemctl --user restart logilinuxd.service

# Run CLI device list
cli:
	cargo run -p logilinux-cli -- list
