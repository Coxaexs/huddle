#!/bin/sh
# Makes a fresh session token for a fake test user on the local test copy and prints it.
# usage: tools/qa-session.sh qa-user-1 > /some/private/file   (never paste the token anywhere)
set -eu
user=${1:-qa-user-1}
tok=$(openssl rand -hex 32)
hash=$(printf %s "$tok" | shasum -a 256 | cut -d' ' -f1)
ssh -o ClearAllForwardings=yes home "db=\$(ls ~/.cache/hoffle-gpui-qa/state/v3/d1/miniflare-D1DatabaseObject/*.sqlite | grep -v metadata | head -1); sqlite3 \"\$db\" \"INSERT INTO sessions VALUES('$hash','$user',datetime('now'),datetime('now','+60 days'),'qa','127.0.0.1',datetime('now'));\""
printf %s "$tok"
