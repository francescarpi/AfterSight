#!/usr/bin/env bash
# Builds the Windows download of a release for the machine it runs on (Git Bash):
#
#   target/bundle/aftersight-<version>-windows-x86_64.zip   on x64
#   target/bundle/aftersight-<version>-windows-arm64.zip    on ARM64
#
#   scripts/package-windows.sh 0.8.0
#
# The binary (window and terminal versions, commands for agents) with its license. Not
# signed, and it does not update itself. The release workflow (.github/workflows/release.yml)
# runs it on one runner per architecture.
set -euo pipefail

die() { echo "package: $*" >&2; exit 1; }

version="${1:-}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "give a version like 0.8.0"
# The toolchain's, not the shell's: Git Bash may run emulated on ARM.
host="$(rustc -vV | sed -n 's/^host: //p')"
case "$host" in
    x86_64-pc-windows-msvc) arch=x86_64 ;;
    aarch64-pc-windows-msvc) arch=arm64 ;;
    *) die "it builds on Windows (MSVC), not $host" ;;
esac

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
current="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
[[ "$current" == "$version" ]] || die "Cargo.toml says $current, not $version"

cargo build --release --locked
bin="target/release/aftersight.exe"
[[ "$("$bin" --version | tr -d '\r')" == "aftersight $version" ]] || die "the binary built is not $version"

out="target/bundle"
dir="$out/windows"
rm -rf "$dir"
mkdir -p "$dir"
cp "$bin" LICENSE "$dir/"
zip="$out/aftersight-$version-windows-$arch.zip"
rm -f "$zip"
powershell -NoProfile -Command "Compress-Archive -Path '$dir/aftersight.exe', '$dir/LICENSE' -DestinationPath '$zip'"
[[ -s "$zip" ]] || die "no zip made"

echo "Binary: $zip ($(du -h "$zip" | cut -f1))"
