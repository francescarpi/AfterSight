#!/usr/bin/env bash
# Builds AfterSight.app (macOS) in target/bundle/.
#
#   scripts/bundle-macos.sh               # release build for this Mac's architecture
#   scripts/bundle-macos.sh --universal   # Apple Silicon + Intel in one binary
#   scripts/bundle-macos.sh --install     # also copy it to /Applications
#   scripts/bundle-macos.sh --sign        # sign with the Developer ID certificate
#
# Only uses tools that ship with macOS (sips, iconutil, lipo, codesign) plus cargo.
# Without --sign the app is signed ad hoc ("-"): fine on this Mac, but not to share.
# scripts/release.sh makes the one for everybody: signed and notarized.
set -euo pipefail

APP_NAME="AfterSight"
BIN_NAME="aftersight"
BUNDLE_ID="dev.aftersight.app"

universal=false
install=false
sign=false
for arg in "$@"; do
    case "$arg" in
        --universal) universal=true ;;
        --install) install=true ;;
        --sign) sign=true ;;
        -h | --help) sed -n '2,11p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) echo "Unknown option: $arg (see --help)" >&2; exit 1 ;;
    esac
done

[[ "$(uname)" == "Darwin" ]] || { echo "This script only runs on macOS." >&2; exit 1; }

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
out="target/bundle"
app="$out/$APP_NAME.app"

# 1. Binary.
if $universal; then
    targets=(aarch64-apple-darwin x86_64-apple-darwin)
    installed="$(rustup target list --installed)"
    for t in "${targets[@]}"; do
        grep -qx "$t" <<<"$installed" || { echo "Missing Rust target $t: run 'rustup target add $t'." >&2; exit 1; }
    done
    # rustup's cargo: another one first in the PATH (Homebrew's) only builds for this Mac.
    # Its strip tool does not always work, so macOS's does that below.
    PATH="$(dirname "$(rustup which cargo)"):$PATH" CARGO_PROFILE_RELEASE_STRIP=none \
        cargo build --release --target "${targets[0]}" --target "${targets[1]}"
    bin="$out/$BIN_NAME-universal"
    mkdir -p "$out"
    lipo -create -output "$bin" \
        "target/aarch64-apple-darwin/release/$BIN_NAME" \
        "target/x86_64-apple-darwin/release/$BIN_NAME"
    strip -S "$bin"
else
    cargo build --release
    bin="target/release/$BIN_NAME"
fi

# 2. Bundle layout.
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$bin" "$app/Contents/MacOS/$BIN_NAME"

# 3. Icon: every size macOS asks for, from the 1024 px PNG (rendered from design/icon.svg).
iconset="$out/AppIcon.iconset"
rm -rf "$iconset"
mkdir -p "$iconset"
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" assets/icon.png --out "$iconset/icon_${size}x${size}.png" >/dev/null
    double=$((size * 2))
    sips -z "$double" "$double" assets/icon.png --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/AppIcon.icns"
rm -rf "$iconset"

# 4. Info.plist.
cat >"$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>                 <string>$APP_NAME</string>
    <key>CFBundleDisplayName</key>          <string>$APP_NAME</string>
    <key>CFBundleIdentifier</key>           <string>$BUNDLE_ID</string>
    <key>CFBundleExecutable</key>           <string>$BIN_NAME</string>
    <key>CFBundleIconFile</key>             <string>AppIcon</string>
    <key>CFBundlePackageType</key>          <string>APPL</string>
    <key>CFBundleVersion</key>              <string>$version</string>
    <key>CFBundleShortVersionString</key>   <string>$version</string>
    <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
    <key>LSMinimumSystemVersion</key>       <string>11.0</string>
    <key>LSApplicationCategoryType</key>    <string>public.app-category.developer-tools</string>
    <key>NSHighResolutionCapable</key>      <true/>
</dict>
</plist>
EOF

# 5. Signature. Ad hoc, so macOS treats the bundle as one consistent app; or with the
# certificate, plus what notarizing asks for: the hardened runtime and a timestamp.
if $sign; then
    # By its fingerprint: the name may be in the keychain more than once.
    identity="$(security find-identity -v -p codesigning | awk '/"Developer ID Application/ { print $2; exit }')"
    [[ -n "$identity" ]] || { echo "No \"Developer ID Application\" certificate in the keychain." >&2; exit 1; }
    codesign --force --options runtime --timestamp --sign "$identity" "$app"
    codesign --verify --strict "$app"
else
    codesign --force --sign - "$app"
fi

echo "Built $app ($(lipo -archs "$app/Contents/MacOS/$BIN_NAME"), v$version)"

if $install; then
    rm -rf "/Applications/$APP_NAME.app"
    cp -R "$app" /Applications/
    echo "Installed /Applications/$APP_NAME.app"
fi
