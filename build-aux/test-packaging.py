#!/usr/bin/env python3
"""Tests of the packaging scripts: installation tree, apply_extra, resolver, parity.

Needs bash, tar, zstd, jq, bsdtar and PyYAML; no network and no Flatpak. Run: build-aux/test-packaging.py
"""
import hashlib
import json
import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
APP = "io.github.FragolaTeam.Ichigo"
PACKAGE = REPO / "build-aux/flatpark" / APP
ARCHIVE = "ichigo-linux-x86_64.tar.zst"
METADATA = "ichigo-linux-x86_64.json"
ELF_X86_64 = b"\x7fELF\x02\x01\x01" + bytes(11) + b"\x3e\x00" + bytes(44)



def run(*argv, env=None):
    return subprocess.run(argv, capture_output=True, text=True, env={**os.environ, **(env or {})})


class Scratch(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp)


class InstallTree(Scratch):
    def app_root(self, binary=ELF_X86_64):
        root = self.tmp / "app"
        files = {
            "bin/ichigo": binary,
            "share/ichigo/ichigo.gresource": b"resource",
            f"share/applications/{APP}.desktop": b"desktop",
            f"share/metainfo/{APP}.metainfo.xml": b"metainfo",
            f"share/icons/hicolor/512x512/apps/{APP}.png": b"png",
            f"share/glib-2.0/schemas/{APP}.gschema.xml": b"schema",
            f"share/dbus-1/services/{APP}.service": b"not shipped",
            "lib/debug/ichigo.debug": b"not shipped",
        }
        for name, data in files.items():
            (root / name).parent.mkdir(parents=True, exist_ok=True)
            (root / name).write_bytes(data)
        return root

    def pack(self, root, out):
        return run(str(REPO / "build-aux/make-install-tree.sh"), str(root), str(self.tmp / out),
                   env={"SOURCE_DATE_EPOCH": "1700000000"})

    def test_reproducible_described_and_installable(self):
        root = self.app_root()
        first = self.pack(root, "one")
        self.assertEqual(first.returncode, 0, first.stderr)
        os.utime(root / "bin/ichigo", (1, 1))
        self.assertEqual(self.pack(root, "two").returncode, 0)
        archive = self.tmp / "one" / ARCHIVE
        data = archive.read_bytes()
        self.assertEqual(data, (self.tmp / "two" / ARCHIVE).read_bytes())

        info = json.loads((self.tmp / "one" / METADATA).read_text())
        self.assertEqual(info["sha256"], hashlib.sha256(data).hexdigest())
        self.assertEqual(info["size"], len(data))
        check = subprocess.run(["sha256sum", "-c", ARCHIVE + ".sha256"], cwd=self.tmp / "one",
                               capture_output=True)
        self.assertEqual(check.returncode, 0)

        extra = self.tmp / "extra"
        extra.mkdir()
        shutil.copy(archive, extra)
        applied = run("sh", str(PACKAGE / "apply_extra.sh"), env={"EXTRA_ROOT": str(extra)})
        self.assertEqual(applied.returncode, 0, applied.stderr)
        self.assertEqual((extra / "ichigo/bin/ichigo").stat().st_mode & 0o777, 0o755)
        self.assertEqual((extra / "ichigo/share/ichigo/ichigo.gresource").stat().st_mode & 0o777, 0o644)
        self.assertFalse((extra / ARCHIVE).exists())
        self.assertFalse((extra / "ichigo/share/dbus-1").exists())
        self.assertFalse((extra / "ichigo/lib").exists())

    def test_refuses_an_incomplete_or_foreign_tree(self):
        root = self.app_root(binary=b"#!/bin/sh\n")
        self.assertIn("not an x86_64 ELF", self.pack(root, "out").stderr)
        (root / "bin/ichigo").unlink()
        self.assertIn("missing in", self.pack(root, "out").stderr)


class Resolver(Scratch):
    SHA = "a" * 64

    def resolve(self, release=None, info=None, fail=False):
        """Run the resolver against a fake `curl` that serves `release` and `info`."""
        metadata = {"schema": 1, "name": ARCHIVE, "version": "1.2.0", "arch": "x86_64",
                    "runtime": "org.gnome.Platform", "runtimeVersion": "51",
                    "sha256": self.SHA, "size": 10, **(info or {})}
        answer = {
            "tag_name": "v1.2.0", "draft": False, "prerelease": False,
            "published_at": "2027-01-02T03:04:05Z", "html_url": "https://example.invalid/tag",
            "assets": [
                {"name": ARCHIVE, "size": 10, "digest": "sha256:" + self.SHA,
                 "browser_download_url": "https://example.invalid/" + ARCHIVE},
                {"name": METADATA, "browser_download_url": "https://example.invalid/" + METADATA},
            ],
            **(release or {}),
        }
        (self.tmp / "release").write_text(json.dumps(answer))
        (self.tmp / "info").write_text(json.dumps(metadata))
        curl = self.tmp / "curl"
        curl.write_text(
            "#!/bin/sh\n"
            + ("exit 22\n" if fail else
               'for last; do :; done\ncase "$last" in\n'
               f'*api.github.com*) cat "{self.tmp}/release" ;;\n'
               f'*{METADATA}) cat "{self.tmp}/info" ;;\n'
               "*) echo unexpected download >&2; exit 1 ;;\nesac\n"))
        curl.chmod(0o755)
        return run(str(PACKAGE / "resolve-update.sh"),
                   env={"PATH": f"{self.tmp}:{os.environ['PATH']}"})

    def test_prints_the_flatpark_format(self):
        result = self.resolve()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout), {
            "version": "1.2.0", "releaseDate": "2027-01-02",
            "releaseUrl": "https://example.invalid/tag",
            "sources": [{"filename": ARCHIVE, "arch": "x86_64", "sha256": self.SHA, "size": 10,
                         "url": "https://example.invalid/" + ARCHIVE}],
        })

    def test_fails_without_output(self):
        cases = {
            "network": dict(fail=True),
            "no assets": dict(release={"assets": []}),
            "prerelease": dict(release={"prerelease": True}),
            "odd tag": dict(release={"tag_name": "nightly"}),
            "too old": dict(release={"tag_name": "v0.9.0"}, info={"version": "0.9.0"}),
            "other version": dict(info={"version": "1.1.0"}),
            "other runtime": dict(info={"runtimeVersion": "52"}),
            "bad sha": dict(info={"sha256": "xyz"}),
            "digest": dict(info={"sha256": "b" * 64}),
            "size": dict(info={"size": 11}),
        }
        for name, case in cases.items():
            with self.subTest(name):
                result = self.resolve(**case)
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(result.stdout, "")
                self.assertIn("resolve-update:", result.stderr)


def project_copy(dest):
    """Everything parity.py reads, so a test can make one of our own files drift."""
    for name in ("data", "build-aux", "meson.build", "LICENSE", f"{APP}.json"):
        source = REPO / name
        if source.is_dir():
            shutil.copytree(source, dest / name, ignore=shutil.ignore_patterns("__pycache__"))
        else:
            shutil.copy(source, dest / name)
    return dest


class Parity(Scratch):
    DATA = f"data/{APP}.metainfo.xml.in"
    MIRROR = f"build-aux/flatpark/{APP}/{APP}.metainfo.xml"
    RECIPE = f"build-aux/flatpark/{APP}/{APP}.yml"
    MANIFESTS = (f"build-aux/flatpak/{APP}.release.json", f"{APP}.json")

    def parity(self, repo, command="check"):
        return run("python3", "-I", str(repo / "build-aux/flatpark/parity.py"), command)

    def drifted(self, name, path, old, new):
        repo = self.tmp / name
        repo.mkdir()
        target = project_copy(repo) / path
        data = target.read_bytes()
        self.assertIn(old, data, f"{path} no longer contains {old!r}")
        target.write_bytes(data.replace(old, new, 1))
        return repo

    def test_the_repository_is_consistent(self):
        result = self.parity(REPO)
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_appstream_must_be_byte_identical(self):
        cases = {
            "release": (b"<releases>", b'<releases><release version="9.9.9" date="2027-01-01"/>'),
            "description": (b"unofficial launcher", b"launcher"),
            "bugtracker": (b"template=1-bug.yml", b"template=2-bug.yml"),
            "whitespace": (b"</component>", b"</component> "),
            "line endings": (b"\n", b"\r\n"),
        }
        for side, path in (("data", self.DATA), ("flatpark", self.MIRROR)):
            for name, (old, new) in cases.items():
                with self.subTest(f"{side} {name}"):
                    result = self.parity(self.drifted(f"{side}-{name}", path, old, new))
                    self.assertEqual(result.returncode, 1, result.stdout)
                    self.assertIn("AppStream", result.stderr)

    def test_permissions_must_match_exactly(self):
        cases = {
            "added": (b"--share=ipc", b'--share=ipc", "--device=all'),
            "changed": (b"--filesystem=xdg-pictures", b"--filesystem=home"),
        }
        for index, path in enumerate(self.MANIFESTS):
            for name, (old, new) in cases.items():
                with self.subTest(f"{path} {name}"):
                    result = self.parity(self.drifted(f"{index}-{name}", path, old, new))
                    self.assertEqual(result.returncode, 1, result.stdout)
                    self.assertIn("finish-args", result.stderr)
        with self.subTest("removed from the FlatPark recipe"):
            result = self.parity(self.drifted("recipe", self.RECIPE, b"  - --share=ipc\n", b""))
            self.assertEqual(result.returncode, 1, result.stdout)
            self.assertIn("finish-args", result.stderr)

    def test_never_compares_with_a_flatpark_checkout(self):
        result = run("python3", "-I", str(REPO / "build-aux/flatpark/parity.py"), "remote", str(self.tmp))
        self.assertEqual(result.returncode, 2, result.stderr)
        for workflow in (REPO / ".github/workflows").glob("*.yml"):
            with self.subTest(workflow.name):
                self.assertNotIn("github.com/flatpark/flatpark ", workflow.read_text())

    def test_packing_by_hand_refuses_a_drifted_repository(self):
        repo = self.drifted("pack", self.MIRROR, b"</component>", b"</component> ")
        result = run(str(repo / "build-aux/make-install-tree.sh"), str(self.tmp), str(self.tmp / "out"))
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("AppStream", result.stderr)
        self.assertFalse((self.tmp / "out" / ARCHIVE).exists())


if __name__ == "__main__":
    unittest.main()
