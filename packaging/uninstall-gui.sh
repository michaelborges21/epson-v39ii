#!/bin/sh
# Remove o que o install-gui.sh instalou.
set -eu

rm -f "$HOME/.local/bin/v39ii-gui" \
    "${XDG_DATA_HOME:-$HOME/.local/share}/applications/v39ii-gui.desktop"

echo "Interface gráfica removida."
