#!/usr/bin/env bash
# One entry point for "does my change hold?": runs every check this machine can run and says
# plainly which ones it could not, so a report never claims more than was verified.
#
#   build-aux/check.sh            run what is possible; exit 1 only if a check that ran failed
#   build-aux/check.sh --strict   also exit 1 if anything had to be skipped (what CI wants)
#
# Tiers (each is listed as RAN / SKIPPED with the reason in the summary):
#   rules      python3 only        check-contracts.py, check-icons.py, check-version.py
#   parity     PyYAML              build-aux/flatpark/parity.py check
#   packaging  zstd, jq, bsdtar    build-aux/test-packaging.py (also needs PyYAML)
#   format     rustfmt             cargo fmt --check
#   core-tests cargo + glib dev    tests of the crates that do not need GTK
#   full       cargo + GTK stack   build, test and clippy of the whole workspace (what CI runs)
set -u
cd "$(dirname "$0")/.."
strict=0
[ "${1:-}" = "--strict" ] && strict=1

ran=(); skipped=(); failed=()

run() { # run <name> <command...>
    local name=$1; shift
    echo "== $name"
    if "$@"; then ran+=("$name"); else ran+=("$name"); failed+=("$name"); fi
}
skip() { echo "== $1 (skipped: $2)"; skipped+=("$1: $2"); }

# --- rules -----------------------------------------------------------------------------------
version=$(sed -n "s/.*version: '\([0-9][^']*\)'.*/\1/p" meson.build | head -n1)
run "contracts" python3 -I build-aux/check-contracts.py .
run "icons" python3 build-aux/check-icons.py .
run "version" python3 build-aux/check-version.py "$version" Cargo.toml data/io.github.FragolaTeam.Ichigo.metainfo.xml.in

# --- Flatpak parity ----------------------------------------------------------------------------
yaml=0
python3 -I -c 'import yaml' 2>/dev/null && yaml=1
if [ "$yaml" = 1 ]; then
    run "parity" python3 -I build-aux/flatpark/parity.py check
else
    skip "parity" "PyYAML is not installed"
fi

# --- packaging scripts ------------------------------------------------------------------------
if [ "$yaml" = 1 ] && command -v zstd >/dev/null 2>&1 && command -v jq >/dev/null 2>&1 && command -v bsdtar >/dev/null 2>&1; then
    run "packaging" build-aux/test-packaging.py
else
    skip "packaging" "zstd, jq, bsdtar or PyYAML is not installed"
fi

# --- format (rustfmt needs src/config.rs to exist; Meson generates it) -------------------------
made_config=0
if [ ! -f src/config.rs ]; then
    printf 'pub static VERSION: &str = "0.0.0";\npub static PKGDATADIR: &str = "/usr/share";\n' > src/config.rs
    made_config=1
fi
trap '[ "$made_config" = 1 ] && rm -f src/config.rs' EXIT
if command -v cargo >/dev/null 2>&1 && cargo fmt --version >/dev/null 2>&1; then
    run "format" cargo fmt --all -- --check
else
    skip "format" "rustfmt is not installed"
fi

# --- cargo tiers -------------------------------------------------------------------------------
if ! command -v cargo >/dev/null 2>&1; then
    skip "core-tests" "cargo is not installed"
    skip "full" "cargo is not installed"
elif ! { cargo metadata --offline --locked --format-version 1 >/dev/null 2>&1 \
        || timeout 20 cargo metadata --locked --format-version 1 >/dev/null 2>&1; }; then
    skip "core-tests" "cargo cannot resolve the dependencies (no network and no vendored crates)"
    skip "full" "cargo cannot resolve the dependencies (no network and no vendored crates)"
else
    if pkg-config --exists glib-2.0 2>/dev/null; then
        run "core-tests" cargo test --locked -p ichigo-core -p ichigo-games -p ichigo-locale \
            -p ichigo-runners -p ichigo-downloads -p ichigo-launcher
    else
        skip "core-tests" "glib development files not found (pkg-config glib-2.0)"
    fi
    if pkg-config --exists gtk4 libadwaita-1 webkitgtk-6.0 2>/dev/null; then
        run "full" bash -c 'cargo build --workspace --locked &&
            cargo test --workspace --locked &&
            cargo clippy --workspace --all-targets --locked -- -D warnings'
    else
        skip "full" "GTK 4, libadwaita or WebKitGTK 6 development files not found"
    fi
fi

# --- summary -----------------------------------------------------------------------------------
echo
echo "RAN:     ${ran[*]:-none}"
echo "FAILED:  ${failed[*]:-none}"
if [ ${#skipped[@]} -gt 0 ]; then
    echo "SKIPPED (not verified):"
    printf '  - %s\n' "${skipped[@]}"
fi
[ ${#failed[@]} -gt 0 ] && exit 1
[ "$strict" = 1 ] && [ ${#skipped[@]} -gt 0 ] && exit 1
exit 0
