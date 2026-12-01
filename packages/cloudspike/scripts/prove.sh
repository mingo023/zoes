#!/bin/bash
# End to end: pocketd -> spike host -> the relay -> spike dial -> a hello over the relay.
# The relay is a local wrangler dev, or the deployed Worker when RELAY_URL (wss://…) and SPIKE_TOKEN are set.
set -u
ROOT=$(git rev-parse --show-toplevel)
CS="$ROOT/packages/cloudspike"
S=$(mktemp -d "${TMPDIR:-/tmp}"/cs.XXXXXX)
SPIKE_TOKEN="${SPIKE_TOKEN:-prove-$RANDOM-$RANDOM}"
HOST_ID=prove-host
PIDS=()
FAILS=0

limit() { local s=$1; shift; perl -e 'alarm shift; exec @ARGV' "$s" "$@"; }
free_port() { node -e 'const s=require("net").createServer().listen(0,"127.0.0.1",()=>{console.log(s.address().port);s.close()})'; }
check() {
  if [ "$2" = 0 ]; then echo "ok   $1"; else echo "FAIL $1 ${3:-}"; FAILS=$((FAILS + 1)); fi
}
tree() { local c; echo "$1"; for c in $(pgrep -P "$1" 2>/dev/null); do tree "$c"; done; }
cleanup() {
  local all=() p
  for p in "${PIDS[@]}"; do all+=($(tree "$p")); done
  kill "${all[@]}" 2>/dev/null
  sleep 1
  kill -9 "${all[@]}" 2>/dev/null
  for port in "$WORKER_PORT" "$INSPECTOR" "$PORT" "$OWNER" "$LOCAL"; do
    if [ -n "$port" ] && nc -z 127.0.0.1 "$port" 2>/dev/null; then echo "WARN port $port still listening"; fi
  done
}
trap cleanup EXIT
WORKER_PORT=""; INSPECTOR=""; PORT=""; OWNER=""; LOCAL=""

wait_for() {
  local n=$(($1 * 5)); shift
  while [ $n -gt 0 ]; do "$@" >/dev/null 2>&1 && return 0; sleep 0.2; n=$((n - 1)); done
  return 1
}
http_status() {
  curl -s --http1.1 -o /dev/null -w '%{http_code}' --max-time 5 ${2:+-H "$2"} \
    -H 'Connection: Upgrade' -H 'Upgrade: websocket' -H 'Sec-WebSocket-Version: 13' \
    -H 'Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==' "$HTTP_BASE$1"
}
probe() { limit 20 node "$CS/scripts/probe.ts" "ws://127.0.0.1:$LOCAL/" "$1"; }
lines_up() { grep -c "line up" "$S/host.log" 2>/dev/null; }

PORT=$(free_port); OWNER=$(free_port); WORKER_PORT=$(free_port); INSPECTOR=$(free_port); LOCAL=$(free_port)
mkdir -p "$S/home" "$S/h" "$S/claude" "$S/wrangler"
echo "scratch $S"

echo "{\"token\":\"t\",\"port\":$PORT,\"listen\":\"loopback\",\"restore\":{\"resumeAgents\":false},\"ownerListen\":\"127.0.0.1:$OWNER\"}" > "$S/home/config.json"
(cd "$ROOT/packages/pocketd" && limit 300 go build -o "$S/pocketd" ./cmd/pocketd) || { echo "FAIL: build pocketd"; exit 1; }
(cd "$CS" && limit 300 go build -o "$S/spike" ./cmd/spike) || { echo "FAIL: build spike"; exit 1; }
[ -x "$CS/worker/node_modules/.bin/wrangler" ] || { echo "FAIL: run pnpm install first"; exit 1; }

unset POCKETD_SOCK
PK_ENV=(HOME="$S/h" POCKET_HOME="$S/home" CLAUDE_CONFIG_DIR="$S/claude" POCKETD_RESTORE_SHELL=/bin/sh)
env "${PK_ENV[@]}" "$S/pocketd" serve > "$S/pocketd.log" 2>&1 & PIDS+=($!)
wait_for 15 nc -z 127.0.0.1 "$OWNER" || { echo "FAIL: pocketd owner port never opened"; cat "$S/pocketd.log"; exit 1; }
OWNER_TOKEN=$(limit 10 env "${PK_ENV[@]}" "$S/pocketd" pair --json | node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>console.log(JSON.parse(s).token))')
[ -n "$OWNER_TOKEN" ] || { echo "FAIL: no owner token"; exit 1; }

if [ -n "${RELAY_URL:-}" ]; then
  RELAY=$RELAY_URL; HTTP_BASE=${RELAY_URL/#ws/http}
else
  (cd "$CS/worker" && WRANGLER_SEND_METRICS=false CI=1 XDG_CONFIG_HOME="$S/xdg" WRANGLER_LOG_PATH="$S/wrangler/logs" \
    exec ./node_modules/.bin/wrangler dev --ip 127.0.0.1 --port "$WORKER_PORT" --inspector-port "$INSPECTOR" \
    --persist-to "$S/wrangler/state" --var "SPIKE_TOKEN:$SPIKE_TOKEN" > "$S/worker.log" 2>&1) & PIDS+=($!)
  RELAY="ws://127.0.0.1:$WORKER_PORT"; HTTP_BASE="http://127.0.0.1:$WORKER_PORT"
fi
echo "relay $RELAY"
worker_up() { [ "$(http_status /nope "Authorization: Bearer $SPIKE_TOKEN")" = 404 ]; }
wait_for 90 worker_up || { echo "FAIL: worker never came up"; tail -30 "$S/worker.log" 2>/dev/null; exit 1; }

SPIKE_ARGS=(-relay "$RELAY" -host "$HOST_ID" -token "$SPIKE_TOKEN")

echo "== refusals"
check "wrong token gets 401" "$([ "$(http_status /dial/$HOST_ID 'Authorization: Bearer wrong')" = 401 ]; echo $?)"
check "no token gets 401" "$([ "$(http_status /host/$HOST_ID '')" = 401 ]; echo $?)"
check "dial with no host line gets 503" "$([ "$(http_status /dial/$HOST_ID "Authorization: Bearer $SPIKE_TOKEN")" = 503 ]; echo $?)"

"$S/spike" dial "${SPIKE_ARGS[@]}" -listen "127.0.0.1:$LOCAL" > "$S/dial.log" 2>&1 & PIDS+=($!)
wait_for 10 nc -z 127.0.0.1 "$LOCAL" || { echo "FAIL: spike dial never listened"; exit 1; }
OUT=$(probe "$OWNER_TOKEN"); CODE=$?
check "spike dial with no host line drops the client" "$([ "$CODE" = 3 ] || [ "$CODE" = 4 ]; echo $?)" "exit $CODE: $OUT"

start_host() { "$S/spike" host "${SPIKE_ARGS[@]}" -target "127.0.0.1:$OWNER" >> "$S/host.log" 2>&1 & HOST_PID=$!; PIDS+=($HOST_PID); }
echo "== hello through the relay"
start_host
host_up() { [ "$(lines_up)" -gt "$UP" ]; }
UP=0
wait_for 20 host_up || { echo "FAIL: host line never came up"; cat "$S/host.log"; exit 1; }
OUT=$(probe "$OWNER_TOKEN"); CODE=$?
check "owner token gets hello.ok" "$([ "$CODE" = 0 ] && grep -q '^hello.ok' <<<"$OUT"; echo $?)" "exit $CODE: $OUT"
OUT=$(probe "not-a-token"); CODE=$?
check "bad token gets not_paired from pocketd" "$([ "$CODE" = 2 ] && grep -q not_paired <<<"$OUT"; echo $?)" "exit $CODE: $OUT"

echo "== host restart"
kill "$HOST_PID"
dial_refused() { [ "$(http_status /dial/$HOST_ID "Authorization: Bearer $SPIKE_TOKEN")" = 503 ]; }
wait_for 10 dial_refused
check "dial is refused once the host line is gone" "$?"
UP=$(lines_up)
start_host
wait_for 20 host_up
check "a restarted host reconnects" "$?"
OUT=$(probe "$OWNER_TOKEN"); CODE=$?
check "a new hello works after the restart" "$([ "$CODE" = 0 ] && grep -q '^hello.ok' <<<"$OUT"; echo $?)" "exit $CODE: $OUT"

if [ "$FAILS" = 0 ]; then echo PASS; else
  echo "== logs ($S)"; for f in host dial pocketd; do echo "-- $f"; tail -15 "$S/$f.log"; done; tail -20 "$S/worker.log"
  echo "FAIL: $FAILS checks"; exit 1
fi
