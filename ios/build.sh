#!/usr/bin/env bash
# XYCL iOS launcher build (from scratch, no third-party launcher sources).
# Requires: macOS + Xcode command line tools, Rust with the aarch64-apple-ios target.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

TARGET="${TARGET:-aarch64-apple-ios}"
DEPLOY="${IPHONEOS_DEPLOYMENT_TARGET:-15.0}"
BUILD_DIR="${BUILD_DIR:-$ROOT/build-ios}"
DIST_DIR="${DIST_DIR:-$ROOT/dist-ios}"
APP="$BUILD_DIR/XYCL.app"
IPA_NAME="${IPA_NAME:-XYCL-iOS-unsigned.ipa}"

export IPHONEOS_DEPLOYMENT_TARGET="$DEPLOY"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"

command -v cargo >/dev/null || { echo "cargo not found" >&2; exit 1; }
command -v xcrun >/dev/null || { echo "xcrun not found (macOS + Xcode required)" >&2; exit 1; }

echo "[1/5] Building xycl-core static library for $TARGET"
rustup target add "$TARGET" >/dev/null 2>&1 || true
cargo build --release --target "$TARGET" -p xycl-core --features tls
LIB="$CARGO_TARGET_DIR/$TARGET/release/libxycl_core.a"
[ -f "$LIB" ] || { echo "missing $LIB" >&2; exit 1; }

echo "[2/5] Compiling Objective-C host"
rm -rf "$BUILD_DIR"
mkdir -p "$APP"
SDK="$(xcrun --sdk iphoneos --show-sdk-path)"
xcrun --sdk iphoneos clang \
  -arch arm64 -miphoneos-version-min="$DEPLOY" -isysroot "$SDK" \
  -fobjc-arc -O2 -DNDEBUG \
  "$ROOT/ios/main.m" \
  "$ROOT/ios/XYCLAppDelegate.m" \
  "$ROOT/ios/XYCLHostViewController.m" \
  "$ROOT/ios/XYCLGameView.m" \
  "$LIB" \
  -framework Foundation -framework UIKit -framework WebKit \
  -framework UniformTypeIdentifiers -framework Security \
  -framework CoreFoundation -framework SystemConfiguration -framework Network \
  -framework QuartzCore \
  -framework AVFoundation \
  -framework CoreGraphics \
  -framework Metal \
  -o "$APP/XYCL"

echo "[3/5] Packaging resources"
cp "$ROOT/ios/Info.plist" "$APP/Info.plist"
printf 'APPL????' > "$APP/PkgInfo"
rm -rf "$APP/xyweb"
cp -R "$ROOT/ui/xyweb" "$APP/xyweb"
cp "$ROOT/ios/xycl_shim.js" "$APP/xycl_shim.js"

if [ -d "$ROOT/ios/Assets.xcassets" ]; then
  echo "[4/5] Compiling assets"
  xcrun actool "$ROOT/ios/Assets.xcassets" \
    --compile "$APP" \
    --platform iphoneos \
    --minimum-deployment-target "$DEPLOY" \
    --app-icon AppIcon \
    --output-partial-info-plist "$BUILD_DIR/partial.plist" >/dev/null
  /usr/libexec/PlistBuddy -c "Merge $BUILD_DIR/partial.plist" "$APP/Info.plist" >/dev/null
else
  echo "[4/5] No asset catalog; using default icon"
  /usr/libexec/PlistBuddy -c "Delete CFBundleIconName" "$APP/Info.plist" >/dev/null 2>&1 || true
fi

if [ "${SIGN:-0}" = "1" ]; then
  codesign --force --sign - --timestamp=none "$APP"
fi

echo "[5/5] Creating unsigned IPA"
rm -rf "$BUILD_DIR/Payload"
mkdir -p "$BUILD_DIR/Payload"
cp -R "$APP" "$BUILD_DIR/Payload/XYCL.app"
mkdir -p "$DIST_DIR"
rm -f "$DIST_DIR/$IPA_NAME"
( cd "$BUILD_DIR" && zip -qry "$DIST_DIR/$IPA_NAME" Payload )
VERSION="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$APP/Info.plist")"
{
  echo "{"
  echo "  \"name\": \"XYCL-iOS\","
  echo "  \"version\": \"$VERSION\","
  echo "  \"bundle_id\": \"com.xycl.launcher\","
  echo "  \"file\": \"$IPA_NAME\","
  echo "  \"bytes\": $(stat -f%z "$DIST_DIR/$IPA_NAME"),"
  echo "  \"sha256\": \"$(shasum -a 256 "$DIST_DIR/$IPA_NAME" | awk '{print $1}')\""
  echo "}"
} > "$DIST_DIR/manifest.json"
echo "Built $DIST_DIR/$IPA_NAME"
