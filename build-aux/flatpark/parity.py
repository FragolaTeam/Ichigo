#!/usr/bin/env python3
"""Keep every Flatpak build of Ichigo configured the same, using only the files of this repository.

The FlatPark recipe in build-aux/flatpark/<app id>/ declares how the app runs; the release and
development manifests copy its sandbox keys. The AppStream file of data/ and the one of the recipe
are the same bytes. Nothing is fetched and no other repository is read. Needs PyYAML
(Debian/Ubuntu: python3-yaml).

  parity.py check   the manifests, AppStream and D-Bus service of this repository agree
  parity.py sync    rewrite the shared keys of the two manifests from the recipe
"""
import json
import sys
from pathlib import Path

import yaml

REPO = Path(__file__).resolve().parents[2]
APP = "io.github.FragolaTeam.Ichigo"
MIRROR = REPO / "build-aux/flatpark" / APP
DATA = REPO / "data"
MANIFESTS = (REPO / f"build-aux/flatpak/{APP}.release.json", REPO / f"{APP}.json")
# What decides how the installed app runs. Everything else (modules, sources, build options,
# cleanup) belongs to each way of building it.
SHARED = ("id", "runtime", "runtime-version", "sdk", "command", "finish-args", "add-extensions")


def recipe():
    return yaml.safe_load((MIRROR / f"{APP}.yml").read_text(encoding="utf8"))


def check():
    source = recipe()
    problems = []
    for path in MANIFESTS:
        manifest = json.loads(path.read_text(encoding="utf8"))
        problems += [f"{path.relative_to(REPO)}: '{key}' differs from the FlatPark recipe "
                     "(run build-aux/flatpark/parity.py sync)"
                     for key in SHARED if manifest.get(key) != source.get(key)]
    service = (DATA / f"{APP}.service.in").read_text().replace("@bindir@", "/app/bin")
    if service != (MIRROR / f"{APP}.service").read_text():
        problems.append("D-Bus service: data/ and the FlatPark recipe differ")
    metainfo = DATA / f"{APP}.metainfo.xml.in"
    copy = MIRROR / f"{APP}.metainfo.xml"
    if metainfo.read_bytes() != copy.read_bytes():
        problems.append(f"AppStream: {metainfo.relative_to(REPO)} and {copy.relative_to(REPO)} "
                        "are not byte identical")
    return problems


def sync():
    source = recipe()
    for path in MANIFESTS:
        manifest = json.loads(path.read_text(encoding="utf8"))
        manifest.update({key: source[key] for key in SHARED})
        path.write_text(json.dumps(manifest, indent=2, ensure_ascii=False) + "\n", encoding="utf8")
    return check()


def main(argv):
    commands = {("check",): check, ("sync",): sync}
    if tuple(argv) not in commands:
        print(__doc__, file=sys.stderr)
        return 2
    problems = commands[tuple(argv)]()
    for problem in problems:
        print(f"parity: {problem}", file=sys.stderr)
    if not problems:
        print(f"parity: {argv[0]} ok")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
