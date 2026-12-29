#!/usr/bin/env python3
"""Keep every Flatpak build of Ichigo configured like the package FlatPark publishes.

The source of truth is the FlatPark recipe in build-aux/flatpark/<app id>/, a mirror of the one
merged in github.com/flatpark/flatpark. The release and development manifests take their sandbox
configuration from it. Needs PyYAML (Debian/Ubuntu: python3-yaml).

  parity.py check                 the two manifests and data/ agree with the mirror (offline)
  parity.py sync                  rewrite the shared keys of the two manifests from the mirror
  parity.py remote <checkout>     the mirror agrees with a checkout of flatpark/flatpark
"""
import json
import sys
import xml.etree.ElementTree as ET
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


def recipe(folder):
    """The FlatPark manifest without its pin, which FlatPark updates on every release."""
    manifest = yaml.safe_load((folder / f"{APP}.yml").read_text(encoding="utf8"))
    for module in manifest["modules"]:
        module["sources"] = [s for s in module["sources"] if s["type"] != "extra-data"]
    return manifest


def metainfo(path, ignore_distributor_text):
    """Canonical metainfo without what legitimately differs."""
    root = ET.parse(path).getroot()
    for child in list(root):
        dropped = child.tag == "releases"  # FlatPark adds one per published release.
        if ignore_distributor_text:
            dropped = dropped or child.tag == "description" or (
                child.tag == "url" and child.get("type") in ("bugtracker", "contact"))
        if dropped:
            root.remove(child)
    return ET.canonicalize(ET.tostring(root, encoding="unicode"), strip_text=True)


def check():
    source = recipe(MIRROR)
    problems = []
    for path in MANIFESTS:
        manifest = json.loads(path.read_text(encoding="utf8"))
        problems += [f"{path.relative_to(REPO)}: '{key}' differs from the FlatPark recipe "
                     "(run build-aux/flatpark/parity.py sync)"
                     for key in SHARED if manifest.get(key) != source.get(key)]
    service = (DATA / f"{APP}.service.in").read_text().replace("@bindir@", "/app/bin")
    if service != (MIRROR / f"{APP}.service").read_text():
        problems.append("D-Bus service: data/ and the FlatPark recipe differ")
    if metainfo(DATA / f"{APP}.metainfo.xml.in", True) != metainfo(MIRROR / f"{APP}.metainfo.xml", True):
        problems.append("metainfo: data/ and the FlatPark recipe differ")
    return problems


def sync():
    source = recipe(MIRROR)
    for path in MANIFESTS:
        manifest = json.loads(path.read_text(encoding="utf8"))
        manifest.update({key: source[key] for key in SHARED})
        path.write_text(json.dumps(manifest, indent=2, ensure_ascii=False) + "\n", encoding="utf8")
    return check()


def remote(checkout):
    published = Path(checkout) / "registry" / APP
    if not published.is_dir():
        return [f"{published} does not exist"]
    problems = []
    if recipe(MIRROR) != recipe(published):
        problems.append(f"{APP}.yml")
    if yaml.safe_load((MIRROR / "flatpark.yml").read_text()) != \
            yaml.safe_load((published / "flatpark.yml").read_text()):
        problems.append("flatpark.yml")
    if metainfo(MIRROR / f"{APP}.metainfo.xml", False) != metainfo(published / f"{APP}.metainfo.xml", False):
        problems.append(f"{APP}.metainfo.xml")
    files = {name: MIRROR / name for name in
             ("apply_extra.sh", "ichigo-wrapper", "resolve-update.sh", f"{APP}.service")}
    files[f"{APP}.desktop"] = DATA / f"{APP}.desktop.in"
    files[f"{APP}.png"] = DATA / f"icons/hicolor/512x512/apps/{APP}.png"
    problems += [name for name, local in files.items()
                 if not (published / name).is_file() or local.read_bytes() != (published / name).read_bytes()]
    known = set(files) | {f"{APP}.yml", "flatpark.yml", f"{APP}.metainfo.xml"}
    problems += [f"{p.name} (only in FlatPark)" for p in published.iterdir() if p.name not in known]
    return [f"differs from the published package: {name}" for name in problems]


def main(argv):
    commands = {("check",): check, ("sync",): sync}
    if tuple(argv) in commands:
        problems = commands[tuple(argv)]()
    elif len(argv) == 2 and argv[0] == "remote":
        problems = remote(argv[1])
    else:
        print(__doc__, file=sys.stderr)
        return 2
    for problem in problems:
        print(f"parity: {problem}", file=sys.stderr)
    if not problems:
        print(f"parity: {argv[0]} ok")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
