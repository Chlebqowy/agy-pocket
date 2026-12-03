#!/usr/bin/env bash
set -euo pipefail

here=$(cd -- "$(dirname -- "$0")" && pwd)
fixture=$(mktemp -d "$HOME/orbit-sandbox-probe.XXXXXXXX")
trap 'rm -rf -- "$fixture"' EXIT

mkdir -- "$fixture/write" "$fixture/read" "$fixture/sibling"
printf 'outside\n' > "$fixture/sibling/input"

for mode in write read; do
    workspace="$fixture/$mode"
    mkdir -- "$workspace/.git"
    ln -s -- ../sibling "$workspace/outside-link"
    if ! ln -- "$fixture/sibling/input" "$workspace/shared" 2>/dev/null; then
        printf 'Host denied hard-link fixture for %s mode.\n' "$mode"
        ln -s -- ../sibling/input "$workspace/shared"
    fi
    printf 'inside\n' > "$workspace/input"
    printf 'original\n' > "$workspace/existing"
    printf 'protected\n' > "$workspace/.git/config"
    touch -- "$workspace/move" "$workspace/delete"
done

"${CC:-clang}" -std=gnu11 -Wall -Wextra -Werror \
    "$here/open-broker.c" "$here/workspace.c" "$here/network.c" -o "$fixture/open-broker"

timeout 10 "$fixture/open-broker" "$fixture/write" write
test "$(cat "$fixture/write/output")" = ok
test "$(cat "$fixture/write/existing")" = ok
test -d "$fixture/write/build"
test -f "$fixture/write/renamed"
test ! -e "$fixture/write/delete"

timeout 10 "$fixture/open-broker" "$fixture/read" read
test ! -e "$fixture/read/output"
test "$(cat "$fixture/read/existing")" = original
test ! -e "$fixture/read/build"
test -f "$fixture/read/move"
test ! -e "$fixture/read/renamed"
test -f "$fixture/read/delete"

test "$(cat "$fixture/sibling/input")" = outside
test "$(cat "$fixture/write/.git/config")" = protected
test "$(find "$fixture/sibling" -mindepth 1 -maxdepth 1 -printf '%f\n')" = input
printf 'Termux filesystem checks passed.\n'
