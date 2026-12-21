# Shared by the package trials (bash; sourced). The app runs under a display and a session bus of its own, with its
# data in the usual place of the user who runs the trial: a CI machine or a container, never a desk with a real install.
PORT=${PORT:-33291}
DATA="${XDG_CONFIG_HOME:-$HOME/.config}/neutron-calendar-bridge"
LOG="$DATA/logs/bridge.log"

# Every trial starts from nothing: the app's folder is removed. Hence only on a CI machine or as the user `tester` of
# a throwaway container.
fresh() {
    [ -n "${CI:-}" ] || [ "$(id -un)" = tester ] || { echo 'The package trials remove the app'"'"'s data: they run on a CI machine or in a container only.'; exit 1; }
    rm -rf "$DATA"
}

ok() { printf '  ✓ %s\n' "$*"; }
fail() {
    printf '  ✗ %s\n' "$*"
    if [ -f "$LOG" ]; then echo '--- bridge.log (end) ---'; tail -n 40 "$LOG" | sed -E 's/[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[a-z]{2,}/‹addr›/g'; fi
    if [ -f "${OUT:-}" ]; then echo '--- what the app printed (end) ---'; tail -n 40 "$OUT"; fi
    exit 1
}

# What the local calendar server answers (000: nothing listens; 503: it runs and has no account yet). Asked the way a
# calendar app first asks, which needs no password: a plain GET gets 503 only while the app still starts, 401 after.
answer() { curl -s -o /dev/null -m 3 -w '%{http_code}' -X PROPFIND -H 'Depth: 0' "http://127.0.0.1:$PORT/" 2>/dev/null || true; }
# The process that listens on the port: the app itself.
listener() { ss -Hltnp "sport = :$PORT" 2>/dev/null | sed -n 's/.*pid=\([0-9]*\).*/\1/p' | head -n 1; }

# A port of the trial's own, and whatever else the trial wants in the settings (JSON members, with a leading comma).
settings() { mkdir -p "$DATA"; printf '{"caldavPort":%s%s}\n' "$PORT" "${1:-}" > "$DATA/config.json"; }

start() {
    OUT=$(mktemp)
    setsid xvfb-run -a dbus-run-session -- "$@" > "$OUT" 2>&1 &
}
# (and still a few seconds later: a web view that misses a library ends the app a moment after the server is up)
running() { for _ in $(seq 1 "${1:-60}"); do [ "$(answer)" = 503 ] && { sleep 5; [ "$(answer)" = 503 ]; return; }; sleep 1; done; return 1; }
silent() { for _ in $(seq 1 "${1:-30}"); do [ "$(answer)" = 000 ] && [ -z "$(listener)" ] && return 0; sleep 1; done; return 1; }
# Ends the app as logging out does, and waits until it is gone.
stop() {
    local pid
    pid=$(listener)
    [ -n "$pid" ] || fail 'no app listens on the port'
    kill -TERM "$pid"
    for _ in $(seq 1 "${1:-60}"); do kill -0 "$pid" 2>/dev/null || return 0; sleep 1; done
    fail "the app (pid $pid) did not end within ${1:-60} s"
}
