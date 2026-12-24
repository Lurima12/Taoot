#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Publish an already-built Taoot bundle to the GitHub release page.
#
# Usage: scripts/publish-release.sh VERSION [BUNDLE]
#
# Before running:
#   - update Cargo.toml, CHANGELOG.md and the metainfo release to VERSION;
#   - commit and push main (the script requires a clean tree and tags HEAD);
#   - build the bundle (scripts/build-flatpak.sh) and place it at BUNDLE
#     (default: Taoot.flatpak in the repository root).
#
# The script creates/checks the annotated vVERSION tag, uploads the bundle and
# its SHA-256 checksum, and uses the CHANGELOG section as the release notes.

set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
version=${1:-}
bundle=${2:-"$root/Taoot.flatpak"}

if [ -z "$version" ]; then
    echo "Usage: scripts/publish-release.sh VERSION [BUNDLE]" >&2
    exit 2
fi

tag="v$version"
cargo_version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n 1)
if [ "$cargo_version" != "$version" ]; then
    echo "Cargo.toml version is '$cargo_version', expected '$version'" >&2
    exit 1
fi

if [ ! -f "$bundle" ]; then
    echo "Bundle not found: $bundle" >&2
    echo "Build it first with scripts/build-flatpak.sh" >&2
    exit 1
fi

if [ -n "$(git -C "$root" status --porcelain)" ]; then
    echo "Working tree is not clean; commit or stash changes first" >&2
    exit 1
fi

if ! git -C "$root" rev-parse -q --verify "refs/tags/$tag" >/dev/null; then
    git -C "$root" tag -a "$tag" -m "Taoot $version"
fi

head=$(git -C "$root" rev-parse HEAD)
tag_commit=$(git -C "$root" rev-parse "$tag^{commit}")
if [ "$head" != "$tag_commit" ]; then
    echo "Tag $tag does not point at HEAD" >&2
    exit 1
fi

if gh release view "$tag" -R Lurima12/Taoot >/dev/null 2>&1; then
    echo "Release $tag already exists on GitHub" >&2
    exit 1
fi

bundle_dir=$(CDPATH= cd -- "$(dirname -- "$bundle")" && pwd)
bundle_name=$(basename -- "$bundle")
sha_file="$bundle_dir/$bundle_name.sha256"
(
    cd "$bundle_dir"
    sha256sum "$bundle_name" > "$bundle_name.sha256"
)
checksum=$(cat "$sha_file")

notes_file=$(mktemp)
trap 'rm -f "$notes_file"' EXIT
{
    printf '# Taoot %s\n\n' "$version"
    awk -v ver="$version" '
        index($0, "## [" ver "]") == 1 { flag = 1; next }
        flag && /^## \[/ { exit }
        flag { print }
    ' "$root/CHANGELOG.md"
    printf '\n## Install\n\n```sh\nflatpak install --user ./%s\n```\n' "$bundle_name"
    printf '\n## Checksum\n\n```text\n%s\n```\n' "$checksum"
} > "$notes_file"

if [ ! -s "$notes_file" ] || ! grep -q '^### ' "$notes_file"; then
    echo "Could not find a CHANGELOG section for $version" >&2
    exit 1
fi

git -C "$root" push origin "$tag"
gh release create "$tag" "$bundle" "$sha_file" -R Lurima12/Taoot \
    --title "Taoot $version" --notes-file "$notes_file"
