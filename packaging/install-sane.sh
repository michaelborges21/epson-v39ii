#!/bin/sh
# Instala o backend SANE do V39 II. Compile antes com: cargo build --release
# Pede sudo só para copiar dois arquivos. Para desfazer: uninstall-sane.sh
set -eu

root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
library="$root/target/release/libsane_v39ii.so"
sane_dir="/usr/lib/$(uname -m)-linux-gnu/sane"

if [ ! -f "$library" ]; then
    echo "erro: $library não existe. Rode antes: cargo build --release" >&2
    exit 1
fi
if [ ! -d "$sane_dir" ] || [ ! -d /etc/sane.d/dll.d ]; then
    echo "erro: o SANE não está instalado. Rode antes: sudo apt install sane-utils" >&2
    exit 1
fi

sudo install -m 0644 "$library" "$sane_dir/libsane-v39ii.so.1"
sudo install -m 0644 "$root/packaging/sane/dll.d/v39ii" /etc/sane.d/dll.d/v39ii

echo "Backend instalado. Confira com: scanimage -L"
