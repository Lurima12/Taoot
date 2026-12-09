#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Build Taoot, install it for the current user, export an OSTree repository
# and write a local Flatpak bundle.
#
# Environment:
#   TAOOT_STATE_DIR, TAOOT_REPO_DIR, TAOOT_BUILD_DIR  build locations
#   TAOOT_REPO_URL     public URL of the exported repository; when set, a
#                      Taoot.flatpakrepo is written next to the bundle
#   TAOOT_GPG_KEY      GPG key id or fingerprint used to sign the repository
#   TAOOT_GPG_HOMEDIR  GPG home containing that key (optional)
#
# The repository is meant to be uploaded as-is (for example to GitHub Pages)
# together with the generated Taoot.flatpakrepo, and installed with:
#   flatpak remote-add --user --if-not-exists taoot https://example.org/Taoot.flatpakrepo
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

# Publishable metadata: the summary must exist before build-bundle copies it,
# and static deltas keep updates small.
if [ -n "${TAOOT_GPG_KEY:-}" ]; then
    if [ -n "${TAOOT_GPG_HOMEDIR:-}" ]; then
        flatpak build-update-repo --generate-static-deltas --prune \
            --gpg-sign="$TAOOT_GPG_KEY" --gpg-homedir="$TAOOT_GPG_HOMEDIR" \
            "$repo_dir"
    else
        flatpak build-update-repo --generate-static-deltas --prune \
            --gpg-sign="$TAOOT_GPG_KEY" "$repo_dir"
    fi
else
    flatpak build-update-repo --generate-static-deltas --prune "$repo_dir"
fi

flatpak build-bundle "$repo_dir" "$bundle" io.github.Lurima12.Taoot
echo "Wrote $bundle"

if [ -n "${TAOOT_REPO_URL:-}" ]; then
    repo_file="$root/Taoot.flatpakrepo"
    {
        echo "[Flatpak Repo]"
        echo "Title=Taoot"
        echo "Url=$TAOOT_REPO_URL"
        echo "Homepage=https://github.com/Lurima12/Taoot"
        echo "Comment=Native GNOME GUI for scrcpy"
        echo "RuntimeRepo=https://dl.flathub.org/repo/flathub.flatpakrepo"
        echo "Icon=https://raw.githubusercontent.com/Lurima12/Taoot/main/data/icons/hicolor/scalable/apps/io.github.Lurima12.Taoot.svg"
        if [ -n "${TAOOT_GPG_KEY:-}" ]; then
            printf 'GPGKey='
            if [ -n "${TAOOT_GPG_HOMEDIR:-}" ]; then
                gpg --homedir "$TAOOT_GPG_HOMEDIR" --export "$TAOOT_GPG_KEY" \
                    | base64 -w0
            else
                gpg --export "$TAOOT_GPG_KEY" | base64 -w0
            fi
            echo
        fi
    } > "$repo_file"
    echo "Wrote $repo_file for $TAOOT_REPO_URL"
    if [ -z "${TAOOT_GPG_KEY:-}" ]; then
        echo "warning: unsigned repository; only add it with --no-gpg-verify for a private test" >&2
    fi
fi
