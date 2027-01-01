#!/usr/bin/env bash
# Pack a built Flatpak /app tree as a relocatable tarball (see docs/PACKAGING.md).
#
#   build-aux/make-install-tree.sh <app-root> <out-dir>
#
# <app-root> is the `files/` folder of a flatpak-builder build directory, so the binary is the one
# built against the GNOME runtime it will run on. Writes to <out-dir>:
#   ichigo-linux-x86_64.tar.zst          the tree, under a single top folder `ichigo/`
#   ichigo-linux-x86_64.tar.zst.sha256   sha256sum format
#   ichigo-linux-x86_64.json             version, runtime, sha256 and size (read by the resolver)
# The same input and SOURCE_DATE_EPOCH give the same bytes with the same tar and zstd.
set -euo pipefail

die() { echo "make-install-tree: $*" >&2; exit 1; }
[ $# -eq 2 ] || die "usage: make-install-tree.sh <app-root> <out-dir>"
for tool in tar zstd python3 sha256sum; do
    command -v "$tool" >/dev/null 2>&1 || die "missing command: $tool"
done

repo="$(cd "$(dirname "$0")/.." && pwd)"
# A package built by hand passes the same check as a tagged release.
python3 -I "$repo/build-aux/flatpark/parity.py" check >&2 || die "parity check failed"
app_root="$(cd "$1" 2>/dev/null && pwd)" || die "no such folder: $1"
mkdir -p "$2"
out="$(cd "$2" && pwd)"

id=io.github.FragolaTeam.Ichigo
name=ichigo-linux-x86_64
version="$(sed -n "s/.*version: '\([0-9][^']*\)'.*/\1/p" "$repo/meson.build" | head -n1)"
[ -n "$version" ] || die "no version in meson.build"
epoch="${SOURCE_DATE_EPOCH:-$(git -C "$repo" log -1 --format=%ct 2>/dev/null || echo 0)}"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
tree="$work/ichigo"

# Explicit list: whatever is not named here is not shipped. The D-Bus service file is left out on
# purpose (its Exec= is an absolute path and Flatpak cannot export it from extra-data).
copy() { # copy <mode> <path under app-root> [destination under the tree]
    [ -f "$app_root/$2" ] || die "missing in $app_root: $2"
    install -D -m "$1" "$app_root/$2" "$tree/${3:-$2}"
}
copy 0755 bin/ichigo
copy 0644 share/ichigo/ichigo.gresource
copy 0644 "share/applications/$id.desktop"
copy 0644 "share/metainfo/$id.metainfo.xml"
copy 0644 "share/icons/hicolor/512x512/apps/$id.png"
copy 0644 "share/glib-2.0/schemas/$id.gschema.xml"
install -D -m 0644 "$repo/LICENSE" "$tree/share/licenses/$id/LICENSE"

# An x86_64 ELF: 0x7f 'E' 'L' 'F', 64-bit, and e_machine 62.
python3 -I - "$tree/bin/ichigo" <<'PY' || die "bin/ichigo is not an x86_64 ELF binary"
import sys
head = open(sys.argv[1], "rb").read(20)
sys.exit(0 if head[:5] == b"\x7fELF\x02" and head[18:20] == b"\x3e\x00" else 1)
PY

find "$tree" -type d -exec chmod 0755 {} +
tar --sort=name --mtime="@$epoch" --owner=0 --group=0 --numeric-owner --format=gnu \
    -C "$work" -cf "$work/$name.tar" ichigo
zstd -q -19 -T1 -f "$work/$name.tar" -o "$out/$name.tar.zst"

(cd "$out" && sha256sum "$name.tar.zst" > "$name.tar.zst.sha256")

python3 -I - "$repo/build-aux/flatpak/$id.release.json" "$out" "$name" "$version" <<'PY'
import hashlib, json, pathlib, sys
manifest, out, name, version = sys.argv[1:]
runtime = json.load(open(manifest))
archive = pathlib.Path(out, name + ".tar.zst")
data = archive.read_bytes()
info = {
    "schema": 1,
    "name": archive.name,
    "version": version,
    "arch": "x86_64",
    "runtime": runtime["runtime"],
    "runtimeVersion": runtime["runtime-version"],
    "sha256": hashlib.sha256(data).hexdigest(),
    "size": len(data),
}
pathlib.Path(out, name + ".json").write_text(json.dumps(info, indent=2) + "\n")
PY

cat "$out/$name.json"
