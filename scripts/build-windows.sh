#!/bin/sh
set -eu

target=x86_64-pc-windows-msvc
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

cargo xwin build --release --target "$target" -p bms-desktop

echo
echo "ready:"
ls -lh "target/$target/release/bms-desktop.exe"
