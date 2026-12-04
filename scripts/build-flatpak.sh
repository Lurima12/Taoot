#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Build Tumbu, install it for the current user, and write a local Flatpak
# bundle. The bundle still needs org.gnome.Platform//50 on the machine that
# installs it, and the first build downloads the pinned scrcpy and adb.
#
# Usage: scripts/build-flatpak.sh [output.flatpak]

set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
state_dir=${TUMBU_STATE_DIR:-/tmp/tumbu-state}
repo_dir=${TUMBU_REPO_DIR:-/tmp/tumbu-repo}
build_dir=${TUMBU_BUILD_DIR:-/tmp/tumbu-build}
bundle=${1:-"$root/Tumbu.flatpak"}

flatpak-builder --user --install --force-clean \
    --state-dir="$state_dir" \
    --repo="$repo_dir" \
    "$build_dir" \
    "$root/build-aux/io.github.Lurima12.Tumbu.json"

flatpak build-bundle "$repo_dir" "$bundle" io.github.Lurima12.Tumbu
echo "Wrote $bundle"
