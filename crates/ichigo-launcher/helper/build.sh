#!/bin/sh
# Rebuilds ichigo-ticket.exe from ticket.c. Needs mingw-w64 (x86_64-w64-mingw32-gcc).
# The binary is committed because the Flatpak build has no Windows cross-compiler; commit both
# files together. The same compiler version produces the same bytes (no timestamp is stored).
set -eu
cd "$(dirname "$0")"
"${CC:-x86_64-w64-mingw32-gcc}" -Os -s -Wall -Wextra -Werror \
    -ffreestanding -fno-builtin -fno-tree-loop-distribute-patterns \
    -fno-asynchronous-unwind-tables -fno-ident -mno-stack-arg-probe \
    -nostdlib -mwindows -Wl,-e,entry -Wl,--no-insert-timestamp \
    -o ichigo-ticket.exe ticket.c -lkernel32
