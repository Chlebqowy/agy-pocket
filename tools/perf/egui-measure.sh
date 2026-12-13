#!/usr/bin/env bash
# Measures the egui spike (EguiActivity) on a phone: Full idle / scroll / rapid agent switches,
# then the same in Fast mode. Reads the app's own fps log lines (`naron-egui: fps ...`).
# Usage: bash tools/perf/egui-measure.sh [serial]   (screen must be unlocked)
# Tap coordinates are for a 1084x2412 screen (Nothing A142); adjust for other phones.
set -u
S=${1:-0004614AK001900}
a() { adb -s "$S" "$@"; }
phase() { echo "== $1"; a logcat -c; }
dump() { a logcat -d -s naron-egui:I | grep -E "fps " | sed 's/.*naron-egui: //'; }
scroll() { for _ in 1 2 3 4 5; do a shell input swipe 540 2100 540 900 120; a shell input swipe 540 900 540 2100 120; done; }
switch() { for _ in 1 2 3 4 5 6; do a shell input tap 80 246; a shell input tap 221 246; a shell input tap 385 246; done; }

a shell svc power stayon usb
a shell am force-stop io.github.chlebqowy.naron.web
a shell am start -W -n io.github.chlebqowy.naron.web/.EguiActivity >/dev/null
sleep 3
phase "Full idle (6 s)"; sleep 6; dump
phase "Full scroll"; scroll; dump
phase "Full agent switching"; switch; sleep 1; dump
a shell input tap 575 185   # Effects: Full -> Fast
sleep 1
phase "Fast idle (6 s, expect no frames)"; sleep 6; dump
phase "Fast scroll"; scroll; dump
phase "Fast agent switching"; switch; sleep 1; dump
