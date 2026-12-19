#!/usr/bin/env bash
# Builds the Linux download of a release for the machine it runs on:
#
#   target/bundle/aftersight-<version>-linux-x86_64.tar.gz   on x86_64
#   target/bundle/aftersight-<version>-linux-arm64.tar.gz    on ARM (aarch64)
#
#   scripts/package-linux.sh 0.8.0
#
# The binary (window and terminal versions, commands for agents) with its license. Not
# signed, and it does not update itself. The release workflow (.github/workflows/release.yml)
# runs it on one runner per architecture.
set -euo pipefail

die() { echo "package: $*" >&2; exit 1; }

version="${1:-}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "give a version like 0.8.0"
[[ "$(uname -s)" == "Linux" ]] || die "it builds on Linux"
case "$(uname -m)" in
    x86_64) arch=x86_64 ;;
    aarch64 | arm64) arch=arm64 ;;
    *) die "no download for $(uname -m)" ;;
esac

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
current="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
[[ "$current" == "$version" ]] || die "Cargo.toml says $current, not $version"

cargo build --release --locked
bin="target/release/aftersight"
[[ "$("$bin" --version)" == "aftersight $version" ]] || die "the binary built is not $version"

out="target/bundle"
dir="$out/linux"
rm -rf "$dir"
mkdir -p "$dir"
cp "$bin" LICENSE "$dir/"
strip "$dir/aftersight"
tarball="$out/aftersight-$version-linux-$arch.tar.gz"
rm -f "$tarball"
tar -czf "$tarball" -C "$dir" aftersight LICENSE

echo "Binary: $tarball ($(du -h "$tarball" | cut -f1))"
