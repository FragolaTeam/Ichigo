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

Needs Flatpak, flatpak-builder, `zstd`, PyYAML, the runtime, SDK and Rust extension (flatpak-builder
installs them with `--install-deps-from`), and the submodule (`git submodule update --init`).

```sh
python3 build-aux/flatpark/parity.py check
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
release manifest and FlatPark's manifest before FlatPark takes the release (see below).

## One configuration for every build

This repository is the reference. `build-aux/flatpark/io.github.FragolaTeam.Ichigo/` is the
FlatPark recipe and declares how Ichigo runs: runtime, SDK, command, `finish-args` and
`add-extensions`. The release manifest and the GNOME Builder manifest copy those keys. Do not edit
them there.

`build-aux/flatpark/parity.py check` reads only files of this repository and fails when:

- a manifest differs from the recipe in one of those keys (lists are compared in order),
- `data/io.github.FragolaTeam.Ichigo.metainfo.xml.in` and the `metainfo.xml` of the recipe are not
  byte identical, `<releases>` included,
- the D-Bus service of `data/` and of the recipe differ.

It runs in `check.sh`, in CI (through `test-packaging.py`), in the release workflow of every tag,
and in `make-install-tree.sh`, so a package built by hand passes it too.

It does **not** read `flatpark/flatpark`: nothing reports that the published copy differs from
this one. To change a permission or the AppStream:

1. Edit the recipe, run `build-aux/flatpark/parity.py sync`, and update
   [PERMISSIONS.md](PERMISSIONS.md). For the AppStream, edit the file in `data/` and copy it over
   the recipe's `metainfo.xml`.
2. Open the same change in `flatpark/flatpark`, leaving its `extra-data` pin as it is.

A new version therefore needs its `<release>` entry in both AppStream files.

How each package installs files (`modules`, build options, cleanup) may differ. `export.sh` was
for the first submission and refuses to overwrite the published folder.

The user's own `flatpak override` grants are not part of the package configuration. FlatPark's
`flatpark.yml` lists two optional ones (`/run/media`, `--device=all`); they are never defaults.

## Announcing a release to FlatPark

[`flatpark/publish-action`](https://github.com/flatpark/publish-action) asks FlatPark to resolve
the new release at once. It needs no token or secret. `flatpark-notify.yml` runs it when a
maintainer publishes a release that has its assets; `release.yml` runs it when the release was
already public before the assets were attached. If both miss, FlatPark's daily poll still takes it.

## Verify before publishing

None of this is verified by the automated tests; try it on an installed package:

- The window opens, and a game installs and starts with each runner.
- GPU: AMD or Intel, and NVIDIA with its GL extension.
- Controllers over USB and Bluetooth, with the default grants and with a `--device=all` override.

The full checklist is [FLATPAK_TESTING.md](../FLATPAK_TESTING.md).
- gamescope, MangoHud, GameMode, native Wayland, NTSYNC.
- A library on an external drive, through the folder button and through an override.
- Screenshot key and screenshot folder.
- A `--system` install (runs `apply_extra` as root without capabilities).
