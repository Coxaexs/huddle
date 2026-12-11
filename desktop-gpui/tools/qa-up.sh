#!/bin/zsh
# Brings the test loop up from the Mac: the test copy (wrangler on home :8756), the qa-livekit
# container, and the two tunnels. Safe to run again; it only starts what is down.
# Host details come from `ssh -G home` (not written here: this repo is public).
set -u
remote() { ssh -o ClearAllForwardings=yes home "$@"; }
# 1. Test copy.
if ! remote 'ss -ltn | grep -q "127.0.0.1:8756 "'; then
  remote 'cd ~/.cache/huddle-build && setsid nohup ~/huddle/node_modules/.bin/node ~/huddle/node_modules/wrangler/bin/wrangler.js dev --config dist/server/wrangler.json --persist-to ~/.cache/hoffle-gpui-qa/state --env-file ~/.cache/hoffle-gpui-qa/dev-safe.vars --port 8756 --ip 127.0.0.1 > ~/.cache/hoffle-gpui-qa/server.log 2>&1 < /dev/null & disown' </dev/null >/dev/null 2>&1 &
  echo "starting test copy"
fi
# 2. Test LiveKit, advertising this Mac's LAN address (libwebrtc ignores loopback candidates).
ip=$(ipconfig getifaddr en0)
remote "f=~/.cache/hoffle-gpui-qa/lk/livekit.yaml; grep -q 'node_ip: $ip\$' \$f || { sed -i 's/node_ip: .*/node_ip: $ip/' \$f; docker restart qa-livekit >/dev/null; echo 'livekit node_ip -> $ip'; }; docker start qa-livekit >/dev/null"
# 3. Tunnels.
cfg=$(ssh -G home)
host=$(echo "$cfg" | awk '/^hostname /{print $2}'); user=$(echo "$cfg" | awk '/^user /{print $2}')
key=$(echo "$cfg" | awk '/^identityfile /{print $2; exit}'); proxy=$(echo "$cfg" | sed -n 's/^proxycommand //p')
homeip=$(remote "ip -4 -o addr show scope global | awk '\$2 !~ /^(docker|br-|wg|tailscale|veth)/{split(\$4,a,\"/\"); print a[1]; exit}'")
tun() { ssh -f -N -F /dev/null -o ExitOnForwardFailure=yes -o ServerAliveInterval=30 -o ProxyCommand="$proxy" -i "${key/#\~/$HOME}" "$@" "$user@$host"; }
curl -s -m3 -o /dev/null http://127.0.0.1:18756/ || tun -L 18756:127.0.0.1:8756 -L 17880:127.0.0.1:17880 -L 17881:127.0.0.1:17881
nc -z -G2 $ip 17881 2>/dev/null || tun -L $ip:17881:$homeip:17881
for i in {1..30}; do curl -s -m3 -o /dev/null -w '%{http_code}' http://127.0.0.1:18756/api/auth/session | grep -q 200 && { echo "test copy up"; exit 0; }; sleep 2; done
echo "test copy not answering yet"; exit 1
