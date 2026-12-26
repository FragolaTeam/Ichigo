# Installation tree and FlatPark

Ichigo is released in two forms, both from the same `flatpak-builder` build:

| Asset | For |
| --- | --- |
| `ichigo.flatpak` | Installing the bundle by hand |
| `ichigo-linux-x86_64.tar.zst` | Packages that fetch the app at install time (Flatpak *extra-data*), such as [FlatPark](https://github.com/flatpark/flatpark) |
| `ichigo-linux-x86_64.tar.zst.sha256` | Verifying the tarball (`sha256sum -c`) |
| `ichigo-linux-x86_64.json` | Version, runtime, SHA-256 and size, read by the update resolver |

The tarball is **not** a portable Linux build. It is compiled against `org.gnome.Platform` 51 and
needs that runtime's libraries. Ichigo stays supported only as a Flatpak.

## Build the tree locally

Needs Flatpak, flatpak-builder, `zstd`, the runtime, SDK and Rust extension (flatpak-builder
installs them with `--install-deps-from`), and the submodule (`git submodule update --init`).

```sh
flatpak-builder --user --install-deps-from=flathub --force-clean --default-branch=stable \
  build-dir build-aux/flatpak/io.github.FragolaTeam.Ichigo.release.json
build-aux/make-install-tree.sh build-dir/files dist
(cd dist && sha256sum -c ichigo-linux-x86_64.tar.zst.sha256)
```

## Tree format

One top folder, extracted as `/app/extra/ichigo`:

```
ichigo/
  bin/ichigo
  share/ichigo/ichigo.gresource
  share/applications/   share/metainfo/   share/icons/   share/glib-2.0/schemas/
  share/licenses/io.github.FragolaTeam.Ichigo/LICENSE
```

The binary finds its resources relative to itself (`ichigo_core::datadir`) and falls back to the
folder Meson compiled in, so the bundle behaves as before. Files are `0644`, the binary and
folders `0755`, owners `0:0`, names sorted, timestamps from `SOURCE_DATE_EPOCH`. The same input
gives the same bytes with the same `tar` and `zstd`; two compilations are not guaranteed to.

The D-Bus service file is not in the tree: it holds an absolute path, and Flatpak only exports
files that exist when the package is built. The FlatPark package ships its own, together with the
desktop entry, icon and metainfo.

## Releases

Pushing a `vX.Y.Z` tag runs [`release.yml`](../.github/workflows/release.yml). It attaches the
assets to the release of that tag, or creates a **draft** for you to review and publish. An
existing `ichigo.flatpak` and existing tree assets are never replaced, because installed packages
pin the checksum: to fix a published build, release a new version. The workflow can also be run by
hand for an existing tag that has these files.

If you publish a release from the web page first, the assets appear when the workflow finishes.
Until then the resolver fails and FlatPark keeps its current pin. Repositories with immutable
releases must use the tag-first order.

## Updates in FlatPark

`resolve-update.sh` (in `build-aux/flatpark/io.github.FragolaTeam.Ichigo/`) reads the latest
stable release and prints:

```json
{
  "version": "1.0.0",
  "releaseDate": "2027-01-02",
  "releaseUrl": "https://github.com/FragolaTeam/Ichigo/releases/tag/v1.0.0",
  "sources": [
    { "filename": "ichigo-linux-x86_64.tar.zst", "arch": "x86_64", "url": "…", "sha256": "…", "size": 0 }
  ]
}
```

It never downloads the application. It exits with an error, printing nothing on stdout, when the
release has a tag other than `vX.Y.Z`, is older than 1.0.0, lacks
an asset, was built for a runtime other than the one in the package manifest, or does not match
what GitHub reports. A runtime upgrade therefore needs the new `runtime-version` in both the
release manifest and FlatPark's manifest before FlatPark takes the release.

## Submitting to FlatPark

The manifest has a placeholder pin (`size: 0`), so FlatPark's audit rejects it until step 2.

1. Publish a release that carries the tree (1.0.0 or later) and check that the four assets are there.
2. In a fork of `flatpark/flatpark`:

   ```sh
   build-aux/flatpark/export.sh ../flatpark
   cd ../flatpark
   id=io.github.FragolaTeam.Ichigo
   (cd registry/$id && ./resolve-update.sh) \
     | node scripts/update/update-pins.mjs registry/$id/$id.yml registry/$id/$id.metainfo.xml
   node scripts/audit-descriptor.mjs registry/$id/flatpark.yml
   ./scripts/check-apply-extra.sh $id
   ```

3. Remove the placeholder comment from the manifest and describe the release in the metainfo.
4. Add your row to `docs/reference/upstream-approvals.md`, linking the PR, and test the installed
   package (below) before opening it.

FlatPark maintains the pin from then on, so `export.sh` refuses to overwrite an existing folder.

## Differences from the bundle

| | `ichigo.flatpak` | FlatPark |
| --- | --- | --- |
| Devices | `--device=all` | `--device=dri`, `--device=input` |
| `/media`, `/run/media`, `/mnt` | shared | not shared; per-user override |
| Minimum Flatpak | unchanged | 1.16 |

See [PERMISSIONS.md](PERMISSIONS.md#flatpak-permissions) for what this costs. FlatPark's own guide
suggests keeping `--device=all` for old Flatpak versions; this package chooses the narrower grant,
and a reviewer may ask about it.

Both use the same app id, so settings, runners and prefixes in `~/.var/app/` are shared. Moving
from one to the other means uninstalling without `--delete-data` and installing again.

## Verify before publishing

None of this is verified by the automated tests; try it on an installed package:

- The window opens, and a game installs and starts with each runner.
- GPU: AMD or Intel, and NVIDIA with its GL extension.
- Controllers over USB and Bluetooth, with the default grants and with `--device=all`.
- gamescope, MangoHud, GameMode, native Wayland, NTSYNC.
- A library on an external drive, through the folder button and through an override.
- Screenshot key and screenshot folder.
- A `--system` install (runs `apply_extra` as root without capabilities).
