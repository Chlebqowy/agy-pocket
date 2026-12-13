#!/bin/sh
# re-forward the phone's WebView devtools socket to tcp:9223, then run the given node script
D=${NARON_TEST_DEVICE:-${ORBIT_TEST_DEVICE:-0004614AK001900}}
export PATH="/c/Users/Chlebqowy/AppData/Roaming/fnm/aliases/default:$PATH"
S=$(adb -s $D shell cat /proc/net/unix | grep -o 'webview_devtools_remote_[0-9]*' | sort -u | head -1)
if [ -z "$S" ]; then adb -s $D shell am start -n io.github.chlebqowy.naron.web/.MainActivity >/dev/null; sleep 4; S=$(adb -s $D shell cat /proc/net/unix | grep -o 'webview_devtools_remote_[0-9]*' | sort -u | head -1); fi
adb -s $D forward tcp:9223 localabstract:$S >/dev/null
timeout 150 node "$@"
