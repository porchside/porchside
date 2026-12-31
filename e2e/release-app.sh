#!/usr/bin/env bash
# Signs in with the small version of the Android app that people get, and plays
# a film. Needs a device from start-emulator.sh and the server from
# phone-server.sh.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$ANDROID_HOME/platform-tools:$PATH"
mkdir -p pictures

tools=$(printf '%s\n' "$ANDROID_HOME"/build-tools/* | sort -V | tail -1)
"$tools/apksigner" sign --ks "$HOME/.android/debug.keystore" --ks-pass pass:android \
  --out release.apk apps/android/app/build/outputs/apk/release/app-release-unsigned.apk
ls -lh release.apk apps/android/app/build/outputs/apk/debug/app-debug.apk | awk '{print $5, $9}'
adb uninstall io.github.porchside > /dev/null
adb install release.apk
adb logcat -c

see() { # see <words>   Waits for them, and sets where to tap.
  for _ in $(seq 40); do
    adb shell uiautomator dump /sdcard/now.xml > /dev/null 2>&1 || true
    place=$(adb shell cat /sdcard/now.xml 2> /dev/null | tr '>' '\n' | grep -E "(text|content-desc)=\"$1\"" | head -1 |
      sed -E 's/.*bounds="\[([0-9]+),([0-9]+)\]\[([0-9]+),([0-9]+)\]".*/\1 \2 \3 \4/' | awk '{print int(($1+$3)/2), int(($2+$4)/2)}')
    [ -z "$place" ] || { echo "There is: $1"; return; }
    sleep 1
  done
  echo "There isn't: $1"
  adb exec-out screencap -p > "pictures/problem in the release.png"
  adb logcat -d -b crash | head -60
  exit 1
}
tap() {
  see "$1"
  # shellcheck disable=SC2086
  adb shell input tap $place
}

secret=$(curl -fsS -b cookies -H 'Content-Type: application/json' -d "{\"address\": \"$PORCHSIDE_ADDRESS\"}" "$PORCHSIDE_ADDRESS/api/pair/offer" | jq -r .secret)
echo "::add-mask::$secret"
adb shell am start -W -a android.intent.action.VIEW -d "'porchside://pair?server=$(jq -rn '$ENV.PORCHSIDE_ADDRESS | @uri')&secret=$secret'" | grep Status
tap "Sign in"
see "Attic"
adb exec-out screencap -p > "pictures/release devices.png"
tap "Movies"
tap "Paper Lanterns"
see "This is second .*"
adb exec-out screencap -p > "pictures/release film.png"
