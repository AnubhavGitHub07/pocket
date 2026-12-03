#!/bin/sh
# Builds ios/OBAPocketCore: the oba-pocket-ffi crate as an XCFramework of
# static libraries (iPhone, the iOS simulator on Apple silicon, and macOS so
# `swift test` runs on the Mac), plus its generated Swift bindings.
#
# Run it with `mise run ios-xcframework`. macOS with Xcode only. Everything
# it writes is gitignored; see ios/README.md.
set -eu

cd "$(dirname "$0")/.."
root=$(pwd)
package="$root/ios/OBAPocketCore"
ffi_name=OBAPocketCoreFFI
lib=liboba_pocket_ffi.a
targets="aarch64-apple-ios aarch64-apple-ios-sim aarch64-apple-darwin"

# Installed here, not in mise.toml's toolchain, so Linux CI never needs them.
# shellcheck disable=SC2086
rustup target add $targets

# The deployment targets the app supports; the Rust code is built for them too.
export IPHONEOS_DEPLOYMENT_TARGET=17.0
export MACOSX_DEPLOYMENT_TARGET=14.0

# Line tables, kept in the static libraries' objects (not split out beside
# them), so the app's dSYM covers the Rust code and TestFlight crash reports
# name its functions and lines. The app's binary is stripped as usual.
export CARGO_PROFILE_RELEASE_DEBUG=line-tables-only
export CARGO_PROFILE_RELEASE_SPLIT_DEBUGINFO=off

echo "Building $targets …"
target_args=""
for target in $targets; do
    target_args="$target_args --target $target"
done
# One build for every target, so Cargo overlaps them.
# shellcheck disable=SC2086
cargo build --release --locked -p oba-pocket-ffi --lib $target_args

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

echo "Generating Swift bindings …"
# Any slice carries the interface; use the Mac's. The generator itself is a
# debug build: it runs once, so compiling it fast matters more.
host_lib="$root/target/aarch64-apple-darwin/release/$lib"
cargo run --locked -p oba-pocket-ffi --features bindgen --bin uniffi-bindgen-swift -- \
    "$host_lib" "$work/swift" --swift-sources
cargo run --locked -p oba-pocket-ffi --features bindgen --bin uniffi-bindgen-swift -- \
    "$host_lib" "$work/headers" --headers --modulemap \
    --module-name "$ffi_name" --modulemap-filename module.modulemap

echo "Assembling $ffi_name.xcframework …"
rm -rf "$package/$ffi_name.xcframework"
# Built up in "$@" so paths with spaces stay whole.
set --
for target in $targets; do
    set -- "$@" -library "$root/target/$target/release/$lib" -headers "$work/headers"
done
xcodebuild -create-xcframework "$@" -output "$package/$ffi_name.xcframework" >/dev/null

generated="$package/Sources/OBAPocketCore/Generated"
rm -rf "$generated"
mkdir -p "$generated"
cp "$work/swift/OBAPocketCore.swift" "$generated/"

echo "Built $package"
