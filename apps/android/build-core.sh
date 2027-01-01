#!/bin/bash
# Builds what the apps share, for Android Studio. Run it once, and again after
# changing anything in apps/core. It needs Rust (https://rustup.rs), the NDK in
# ANDROID_NDK_HOME, and `cargo install cargo-ndk`.
#
#     build-core.sh          for all phones and TVs
#     build-core.sh x86_64   only for these: arm64-v8a, armeabi-v7a, x86_64
set -euo pipefail
cd "$(dirname "$0")/../core"
out=../android/app/src/core

kinds=("$@")
[ $# -gt 0 ] || kinds=(arm64-v8a armeabi-v7a x86_64)
names=()
for kind in "${kinds[@]}"; do
  case $kind in
    arm64-v8a) rustup target add aarch64-linux-android ;;
    armeabi-v7a) rustup target add armv7-linux-androideabi ;;
    x86_64) rustup target add x86_64-linux-android ;;
    *) echo "Unknown: $kind" >&2 && exit 1 ;;
  esac
  names+=(-t "$kind")
done

rm -rf "$out"
# Reads the names from a build for this computer, because the ones for phones
# don't keep them.
cargo build --lib
library=$(find target/debug -maxdepth 1 -name 'libporchside_core.so' -o -maxdepth 1 -name 'libporchside_core.dylib' | head -1)
cargo run --quiet --features bindgen --bin uniffi-bindgen -- generate "$library" --language kotlin --no-format --out-dir "$out/kotlin"
../licences.py android "$out/assets/licences.txt"
cargo ndk "${names[@]}" --platform 26 -o "$out/libraries" build --release --lib
