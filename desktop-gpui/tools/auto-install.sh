#!/bin/zsh
# Every N minutes (default 10): if the last successful release build is newer than the installed
# app, install it (no build of its own; the agents' builds are the source). Stop it by its PID.
cd "$(dirname "$0")/.."
every=${1:-10}
app="/Applications/Hoffle GPUI.app/Contents/MacOS/Hoffle GPUI"
while true; do
  bin=target/release/hoffle-lite
  if [ -f "$bin" ] && [ "$bin" -nt "$app" ] && [ $(( $(date +%s) - $(stat -f %m "$bin") )) -gt 30 ]; then
    NO_BUILD=1 tools/install-app.sh >/dev/null 2>&1 && echo "$(date +%H:%M) installed"
  fi
  sleep $((every * 60))
done
