#!/bin/bash
# The .deb on a bare system: inside a fresh container (as root) it is installed the way a user installs it, with
# nothing but what the package itself asks for; then the app is started as an ordinary user, has to serve CalDAV,
# end cleanly, and leave nothing behind when the package is removed.
#
#   docker run --rm -v "$PWD:/work" -w /work ubuntu:22.04 bash checks/packages/bare.sh <file.deb>
set -euo pipefail
deb=$(realpath "$1")
export DEBIAN_FRONTEND=noninteractive
echo "── $(. /etc/os-release && echo "$PRETTY_NAME"), $(dpkg --print-architecture) ──"
apt-get update -qq
apt-get install -y -qq --no-install-recommends xvfb xauth dbus-x11 curl ca-certificates iproute2 procps > /dev/null
apt-get install -y -qq --no-install-recommends "$deb" > /dev/null || { echo '  ✗ the package does not install'; exit 1; }
echo "  ✓ installed: $(dpkg-query -W -f '${Package} ${Version}' neutron-calendar-bridge)"
missing=$(ldd /usr/bin/neutron-calendar-bridge | grep 'not found' || true)
[ -z "$missing" ] || { echo "  ✗ the program misses libraries the package does not ask for:"; echo "$missing"; exit 1; }
echo '  ✓ every library the program needs is there'
# (the program that draws Herbert in glass: there, and with every library it is linked to; what it loads when it starts, a
# display's and Vulkan's libraries, no list shows, and without them the app opens its simple window)
[ -x /usr/bin/neutron-glass ] || { echo '  ✗ the glass program is not in the package'; exit 1; }
missing=$(ldd /usr/bin/neutron-glass | grep 'not found' || true)
[ -z "$missing" ] || { echo "  ✗ the glass program misses libraries the package does not ask for:"; echo "$missing"; exit 1; }
echo '  ✓ the glass program is there too, with every library it is linked to'
useradd -m tester
cp "$(dirname "$0")/lib.sh" /tmp/lib.sh
cat > /tmp/run.sh <<'RUN'
set -euo pipefail
. /tmp/lib.sh
fresh
settings
start /usr/bin/neutron-calendar-bridge
running 60 || fail 'the app does not serve CalDAV within a minute'
ok "the app runs and serves CalDAV on port $PORT (no account yet: 503)"
grep -q 'starting; log:' "$LOG" || fail 'the log does not say the app started'
ok "it writes its log: $(grep -m 1 -o 'Neutron Calendar Bridge [0-9.]* starting' "$LOG")"
stop
silent 10 || fail 'the port is still taken after the app ended'
grep -q 'the CalDAV server and the local copies' "$LOG" || fail 'the log does not say the app closed its local copies'
ok 'ended from outside, it closes the CalDAV server and the local copies'
RUN
su tester -c 'bash /tmp/run.sh'
apt-get remove -y -qq neutron-calendar-bridge > /dev/null
left=$(ls -d /usr/bin/neutron-calendar-bridge /usr/bin/neutron-glass 2>/dev/null || true)
[ -z "$left" ] || { echo "  ✗ left behind after removing the package: $left"; exit 1; }
echo '  ✓ removing the package leaves nothing of the program behind'
