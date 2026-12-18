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

if [ "$1" = "remove" ]; then
    systemctl --global disable wasld.service || true
    systemctl stop wasl-input.service || true
    pkill -x wasl 2>/dev/null || true # the window
    # Stopping hands remapped keys back to the desktop, before the program is gone
    for user in $(desktop_users); do
        systemctl --user --machine="$user@" stop wasld.service || true
    done
fi
