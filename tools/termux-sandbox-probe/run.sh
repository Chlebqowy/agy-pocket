#!/usr/bin/env bash
set -euo pipefail

here=$(cd -- "$(dirname -- "$0")" && pwd)
fixture=$(mktemp -d "$HOME/orbit-sandbox-probe.XXXXXXXX")
trap 'rm -rf -- "$fixture"' EXIT

mkdir -- "$fixture/workspace" "$fixture/sibling"
ln -s -- ../sibling "$fixture/workspace/outside-link"
printf 'inside\n' > "$fixture/workspace/input"
printf 'outside\n' > "$fixture/sibling/input"

"${CC:-clang}" -std=gnu11 -Wall -Wextra -Werror "$here/open-broker.c" -o "$fixture/open-broker"

timeout 10 "$fixture/open-broker" "$fixture/workspace" write
test "$(cat "$fixture/workspace/output")" = ok
mv -- "$fixture/workspace/output" "$fixture/verified-write"

timeout 10 "$fixture/open-broker" "$fixture/workspace" read
test ! -e "$fixture/workspace/output"
test ! -e "$fixture/sibling/direct"
test ! -e "$fixture/sibling/indirect"
printf 'Termux filesystem checks passed.\n'
