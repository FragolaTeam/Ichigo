#!/usr/bin/env python3
"""Checks the project rules that are written in AGENTS.md / ARCHITECTURE.md but live in no compiler.

Needs only python3 (no Cargo, no GTK), so it runs in the cheap `hygiene` CI job and in any agent
sandbox. Usage:  python3 build-aux/check-contracts.py [project-root]

Checks (each one prints its own failures; exit status 1 if any fails):

  i18n-parity    every message id exists in both i18n/en and i18n/es (and nothing is duplicated)
  i18n-used      every `fl!("id")` literal in the Rust sources exists in i18n/en
                 (a missing id renders as the id itself at runtime, with no error)
  global-state   every `static` / `thread_local!` item of non-test code is listed in the
                 "Global state" section of docs/ARCHITECTURE.md
  crate-deps     the internal dependencies of every crate match the "Crates at a glance" table of
                 docs/ARCHITECTURE.md (so the documented dependency direction is the real one)
  game-catalog   the launcher names no game: no game id or download `biz` of the portal's fixture
                 manifests appears as a string literal in non-test Rust code, the i18n files hold
                 no per-game text (`catalog-*`, `tag-*`, `voice-pack-*`), and the fixture copy of
                 the portal (crates/ichigo-games/fixtures) is complete and consistent
  vendor-neutral no publisher or engine name (hoyo, mihoyo, kuro, elementa, sophon, krsdk) in
                 non-test Rust code or the i18n files: behaviour follows manifest capabilities
  doc-links      every relative link in AGENTS.md, docs/*.md and the READMEs points to a file that
                 exists, and every `#anchor` into a Markdown file matches one of its headings
  gtk-free       only ichigo-media and ichigo-ui may depend on or import GTK, libadwaita or WebKit
                 (so that the logic crates build and test without a display)
  workspace-deps member crates declare dependencies as `name.workspace = true` or by path
  no-debug-output no `dbg!`, `todo!`, `unimplemented!`, `println!` or `eprintln!` in non-test code
                 (diagnostics go through `tracing`)
  allow-attrs    `#[allow(..)]` / `#[expect(..)]` only for lints on the approved list, else the
                 line needs `// contracts: allow <reason>`
  no-pub-static  statics stay private: a registry is reached through its module's functions
  file-size      no source file over 1500 lines (split by responsibility before it gets there)
  test-presence  a file of more than 150 lines in a logic crate has tests, or is in the
                 shrink-only baseline of files that do not yet (and a baseline entry that gained
                 tests must be removed, so the list can only get shorter)
  state-enums    the state enums of STATE_MACHINES.md exist, and each variant is named in it
  no-unwrap      no `.unwrap()` in non-test code (crates/ichigo-installer is a submodule with its
                 own rules and is skipped)

Deliberately not checked here (so nobody has to re-investigate):
  - dependency cycles between crates: Cargo refuses them; `crate-deps` pins the layering itself;
  - "no code path holds two registry locks": needs flow analysis, and a regex would guess; it is a
    review rule in ARCHITECTURE.md;
  - "do not change observable behavior": that is what tests are for (see `test-presence`).
Adding a rule: write a `check_*` function returning a list of actionable messages (file:line, what
is wrong, what to do), register it in CHECKS, document it above, and prove it fails on a scratch
copy with the violation injected. Measure the current code first: a rule starts green.

Scope notes: "non-test code" means everything above the first `#[cfg(test)]` of a file, and files
outside `tests/` directories. A line can opt out of no-unwrap or global-state with a trailing
`// contracts: allow <reason>` comment; the reason is mandatory.
"""
from __future__ import annotations

import json
import re
import sys
from pathlib import Path

ROOT = Path(sys.argv[1] if len(sys.argv) > 1 else ".").resolve()
SKIPPED_CRATES = {"ichigo-installer"}
GENERATED = {"src/config.rs"}  # written by Meson: immutable constants, not state
GTK_CRATES = {"ichigo-media", "ichigo-ui"}  # the only crates that may use GTK / libadwaita / WebKit
GTK_DEPENDENCY = re.compile(r"^(gtk4?|libadwaita|adw|webkit6?|gdk4?|gdk-pixbuf|gsk4?|pango|cairo(-rs)?)\b")
GTK_PATH = re.compile(r"\b(gtk4?|adw|webkit6?|gdk4?|gsk4?|gdk_pixbuf)::")
APPROVED_ALLOWS = {"clippy::too_many_arguments"}  # widget builders and worker entry points
MAX_FILE_LINES = 1500
TEST_PRESENCE_MIN_LINES = 150
# Logic files that predate the test-presence rule. Shrink only: add a test, then delete the entry.
UNTESTED_BASELINE = {
    "crates/ichigo-launcher/src/lib.rs",
    "crates/ichigo-launcher/src/report.rs",
    "crates/ichigo-locale/src/lib.rs",
}
LOGIC_CRATES = {"ichigo-core", "ichigo-games", "ichigo-locale", "ichigo-runners", "ichigo-downloads", "ichigo-launcher"}
STATE_ENUMS = ("ActionState", "OpPhase", "UiPhase", "RunnerUpdateState", "RunnerRowState", "KeyCapture", "ShortcutPhase")
ALLOW = re.compile(r"//\s*contracts:\s*allow\s+\S+")


def rust_files() -> list[Path]:
    files = [*ROOT.glob("src/**/*.rs"), *ROOT.glob("crates/*/src/**/*.rs")]
    return sorted(
        f
        for f in files
        if not SKIPPED_CRATES & set(f.relative_to(ROOT).parts)
        and f.relative_to(ROOT).as_posix() not in GENERATED
    )


def non_test_lines(path: Path) -> list[tuple[int, str]]:
    """(line number, text) of every line above the first `#[cfg(test)]`."""
    out = []
    for number, line in enumerate(path.read_text(encoding="utf8").splitlines(), 1):
        if line.strip().startswith("#[cfg(test)]"):
            break
        out.append((number, line))
    return out


def is_comment(line: str) -> bool:
    return line.lstrip().startswith("//")


def message_ids(path: Path) -> tuple[set[str], list[str]]:
    seen: set[str] = set()
    duplicates: list[str] = []
    for line in path.read_text(encoding="utf8").splitlines():
        match = re.match(r"^([A-Za-z][\w-]*)\s*=", line)
        if match:
            if match.group(1) in seen:
                duplicates.append(match.group(1))
            seen.add(match.group(1))
    return seen, duplicates


def check_i18n_parity() -> list[str]:
    base = ROOT / "crates/ichigo-locale/i18n"
    en, en_dupes = message_ids(base / "en/ichigo.ftl")
    es, es_dupes = message_ids(base / "es/ichigo.ftl")
    problems = [f"duplicate id in en: {i}" for i in en_dupes]
    problems += [f"duplicate id in es: {i}" for i in es_dupes]
    problems += [f"id only in en (add it to es): {i}" for i in sorted(en - es)]
    problems += [f"id only in es (add it to en): {i}" for i in sorted(es - en)]
    return problems


def check_i18n_used() -> list[str]:
    en, _ = message_ids(ROOT / "crates/ichigo-locale/i18n/en/ichigo.ftl")
    problems = []
    for path in rust_files():
        text = path.read_text(encoding="utf8")
        for match in re.finditer(r'fl!\(\s*"([^"]+)"', text):
            if match.group(1) not in en:
                line = text.count("\n", 0, match.start()) + 1
                problems.append(
                    f"{path.relative_to(ROOT)}:{line}: fl!(\"{match.group(1)}\") is not in i18n/en"
                )
    return problems


STATIC_ITEM = re.compile(r"^\s*(?:pub(?:\([a-z]+\))?\s+)?static\s+(?:mut\s+)?([A-Z][A-Z0-9_]*)\s*:")


def check_global_state() -> list[str]:
    architecture = (ROOT / "docs/ARCHITECTURE.md").read_text(encoding="utf8")
    start = architecture.find("## Global state")
    end = architecture.find("\n## ", start + 1)
    section = architecture[start:end if end != -1 else None]
    problems = []
    for path in rust_files():
        for number, line in non_test_lines(path):
            match = STATIC_ITEM.match(line)
            if not match or is_comment(line) or ALLOW.search(line):
                continue
            if f"`{match.group(1)}`" not in section:
                problems.append(
                    f"{path.relative_to(ROOT)}:{number}: static `{match.group(1)}` is not listed "
                    "in docs/ARCHITECTURE.md#global-state (add a row, naming its owner)"
                )
    return problems


def declared_dependencies(crate: str) -> set[str]:
    """`ichigo-*` names in the [dependencies] section of a crate's Cargo.toml."""
    text = (ROOT / "crates" / crate / "Cargo.toml").read_text(encoding="utf8")
    match = re.search(r"^\[dependencies\]\n(.*?)(?=^\[|\Z)", text, re.M | re.S)
    body = match.group(1) if match else ""
    return set(re.findall(r"^(ichigo-[\w-]+)\b", body, re.M))


def check_crate_deps() -> list[str]:
    architecture = (ROOT / "docs/ARCHITECTURE.md").read_text(encoding="utf8")
    documented: dict[str, set[str]] = {}
    for row in re.finditer(r"^\| \[`(ichigo-[\w-]+)`\]\([^)]*\) \|.*?\| ([^|]+) \|$", architecture, re.M):
        crate, cell = row.group(1), row.group(2)
        documented[crate] = set(re.findall(r"`(ichigo-[\w-]+)`", cell))
    problems = []
    if "ichigo-ui" in documented:  # the table says "every ichigo-* crate above except ichigo-installer"
        documented["ichigo-ui"] = (set(documented) - {"ichigo-ui"}) - {"ichigo-installer"}
    for crate_dir in sorted((ROOT / "crates").iterdir()):
        crate = crate_dir.name
        if crate in SKIPPED_CRATES or not (crate_dir / "Cargo.toml").exists():
            continue
        if crate not in documented:
            problems.append(f"{crate}: missing from the 'Crates at a glance' table")
            continue
        actual = declared_dependencies(crate)
        for extra in sorted(actual - documented[crate]):
            problems.append(f"{crate} depends on {extra}, which the table does not list")
        for gone in sorted(documented[crate] - actual):
            problems.append(f"{crate}: the table lists {gone}, but Cargo.toml does not depend on it")
    return problems


FIXTURES = "crates/ichigo-games/fixtures"


def fixture_games() -> dict[str, dict]:
    games = {}
    for path in sorted((ROOT / FIXTURES / "games").glob("*.json")):
        games[path.stem] = json.loads(path.read_text(encoding="utf8"))
    return games


def check_game_catalog() -> list[str]:
    games = fixture_games()
    if not games:
        return [f"no game.json found in {FIXTURES}/games"]
    problems = []
    # The fixture copy of the portal is consistent with itself.
    index = json.loads((ROOT / FIXTURES / "catalog.json").read_text(encoding="utf8"))
    listed = {entry["id"] for entry in index["games"]}
    if listed != set(games):
        problems.append(f"{FIXTURES}: catalog.json lists {sorted(listed)}, games/ holds {sorted(games)}")
    for game_id, manifest in games.items():
        if manifest.get("id") != game_id:
            problems.append(f"{FIXTURES}/games/{game_id}.json: `id` is {manifest.get('id')!r}")
    fixtures_rs = (ROOT / "crates/ichigo-games/src/fixtures.rs").read_text(encoding="utf8")
    declared = set(re.findall(r'game!\("([a-z0-9-]+)"\)', fixtures_rs))
    if declared != set(games):
        problems.append(f"fixtures.rs declares {sorted(declared)}, {FIXTURES}/games holds {sorted(games)}")

    # The launcher names no game.
    names = set(games) | {m["source"]["biz"] for m in games.values()}
    literal = re.compile(r'"([^"\\]+)"')
    for path in rust_files():
        if path.name == "fixtures.rs" and path.parent.name == "src" and "ichigo-games" in path.parts:
            continue
        for number, line in non_test_lines(path):
            if is_comment(line):
                continue
            for text in literal.findall(line):
                if text in names:
                    problems.append(
                        f"{path.relative_to(ROOT)}:{number}: \"{text}\" names a game; "
                        "game data comes from the portal's manifests"
                    )

    # No per-game texts in the interface strings.
    base = ROOT / "crates/ichigo-locale/i18n"
    for language in ("en", "es"):
        known, _ = message_ids(base / language / "ichigo.ftl")
        for message in sorted(known):
            if message.startswith(("catalog-", "tag-", "voice-pack-", "wish-screen-")):
                problems.append(f"i18n/{language}: `{message}` is game text; it belongs in the manifest")
    return problems


VENDOR_NAMES = re.compile(r"(?i)hoyo|mihoyo|(?<![a-z])kuro(?![a-z])|elementa(?![a-z])|sophon|krsdk")


def check_vendor_neutral() -> list[str]:
    files = [(path, non_test_lines(path)) for path in rust_files()]
    for path in sorted((ROOT / "crates/ichigo-locale/i18n").rglob("*.ftl")):
        files.append((path, enumerate(path.read_text(encoding="utf8").splitlines(), 1)))
    problems = []
    for path, lines in files:
        if path.name == "fixtures.rs" and "ichigo-games" in path.parts:
            continue
        for number, line in lines:
            if VENDOR_NAMES.search(line):
                problems.append(
                    f"{path.relative_to(ROOT)}:{number}: names a vendor; declare a capability "
                    "in the game manifest instead"
                )
    return problems


def heading_anchors(text: str) -> set[str]:
    anchors = set()
    for heading in re.findall(r"^#{1,6}\s+(.+?)\s*$", text, re.M):
        slug = re.sub(r"[^\w\s-]", "", heading.lower().replace("`", "")).strip()
        anchors.add(re.sub(r"\s", "-", slug))
    return anchors


def check_doc_links() -> list[str]:
    pages = [ROOT / "AGENTS.md", ROOT / "README.md", *ROOT.glob("docs/*.md"), *ROOT.glob("data/README.md"),
             *ROOT.glob("build-aux/README.md")]
    pages += [p for p in ROOT.glob("crates/*/README.md") if p.parent.name not in SKIPPED_CRATES]
    problems = []
    for page in pages:
        for match in re.finditer(r"\]\(([^)\s#]*)(#[^)\s]*)?\)", page.read_text(encoding="utf8")):
            target, anchor = match.group(1), (match.group(2) or "")[1:]
            if target.startswith(("http://", "https://", "mailto:")):
                continue
            destination = (page.parent / target).resolve() if target else page
            where = f"{page.relative_to(ROOT)}: link to {target or '#'}{'#' + anchor if anchor else ''}"
            if not destination.exists():
                problems.append(f"{where}: the file does not exist")
            elif anchor and destination.suffix == ".md":
                if anchor not in heading_anchors(destination.read_text(encoding="utf8")):
                    problems.append(f"{where}: no heading with that anchor")
    return problems


def crate_of(path: Path) -> str:
    parts = path.relative_to(ROOT).parts
    return parts[1] if parts[0] == "crates" else "ichigo"  # `src/` is the application crate


def dependency_lines(crate_toml: Path) -> list[tuple[int, str]]:
    """(line number, text) of the entries under any [*dependencies] table of a Cargo.toml."""
    lines, inside = [], False
    for number, line in enumerate(crate_toml.read_text(encoding="utf8").splitlines(), 1):
        header = re.match(r"^\[(.+)\]\s*$", line)
        if header:
            inside = header.group(1).split(".")[-1].endswith("dependencies") and not header.group(1).startswith("workspace")
        elif inside and line.strip() and not line.lstrip().startswith("#"):
            lines.append((number, line))
    return lines


def member_manifests() -> list[Path]:
    manifests = [ROOT / "Cargo.toml", *sorted((ROOT / "crates").glob("*/Cargo.toml"))]
    return [m for m in manifests if not SKIPPED_CRATES & set(m.relative_to(ROOT).parts)]


def check_gtk_free() -> list[str]:
    problems = []
    for manifest in member_manifests():
        crate = manifest.parent.name if manifest.parent != ROOT else "ichigo"
        if crate in GTK_CRATES or crate == "ichigo":
            continue
        for number, line in dependency_lines(manifest):
            if GTK_DEPENDENCY.match(line.strip()):
                problems.append(
                    f"{manifest.relative_to(ROOT)}:{number}: {crate} must not depend on GTK "
                    f"({line.split('=')[0].strip()}); only {', '.join(sorted(GTK_CRATES))} may"
                )
    for path in rust_files():
        crate = crate_of(path)
        if crate in GTK_CRATES or crate == "ichigo":
            continue
        for number, line in non_test_lines(path):
            if not is_comment(line) and GTK_PATH.search(line.split("//", 1)[0]):
                problems.append(f"{path.relative_to(ROOT)}:{number}: GTK type used in {crate}; move that code to ichigo-ui or ichigo-media")
    return problems


def check_workspace_deps() -> list[str]:
    problems = []
    for manifest in member_manifests():
        for number, line in dependency_lines(manifest):
            if "=" in line and "workspace" not in line and "path" not in line:
                problems.append(
                    f"{manifest.relative_to(ROOT)}:{number}: `{line.strip()}` is declared here; "
                    "declare it once in [workspace.dependencies] and write `name.workspace = true`"
                )
    return problems


DEBUG_MACRO = re.compile(r"\b(dbg|todo|unimplemented|println|eprintln)!\s*\(")


def check_no_debug_output() -> list[str]:
    problems = []
    for path in rust_files():
        for number, line in non_test_lines(path):
            code = line.split("//", 1)[0]
            match = DEBUG_MACRO.search(code)
            if match and not ALLOW.search(line):
                problems.append(f"{path.relative_to(ROOT)}:{number}: `{match.group(1)}!` in non-test code; use tracing (info!, warn!, debug!)")
    return problems


def check_allow_attrs() -> list[str]:
    problems = []
    attribute = re.compile(r"#!?\[(?:allow|expect)\(([^)]*)\)")
    for path in rust_files():
        for number, line in non_test_lines(path):
            match = attribute.search(line)
            if not match or ALLOW.search(line):
                continue
            lints = {lint.strip() for lint in match.group(1).split(",")}
            if not lints <= APPROVED_ALLOWS:
                problems.append(
                    f"{path.relative_to(ROOT)}:{number}: lint suppression {sorted(lints - APPROVED_ALLOWS)} is not "
                    "approved; fix the warning, or add `// contracts: allow <reason>`"
                )
    return problems


def check_no_pub_static() -> list[str]:
    problems = []
    declaration = re.compile(r"^\s*pub(?:\([a-z]+\))?\s+static\s+(?:mut\s+)?([A-Z][A-Z0-9_]*)")
    for path in rust_files():
        for number, line in non_test_lines(path):
            match = declaration.match(line)
            if match and not ALLOW.search(line):
                problems.append(
                    f"{path.relative_to(ROOT)}:{number}: `pub static {match.group(1)}`; keep the static private "
                    "and expose functions (ARCHITECTURE.md#global-state, \"Reach a registry only through its module\")"
                )
    return problems


def check_file_size() -> list[str]:
    problems = []
    for path in rust_files():
        count = len(path.read_text(encoding="utf8").splitlines())
        if count > MAX_FILE_LINES:
            problems.append(f"{path.relative_to(ROOT)}: {count} lines (limit {MAX_FILE_LINES}); split it by responsibility")
    return problems


def check_test_presence() -> list[str]:
    problems, seen = [], set()
    for path in rust_files():
        relative = path.relative_to(ROOT).as_posix()
        if crate_of(path) not in LOGIC_CRATES:
            continue
        text = path.read_text(encoding="utf8")
        if len(text.splitlines()) <= TEST_PRESENCE_MIN_LINES:
            continue
        tested = "#[test]" in text
        if relative in UNTESTED_BASELINE:
            seen.add(relative)
            if tested:
                problems.append(f"{relative} now has tests: remove it from UNTESTED_BASELINE in build-aux/check-contracts.py")
        elif not tested:
            problems.append(f"{relative}: more than {TEST_PRESENCE_MIN_LINES} lines of logic and no #[test]; add tests for its behavior")
    for stale in sorted(UNTESTED_BASELINE - seen):
        problems.append(f"{stale} is in UNTESTED_BASELINE but is missing or short; remove the entry")
    return problems


def check_state_enums() -> list[str]:
    doc = (ROOT / "docs/STATE_MACHINES.md").read_text(encoding="utf8")
    sources = {path: path.read_text(encoding="utf8") for path in rust_files()}
    problems = []
    for name in STATE_ENUMS:
        body = None
        for text in sources.values():
            match = re.search(rf"^pub enum {name}\s*\{{\n(.*?)^\}}", text, re.M | re.S)
            if match:
                body = match.group(1)
                break
        if body is None:
            problems.append(f"enum {name} is listed in STATE_MACHINES.md checks but not found (renamed? update STATE_ENUMS)")
            continue
        for variant in re.findall(r"^    ([A-Z]\w*)\b", body, re.M):
            if not re.search(rf"`(?:{name}::)?{variant}`", doc):
                problems.append(f"{name}::{variant} is not described in docs/STATE_MACHINES.md (add it in backticks)")
    return problems


def check_no_unwrap() -> list[str]:
    problems = []
    for path in rust_files():
        for number, line in non_test_lines(path):
            code = line.split("//", 1)[0]
            if ".unwrap()" in code and not ALLOW.search(line):
                problems.append(
                    f"{path.relative_to(ROOT)}:{number}: `.unwrap()` outside tests; return the "
                    "error, or use expect(\"<invariant>\") if it is unreachable"
                )
    return problems


CHECKS = {
    "i18n-parity": check_i18n_parity,
    "i18n-used": check_i18n_used,
    "global-state": check_global_state,
    "crate-deps": check_crate_deps,
    "game-catalog": check_game_catalog,
    "vendor-neutral": check_vendor_neutral,
    "doc-links": check_doc_links,
    "gtk-free": check_gtk_free,
    "workspace-deps": check_workspace_deps,
    "no-debug-output": check_no_debug_output,
    "allow-attrs": check_allow_attrs,
    "no-pub-static": check_no_pub_static,
    "file-size": check_file_size,
    "test-presence": check_test_presence,
    "state-enums": check_state_enums,
    "no-unwrap": check_no_unwrap,
}


def main() -> int:
    failed = 0
    for name, check in CHECKS.items():
        problems = check()
        print(f"{'FAIL' if problems else 'ok  '} {name}")
        for problem in problems:
            print(f"     {problem}")
        failed += bool(problems)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
