#!/usr/bin/env bash
# Starts an Android device on a Linux machine at GitHub, which reaches the
# server of this machine at its own port 8080.
#
#     start-emulator.sh <system image> <kind of device>
set -euo pipefail

echo 'KERNEL=="kvm", GROUP="kvm", MODE="0666", OPTIONS+="static_node=kvm"' | sudo tee /etc/udev/rules.d/99-kvm.rules
sudo udevadm control --reload-rules
sudo udevadm trigger --name-match=kvm
export PATH="$ANDROID_HOME/platform-tools:$PATH"
tools=$ANDROID_HOME/cmdline-tools/latest/bin
# Otherwise one tool puts the device where the other doesn't look.
export ANDROID_AVD_HOME="$HOME/.android/avd"
mkdir -p "$ANDROID_AVD_HOME"
{ yes || true; } | "$tools/sdkmanager" --install emulator platform-tools "$1" > sdk.log 2>&1 || { tail -c 2000 sdk.log; exit 1; }
echo no | "$tools/avdmanager" create avd --name test --package "$1" --device "$2"
# The device only trusts a key that is there before it starts.
[ -f "$HOME/.android/adbkey.pub" ] || adb keygen "$HOME/.android/adbkey"
adb start-server
nohup "$ANDROID_HOME/emulator/emulator" -avd test -no-window -no-audio -no-boot-anim -no-snapshot \
  -gpu swiftshader_indirect -memory 4096 -cores 4 > emulator.log 2>&1 &
for _ in $(seq 200); do
  [ "$(adb shell getprop sys.boot_completed 2> /dev/null | tr -d '\r')" = 1 ] && break
  sleep 2
done
adb shell getprop sys.boot_completed | grep 1
# Right after the start, the connection sometimes breaks once more.
keep_trying() {
  for _ in $(seq 20); do
    timeout 20 adb "$@" && return
    sleep 3
    timeout 10 adb reconnect offline || true
  done
  return 1
}
# So that Android doesn't put tips in front.
keep_trying shell settings put secure immersive_mode_confirmations confirmed
# Tests don't have to wait for things to move.
[ -z "${FOR_APPS:-}" ] || for speed in window_animation_scale transition_animation_scale animator_duration_scale; do keep_trying shell settings put global "$speed" 0; done
# When the connection breaks, the device forgets the port, so it has to last.
lasts=0
for _ in $(seq 30); do
  if timeout 10 adb reverse --list 2> /dev/null | grep -q 8080; then
    lasts=$((lasts + 1))
    [ $lasts -lt 5 ] || break
  else
    lasts=0
    keep_trying reverse tcp:8080 tcp:8080
  fi
  sleep 2
done
adb reverse --list | grep 8080
