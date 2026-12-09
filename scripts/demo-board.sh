#!/usr/bin/env bash
# Fill a board with a small, realistic mix of tasks for trying `cork inspect`.
# Every worker is a dummy shell command: no agent runs and nothing costs money.
# The costs shown are made up and written by the dummy commands themselves.
#
#   CORK_HOME=/tmp/cork-demo cork board up --port 7421
#   CORK_HOME=/tmp/cork-demo scripts/demo-board.sh
#   CORK_HOME=/tmp/cork-demo cork board open
set -euo pipefail
CORK=${CORK:-cork}
# Tasks in a project's channel run from that project's folder (24.7), so the
# dummy workers run from a throwaway `shop` folder.
shop=$(mktemp -d)/shop
mkdir -p "$shop" && : > "$shop/cork.toml"
id() { "$CORK" --json task create "$@" | sed -n 's/.*"id": *"\([^"]*\)".*/\1/p' | head -1; }

# A dummy worker: claims one task, writes a usage record, exits with $2.
work() { # <profile> <exit> <pool> <model> <cost> <task>
  (cd "$shop" && CORK_POOL=$3 CORK_MODEL=$4 "$CORK" --as "$1" task run "$6" -- \
    sh -c "printf '{\"cost_usd\":$5,\"input_tokens\":12000,\"output_tokens\":900,\"turns\":4}' > \"\$CORK_USAGE\"; exit $2" \
    >/dev/null 2>&1) || true
}

a=$(id shop/work "Trim export memory" --label feature=export)
b=$(id shop/work "Stream export in pages" --label feature=export)
c=$(id shop/docs "Document the stats route" --label feature=guides)
d=$(id shop/work "Fix lease renew race" --label feature=leases)
e=$(id shop/work "Add channel wildcards to tail")
f=$(id shop/docs "Write the board view guide" --after "$c" --label feature=guides)
g=$(id shop/work "Release 0.3.0 notes" --after "$a,$b" --label feature=export)
h=$(id shop/work "Check export on 1,000 tasks" --after "$b" --label feature=export)
i=$(id shop/work "Pick the default lease" --label feature=leases)
j=$(id shop/docs "Tidy the README badges")
k=$(id shop/work "Benchmark the fold")
id shop/work "Try a SQLite page cache" >/dev/null
id shop/docs "Spell-check HANDOFF" >/dev/null
l=$(id blog/work "Draft the launch post" --label feature=launch)
id blog/work "Pick a header image" --after "$l" --label feature=launch >/dev/null

work rust-1 0 rust sonnet 0.42 "$a"
work docs-1 0 docs haiku 0.08 "$c"
work rust-2 1 rust sonnet 0.31 "$d"   # fails once, back to ready
work docs-2 0 docs haiku 0.05 "$j"
"$CORK" task cancel "$k" >/dev/null

# Held right now: a long lease, so the cards sit in "In progress".
"$CORK" --as rust-2 task claim "$b" --lease 30m >/dev/null
"$CORK" --as rust-3 task claim "$e" --lease 10m >/dev/null
"$CORK" --as lead-1 task claim "$i" >/dev/null
"$CORK" --as lead-1 task block "$i" "Should the default lease be 10 or 15 minutes?" >/dev/null
"$CORK" --as docs-1 task claim "$f" --lease 20m >/dev/null
"$CORK" --as haiku-1 task claim "$l" --lease 20m >/dev/null
echo "demo board ready: $CORK board open"
