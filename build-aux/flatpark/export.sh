#!/usr/bin/env bash
# Copy the FlatPark package into a checkout of github.com/flatpark/flatpark, adding the files that
# have their source in data/.
#
#   build-aux/flatpark/export.sh <flatpark-checkout>
set -euo pipefail
[ $# -eq 1 ] && [ -d "$1/registry" ] || { echo "usage: export.sh <flatpark-checkout>" >&2; exit 1; }
repo="$(cd "$(dirname "$0")/../.." && pwd)"
id=io.github.FragolaTeam.Ichigo
dest="$1/registry/$id"
[ ! -e "$dest" ] || { echo "export: $dest already exists; FlatPark maintains its pin there" >&2; exit 1; }
cp -R "$repo/build-aux/flatpark/$id" "$dest"
cp "$repo/data/$id.desktop.in" "$dest/$id.desktop"
cp "$repo/data/icons/hicolor/512x512/apps/$id.png" "$dest/$id.png"
echo "exported to $dest"
