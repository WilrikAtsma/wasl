#!/usr/bin/env bash
# Gives a built .deb another version, such as 0.4.0~build.12 for a build of main.
# Only the control part changes: the files that get installed stay exactly as built.
# Usage: packaging/deb/set-version.sh target/deb/Wasl_0.4.0_amd64.deb 0.4.0~build.12
set -euo pipefail

deb=$(realpath "$1")
version=$2
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

cd "$work"
ar x "$deb"
members=$(ar t "$deb")
mkdir control
tar -xzf control.tar.gz -C control
sed -i "s/^Version: .*/Version: $version/" control/control
grep -q "^Version: $version$" control/control
tar --owner=0 --group=0 --numeric-owner -czf control.tar.gz -C control .
# debian-binary, control, data: dpkg wants them in this order
rm "$deb"
# shellcheck disable=SC2086 # one name per member
ar rc "$deb" $members
