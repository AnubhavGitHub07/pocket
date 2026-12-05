#!/bin/sh
# Builds the oba-pocket-ffi crate for the Android app: shared libraries for
# phones (arm64-v8a) and the emulator on Apple silicon and Intel
# (arm64-v8a, x86_64), one for this computer (so the app's JVM unit tests can
# call the real core), and the Kotlin bindings, from UniFFI.
#
# Run it with `mise run android-core`. Needs the Android NDK (Android
# Studio's SDK Manager, or `sdkmanager "ndk;28.2.13676358"`) and cargo-ndk
# (`cargo install cargo-ndk`). Everything it writes is gitignored; see
# android/README.md.
set -eu

cd "$(dirname "$0")/.."
root=$(pwd)
app="$root/android/app"
lib=liboba_pocket_ffi.so

export ANDROID_HOME="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
if [ -z "${ANDROID_NDK_HOME:-}" ]; then
    # The newest NDK installed.
    ANDROID_NDK_HOME=$(ls -d "$ANDROID_HOME"/ndk/* 2>/dev/null | sort -V | tail -1)
    export ANDROID_NDK_HOME
fi
[ -d "$ANDROID_NDK_HOME" ] || { echo "No Android NDK found; install one with the SDK Manager." >&2; exit 1; }

rustup target add aarch64-linux-android x86_64-linux-android

# The app's minSdk.
api=26

echo "Building for Android …"
# Line tables, as for iOS, so crash reports can name the Rust code; the
# Android Gradle plugin strips the libraries it packages.
export CARGO_PROFILE_RELEASE_DEBUG=line-tables-only
rm -rf "$app/src/main/jniLibs"
cargo ndk -t arm64-v8a -t x86_64 -P "$api" -o "$app/src/main/jniLibs" \
    build --release --locked -p oba-pocket-ffi --lib

echo "Building for this computer (unit tests) …"
cargo build --release --locked -p oba-pocket-ffi --lib
case "$(uname)" in
    Darwin) host_lib="$root/target/release/liboba_pocket_ffi.dylib" ;;
    *) host_lib="$root/target/release/$lib" ;;
esac
host_dir="$app/build/rust-host"
rm -rf "$host_dir"
mkdir -p "$host_dir"
cp "$host_lib" "$host_dir/"

echo "Generating Kotlin bindings …"
generated="$app/src/main/java/org/onebusaway/pocket/core"
rm -rf "$generated"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cargo run --locked -p oba-pocket-ffi --features bindgen --bin uniffi-bindgen -- \
    generate --library "$host_lib" --language kotlin --out-dir "$work" --no-format \
    --config "$root/android/uniffi-android.toml"
mkdir -p "$generated"
cp "$work"/org/onebusaway/pocket/core/*.kt "$generated/"

echo "Built $app"
