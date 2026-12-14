#!/bin/sh
# Runs pocketd's tests in parts, so the e2e tests, which mostly wait, needn't run one after another.
#   go-test-shard.sh unit   every package but e2e
#   go-test-shard.sh I N    the e2e tests at sorted index I mod N
#   go-test-shard.sh all N  unit and the N e2e parts at once, on this machine
set -eu
self="$(cd "$(dirname "$0")" && pwd)/$(basename "$0")"
cd "$(dirname "$0")/../packages/pocketd"
case $1 in
unit)
  exec go test -timeout 20m $(go list ./... | grep -v '/e2e$')
  ;;
all)
  logs=$(mktemp -d)
  "$self" unit >"$logs/unit" 2>&1 &
  pids=$!
  i=0
  while [ "$i" -lt "$2" ]; do
    "$self" "$i" "$2" >"$logs/$i" 2>&1 &
    pids="$pids $!"
    i=$((i + 1))
  done
  status=0
  for pid in $pids; do
    wait "$pid" || status=1
  done
  for log in "$logs"/*; do
    echo "== $(basename "$log")"
    cat "$log"
  done
  exit $status
  ;;
esac
tests=$(grep -hoE '^func Test[A-Za-z0-9_]+\(' e2e/*_test.go | sed -E 's/^func (Test[A-Za-z0-9_]+).*/\1/' |
  grep -vx TestMain | sort | awk -v i="$1" -v n="$2" '(NR - 1) % n == i' | paste -sd'|' -)
exec go test -timeout 20m -run "^($tests)\$" ./e2e
