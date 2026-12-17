#!/bin/sh
set -e
if [ "$1" = "remove" ]; then
    systemctl --global disable logilinuxd.service || true
fi
