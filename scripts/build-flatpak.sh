#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Build Taoot, install it for the current user, and write a local Flatpak
# bundle. The bundle still needs org.gnome.Platform//50 on the machine that
# installs it. scrcpy and adb are built from source, so the first build also
# fetches and compiles protobuf, googletest and android-tools.
#
# Usage: scripts/build-flatpak.sh [output.flatpak]

set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
state_dir=${TAOOT_STATE_DIR:-/tmp/taoot-state}
repo_dir=${TAOOT_REPO_DIR:-/tmp/taoot-repo}
build_dir=${TAOOT_BUILD_DIR:-/tmp/taoot-build}
bundle=${1:-"$root/Taoot.flatpak"}

flatpak-builder --user --install --force-clean \
    --state-dir="$state_dir" \
    --repo="$repo_dir" \
    "$build_dir" \
    "$root/build-aux/io.github.Lurima12.Taoot.json"

flatpak build-bundle "$repo_dir" "$bundle" io.github.Lurima12.Taoot
echo "Wrote $bundle"
