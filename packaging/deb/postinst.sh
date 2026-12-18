#!/bin/sh
set -e

# Users with a desktop open now
desktop_users() {
    for session in $(loginctl list-sessions --no-legend 2>/dev/null | awk '{print $1}'); do
        [ "$(loginctl show-session "$session" -p Class --value 2>/dev/null)" = user ] || continue
        case "$(loginctl show-session "$session" -p Type --value 2>/dev/null)" in
            x11 | wayland) loginctl show-session "$session" -p Name --value ;;
        esac
    done | sort -u
}

if [ "$1" = "configure" ]; then
    # The root helper starts when Wasl asks for it; after an update, the new version
    systemctl daemon-reload || true
    systemctl try-restart wasl-input.service || true
    udevadm control --reload-rules || true
    udevadm trigger --subsystem-match=hidraw --subsystem-match=misc || true
    # Starts at every login, for every user
    systemctl --global enable wasld.service || true
    # The window of LogiLinux, the old name, keeps running after its package is gone
    pkill -x logilinux-ui 2>/dev/null || true
    # An open window of the old version does not know what the new service sends: close it
    pkill -x wasl 2>/dev/null || true
    # And now for who is logged in, so nobody has to log in again. After an update: the new version
    for user in $(desktop_users); do
        systemctl --user --machine="$user@" daemon-reload || true
        systemctl --user --machine="$user@" restart wasld.service || true
    done
fi
