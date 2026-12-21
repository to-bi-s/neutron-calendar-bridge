#!/bin/bash
# A package's app, started as it is on this system: it has to serve CalDAV, write its log and end cleanly.
#
#   bash checks/packages/start.sh <program or AppImage>
set -euo pipefail
. "$(dirname "$0")/lib.sh"
fresh
settings
start "$@"
running 60 || fail "$(basename "$1") does not serve CalDAV within a minute"
ok "$(basename "$1") runs and serves CalDAV on port $PORT (no account yet: 503)"
grep -q 'starting; log:' "$LOG" || fail 'the log does not say the app started'
ok "it writes its log: $(grep -o 'Neutron Calendar Bridge [0-9.]* starting' "$LOG" | tail -n 1)"
stop
silent 10 || fail 'the port is still taken after the app ended'
ok 'ended from outside, it is gone and the port is free'
