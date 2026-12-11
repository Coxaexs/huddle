#!/bin/sh
# Bundles the release build and swaps it into /Applications without touching a running copy:
# the old app keeps running from its old files; reopening it starts the new version.
set -eu
cd "$(dirname "$0")/.."
NO_BUILD=${NO_BUILD:-} scripts/bundle-macos.sh >/dev/null
new="/Applications/.Hoffle GPUI.new.app"; old="/Applications/.Hoffle GPUI.old.app"
rm -rf "$new" "$old"
ditto "target/release/Hoffle GPUI.app" "$new"
[ -d "/Applications/Hoffle GPUI.app" ] && mv "/Applications/Hoffle GPUI.app" "$old"
mv "$new" "/Applications/Hoffle GPUI.app"
rm -rf "$old"
echo "installed $(git -C . rev-parse --short HEAD 2>/dev/null || date +%H:%M)"
