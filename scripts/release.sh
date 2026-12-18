#!/usr/bin/env bash
# Publishes a version of AfterSight on GitHub, from this Mac.
#
#   scripts/release.sh 0.2.0             # asks before publishing
#   scripts/release.sh 0.2.0 --dry-run   # builds and signs, but sends nothing anywhere
#
# Checks and tests, then builds, signs and notarizes the app, and only then commits the
# version, tags it and publishes the release: if anything fails before that, the repository
# is left as it was. The notes are the "Unreleased" section of CHANGELOG.md.
#
# Two downloads: the app (AfterSight-<version>-macos-arm64.zip) and the binary by itself, for
# the terminal (aftersight-cli-<version>-macos-arm64.zip). Installed copies of each look for
# theirs by that name to update themselves: do not rename them.
#
# Needs: a Mac with Apple Silicon (the only one it builds for), a "Developer ID Application"
# certificate, `gh` logged in and, once, the credentials for notarizing (the password is an
# app-specific one, from account.apple.com):
#
#   xcrun notarytool store-credentials aftersight --apple-id YOU --team-id TEAM
set -euo pipefail

NOTARY_PROFILE="${NOTARY_PROFILE:-aftersight}"

die() { echo "release: $*" >&2; exit 1; }
step() { printf '\n==> %s\n' "$*"; }

version=""
dry_run=false
for arg in "$@"; do
    case "$arg" in
        --dry-run) dry_run=true ;;
        -h | --help) sed -n '2,20p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        -*) die "unknown option: $arg (see --help)" ;;
        *) [[ -z "$version" ]] || die "only one version, please"; version="$arg" ;;
    esac
done
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "give a version like 0.2.0 (see --help)"
tag="v$version"

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

# The text under "## Unreleased" (or another heading), without blank lines around it.
section() {
    awk -v heading="## $1" '$0 == heading { on = 1; next } /^## / { on = 0 } on' CHANGELOG.md |
        awk 'NF { for (; blank > 0; blank--) if (seen) print ""; blank = 0; seen = 1; print; next } { blank++ }'
}

step "Checks"
[[ "$(uname -sm)" == "Darwin arm64" ]] || die "releases are built on a Mac with Apple Silicon"
current="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
newest="$(printf '%s\n%s\n' "$current" "$version" | sort -t. -k1,1n -k2,2n -k3,3n | tail -1)"
[[ "$version" != "$current" && "$newest" == "$version" ]] || die "$version is not newer than $current"
[[ -n "$(section Unreleased)" ]] || die "CHANGELOG.md has nothing under \"## Unreleased\""
[[ -z "$(git status --porcelain)" ]] || die "there are uncommitted changes"
[[ "$(git branch --show-current)" == main ]] || die "not on main"
git fetch --quiet --tags origin main
[[ "$(git rev-parse HEAD)" == "$(git rev-parse origin/main)" ]] || die "main and origin/main differ: push or pull first"
git rev-parse -q --verify "refs/tags/$tag" >/dev/null && die "$tag already exists"
if ! $dry_run; then
    gh auth status >/dev/null 2>&1 || die "gh is not logged in (gh auth login)"
    xcrun notarytool history --keychain-profile "$NOTARY_PROFILE" >/dev/null 2>&1 ||
        die "no credentials for notarizing called \"$NOTARY_PROFILE\", or they do not work (see --help)"
fi
echo "$current -> $version"

# From here on, put the version files back if we do not get to commit them.
committed=false
restore() { $committed || git checkout --quiet -- Cargo.toml Cargo.lock CHANGELOG.md; }
trap restore EXIT

step "Version $version"
sed -i '' "1,/^version = /s/^version = .*/version = \"$version\"/" Cargo.toml
today="$(date +%Y-%m-%d)"
sed -i '' "s/^## Unreleased\$/## Unreleased\\
\\
## $version - $today/" CHANGELOG.md
out="target/bundle"
mkdir -p "$out"
notes="$out/notes-$version.md"
section "$version - $today" >"$notes"

step "Tests"
cargo test --quiet

step "Build and sign"
scripts/bundle-macos.sh --sign
app="$out/AfterSight.app"
[[ "$("$app/Contents/MacOS/aftersight" --version)" == "aftersight $version" ]] || die "the app built is not $version"
zip="$out/AfterSight-$version-macos-arm64.zip"
rm -f "$zip"
ditto -c -k --keepParent "$app" "$zip"

# The same binary by itself, signed as the app is (its identifier included: updates check it).
identity="$(security find-identity -v -p codesigning | awk '/"Developer ID Application/ { print $2; exit }')"
cli="$out/cli/aftersight"
rm -rf "$out/cli"
mkdir -p "$out/cli"
cp target/release/aftersight "$cli"
codesign --force --options runtime --timestamp --identifier dev.aftersight.app --sign "$identity" "$cli"
codesign --verify --strict "$cli"
[[ "$("$cli" --version)" == "aftersight $version" ]] || die "the binary built is not $version"
cli_zip="$out/aftersight-cli-$version-macos-arm64.zip"
rm -f "$cli_zip"
ditto -c -k "$cli" "$cli_zip"

if $dry_run; then
    step "Dry run: nothing was sent or committed"
    echo "App: $zip ($(du -h "$zip" | cut -f1 | tr -d ' '))"
    echo "Binary: $cli_zip ($(du -h "$cli_zip" | cut -f1 | tr -d ' '))"
    echo "Notes:"
    cat "$notes"
    exit 0
fi

step "Notarize (Apple takes a few minutes)"
xcrun notarytool submit "$zip" --keychain-profile "$NOTARY_PROFILE" --wait | tee "$out/notary.log"
grep -q "status: Accepted" "$out/notary.log" ||
    die "Apple did not accept it: xcrun notarytool log <id above> --keychain-profile $NOTARY_PROFILE"
# The ticket goes inside the app, so it also opens without a connection.
xcrun stapler staple "$app"
spctl --assess --type execute "$app" || die "macOS would not open the app"
rm -f "$zip"
ditto -c -k --keepParent "$app" "$zip"
# A binary by itself cannot hold its ticket: macOS asks Apple for it when needed.
xcrun notarytool submit "$cli_zip" --keychain-profile "$NOTARY_PROFILE" --wait | tee "$out/notary-cli.log"
grep -q "status: Accepted" "$out/notary-cli.log" ||
    die "Apple did not accept the binary: xcrun notarytool log <id above> --keychain-profile $NOTARY_PROFILE"

step "Publish"
echo "Version $version: commit, tag $tag, push to main, and a public release with these notes:"
echo
cat "$notes"
echo
read -r -p "Publish? [y/N] " answer
[[ "$answer" == y || "$answer" == Y ]] || die "not published"

git add Cargo.toml Cargo.lock CHANGELOG.md
git commit --quiet -m "Release $version"
committed=true
git tag -a "$tag" -m "AfterSight $version"
git push --quiet --atomic origin main "$tag" ||
    die "the push failed. Nothing is public; to start again: git tag -d $tag && git reset --hard HEAD~1"
gh release create "$tag" "$zip" "$cli_zip" --verify-tag --title "AfterSight $version" --notes-file "$notes" ||
    die "$tag is pushed but the release is not. Run again: gh release create $tag $zip $cli_zip --verify-tag --title 'AfterSight $version' --notes-file $notes"
