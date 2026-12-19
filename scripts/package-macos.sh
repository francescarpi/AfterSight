#!/usr/bin/env bash
# Builds the two downloads of a release, signed with the Developer ID certificate:
#
#   target/bundle/AfterSight-<version>-macos-arm64.zip       the app
#   target/bundle/aftersight-cli-<version>-macos-arm64.zip   the same binary by itself
#
#   scripts/package-macos.sh 0.8.0               # build and sign
#   scripts/package-macos.sh 0.8.0 --notarize    # also notarize (the app gets its ticket)
#
# The release workflow (.github/workflows/release.yml) runs it; it also works on a Mac with
# the certificate in its keychain. Installed copies look for these names to update
# themselves: do not rename them.
#
# Notarizing uses an App Store Connect API key when NOTARY_KEY_FILE, NOTARY_KEY_ID and
# NOTARY_ISSUER_ID are set (as in GitHub Actions), or else the keychain profile
# NOTARY_PROFILE (default "aftersight"), made once with:
#
#   xcrun notarytool store-credentials aftersight --apple-id YOU --team-id TEAM
set -euo pipefail

die() { echo "package: $*" >&2; exit 1; }
step() { printf '\n==> %s\n' "$*"; }

version=""
notarize=false
for arg in "$@"; do
    case "$arg" in
        --notarize) notarize=true ;;
        -h | --help) sed -n '2,18p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        -*) die "unknown option: $arg (see --help)" ;;
        *) [[ -z "$version" ]] || die "only one version, please"; version="$arg" ;;
    esac
done
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "give a version like 0.8.0 (see --help)"
[[ "$(uname -sm)" == "Darwin arm64" ]] || die "it builds on a Mac with Apple Silicon"

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
current="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
[[ "$current" == "$version" ]] || die "Cargo.toml says $current, not $version"

notary() {
    if [[ -n "${NOTARY_KEY_ID:-}" ]]; then
        xcrun notarytool submit "$1" --key "$NOTARY_KEY_FILE" --key-id "$NOTARY_KEY_ID" \
            --issuer "$NOTARY_ISSUER_ID" --wait --timeout 30m
    else
        xcrun notarytool submit "$1" --keychain-profile "${NOTARY_PROFILE:-aftersight}" --wait --timeout 30m
    fi
}

step "Build and sign the app"
scripts/bundle-macos.sh --sign
out="target/bundle"
app="$out/AfterSight.app"
[[ "$("$app/Contents/MacOS/aftersight" --version)" == "aftersight $version" ]] || die "the app built is not $version"

step "Sign the binary by itself"
# Signed as the app is, its identifier included: updates check it.
identity="$(security find-identity -v -p codesigning | awk '/"Developer ID Application/ { print $2; exit }')"
[[ -n "$identity" ]] || die "no \"Developer ID Application\" certificate in the keychain"
cli="$out/cli/aftersight"
rm -rf "$out/cli"
mkdir -p "$out/cli"
cp target/release/aftersight "$cli"
codesign --force --options runtime --timestamp --identifier dev.aftersight.app --sign "$identity" "$cli"
codesign --verify --strict "$cli"
[[ "$("$cli" --version)" == "aftersight $version" ]] || die "the binary built is not $version"

zip="$out/AfterSight-$version-macos-arm64.zip"
cli_zip="$out/aftersight-cli-$version-macos-arm64.zip"
rm -f "$zip" "$cli_zip"
ditto -c -k --keepParent "$app" "$zip"
ditto -c -k "$cli" "$cli_zip"

if $notarize; then
    step "Notarize the app (Apple takes a few minutes)"
    notary "$zip" | tee "$out/notary.log"
    grep -q "status: Accepted" "$out/notary.log" || die "Apple did not accept the app (see the log above)"
    # The ticket goes inside the app, so it also opens without a connection.
    xcrun stapler staple "$app"
    spctl --assess --type execute "$app" || die "macOS would not open the app"
    rm -f "$zip"
    ditto -c -k --keepParent "$app" "$zip"

    step "Notarize the binary"
    # A binary by itself cannot hold its ticket: macOS asks Apple for it when needed.
    notary "$cli_zip" | tee "$out/notary-cli.log"
    grep -q "status: Accepted" "$out/notary-cli.log" || die "Apple did not accept the binary (see the log above)"
fi

echo
echo "App:    $zip ($(du -h "$zip" | cut -f1 | tr -d ' '))"
echo "Binary: $cli_zip ($(du -h "$cli_zip" | cut -f1 | tr -d ' '))"
