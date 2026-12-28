#!/usr/bin/env bash
# Builds the Rust mail engine for Android into core/engine/build-native/: the libraries, their Kotlin bindings and the
# licence notices. Needs the Rust Android targets, cargo-ndk and ANDROID_NDK_HOME.
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
out="$root/android/core/engine/build-native"
cd "$root"
rm -rf "$out"
mkdir -p "$out/jniLibs" "$out/kotlin" "$out/assets/licenses"

# 16 KB pages: required by Android 15 and later.
export RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=-Wl,-z,max-page-size=16384"
cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 --platform 26 -o "$out/jniLibs" \
  build --locked --release -p bemail-mobile

# The bindings are read out of a library built for this computer.
RUSTFLAGS="" cargo build --locked -p bemail-mobile --features bindgen
target="${CARGO_TARGET_DIR:-$root/target}"
"$target/debug/uniffi-bindgen" generate --library "$target/debug/libbemail_mobile.so" \
  --language kotlin --no-format --out-dir "$out/kotlin"

python3 -I android/tools/gen_licences.py "$out/assets/licenses/rust.txt"
