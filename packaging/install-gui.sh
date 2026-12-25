#!/bin/sh
# Põe a interface gráfica no menu de aplicativos, só para o seu usuário.
# Compile antes com: cargo build --release
# Não pede sudo. Para desfazer: uninstall-gui.sh
set -eu

root=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
program="$root/target/release/v39ii-gui"
bin="$HOME/.local/bin/v39ii-gui"
applications="${XDG_DATA_HOME:-$HOME/.local/share}/applications"

if [ ! -f "$program" ]; then
    echo "erro: $program não existe. Rode antes: cargo build --release" >&2
    exit 1
fi

install -D -m 0755 "$program" "$bin"
mkdir -p "$applications"
sed "s|^Exec=.*|Exec=\"$bin\"|" "$root/packaging/desktop/v39ii-gui.desktop" \
    > "$applications/v39ii-gui.desktop"

echo "Pronto. Procure por \"Epson V39 II\" nos aplicativos."
