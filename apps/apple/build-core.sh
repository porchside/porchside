#!/bin/bash
# Builds what the apps share, for Xcode. Run it once, and again after changing
# anything in apps/core. It needs Rust: https://rustup.rs
#
#     build-core.sh                   for everything
#     build-core.sh ios-sim tvos-sim  only for these: ios, ios-sim, tvos, tvos-sim
set -euo pipefail
cd "$(dirname "$0")/../core"
out=../apple/Core
# The oldest systems that the app runs on, as in the Xcode project.
export IPHONEOS_DEPLOYMENT_TARGET=18.0 TVOS_DEPLOYMENT_TARGET=18.0

kinds=("$@")
[ $# -gt 0 ] || kinds=(ios ios-sim tvos tvos-sim)
targets=("${kinds[@]/#/aarch64-apple-}")
rustup target add "${targets[@]}"
cargo build --release --lib "${targets[@]/#/--target=}"

../licences.py apple ../apple/Porchside/licences.txt
mkdir -p "$out/Sources"
headers=$(mktemp -d)
trap 'rm -rf "$headers"' EXIT
swift() { cargo run --quiet --features bindgen --bin uniffi-bindgen-swift -- "target/${targets[0]}/release/libporchside_core.a" "$@"; }
swift "$out/Sources" --swift-sources
swift "$headers" --headers
cat > "$headers/module.modulemap" <<'MAP'
module PorchsideCoreFFI {
    header "PorchsideCoreFFI.h"
    export *
}
MAP

rm -rf "$out/PorchsideCoreFFI.xcframework"
parts=()
for target in "${targets[@]}"; do
  parts+=(-library "target/$target/release/libporchside_core.a" -headers "$headers")
done
xcodebuild -create-xcframework "${parts[@]}" -output "$out/PorchsideCoreFFI.xcframework"
