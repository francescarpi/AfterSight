#!/usr/bin/env bash
# Starts a release of AfterSight: the version, its commit and its tag. GitHub Actions does the
# rest (.github/workflows/release.yml): tests, the signed and notarized app, and a draft
# release with the notes, to be published by hand.
#
#   scripts/release.sh 0.8.0             # asks before pushing
#   scripts/release.sh 0.8.0 --dry-run   # shows the notes, changes nothing
#
# The notes are the "Unreleased" section of CHANGELOG.md. If anything fails before the push,
# the repository is left as it was.
set -euo pipefail

die() { echo "release: $*" >&2; exit 1; }
step() { printf '\n==> %s\n' "$*"; }

version=""
dry_run=false
for arg in "$@"; do
    case "$arg" in
        --dry-run) dry_run=true ;;
        -h | --help) sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
        -*) die "unknown option: $arg (see --help)" ;;
        *) [[ -z "$version" ]] || die "only one version, please"; version="$arg" ;;
    esac
done
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "give a version like 0.8.0 (see --help)"
tag="v$version"

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

step "Checks"
current="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
newest="$(printf '%s\n%s\n' "$current" "$version" | sort -t. -k1,1n -k2,2n -k3,3n | tail -1)"
[[ "$version" != "$current" && "$newest" == "$version" ]] || die "$version is not newer than $current"
[[ -n "$(scripts/release-notes.sh Unreleased)" ]] || die "CHANGELOG.md has nothing under \"## Unreleased\""
[[ -z "$(git status --porcelain)" ]] || die "there are uncommitted changes"
[[ "$(git branch --show-current)" == main ]] || die "not on main"
git fetch --quiet --tags origin main
[[ "$(git rev-parse HEAD)" == "$(git rev-parse origin/main)" ]] || die "main and origin/main differ: push or pull first"
git rev-parse -q --verify "refs/tags/$tag" >/dev/null && die "$tag already exists"
echo "$current -> $version"

# From here on, put the version files back if we do not get to commit them.
committed=false
restore() { $committed || git checkout --quiet -- Cargo.toml Cargo.lock CHANGELOG.md; }
trap restore EXIT

step "Version $version"
sed -i '' "1,/^version = /s/^version = .*/version = \"$version\"/" Cargo.toml
sed -i '' "s/^## Unreleased\$/## Unreleased\\
\\
## $version - $(date +%Y-%m-%d)/" CHANGELOG.md
cargo test --quiet

echo
echo "Notes of $version:"
echo
scripts/release-notes.sh "$version"
echo

if $dry_run; then
    step "Dry run: nothing was committed or pushed"
    exit 0
fi

read -r -p "Commit, tag $tag and push to main? GitHub Actions then builds a draft release. [y/N] " answer
[[ "$answer" == y || "$answer" == Y ]] || die "nothing was pushed"

git add Cargo.toml Cargo.lock CHANGELOG.md
git commit --quiet -m "Release $version"
committed=true
git tag -a "$tag" -m "AfterSight $version"
git push --quiet --atomic origin main "$tag" ||
    die "the push failed. Nothing is public; to start again: git tag -d $tag && git reset --hard HEAD~1"

repo="$(git remote get-url origin | sed -E 's#(git@github.com:|https://github.com/)##; s#\.git$##')"
echo
echo "Pushed $tag. The release is built at https://github.com/$repo/actions"
echo "Approve the \"release\" environment there, then publish the draft:"
echo "  https://github.com/$repo/releases"
