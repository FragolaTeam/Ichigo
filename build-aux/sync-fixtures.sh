#!/bin/sh
# Refreshes crates/ichigo-games/fixtures from a checkout of FragolaTeam/game-manifests.
# Usage: build-aux/sync-fixtures.sh /path/to/game-manifests
set -eu
src=${1:?usage: sync-fixtures.sh /path/to/game-manifests}
dst="$(dirname "$0")/../crates/ichigo-games/fixtures"
cp "$src/catalog.json" "$dst/catalog.json"
cp "$src/vocabulary/tags.json" "$dst/tags.json"
cp "$src/vocabulary/audio_languages.json" "$dst/audio_languages.json"
cp "$src/common/settings.json" "$dst/common_settings.json"
for game in "$src"/games/*/; do
  cp "$game/game.json" "$dst/games/$(basename "$game").json"
done
echo "fixtures updated; also update the game list in crates/ichigo-games/src/fixtures.rs if games changed"
