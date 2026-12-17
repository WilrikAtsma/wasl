#!/bin/sh
set -e
if [ "$1" = "configure" ]; then
    udevadm control --reload-rules || true
    udevadm trigger --subsystem-match=hidraw --subsystem-match=misc || true
    # Starts at the next login, for every user
    systemctl --global enable logilinuxd.service || true
fi
