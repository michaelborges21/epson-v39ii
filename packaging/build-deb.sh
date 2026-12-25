#!/bin/sh
# Gera o pacote .deb em target/debian. Não pede sudo.
# Exige: cargo install cargo-deb --locked && sudo apt install dpkg-dev
set -eu

cd "$(dirname -- "$0")/.."

if ! cargo deb --version >/dev/null 2>&1; then
    echo "erro: falta o cargo-deb. Rode antes: cargo install cargo-deb --locked" >&2
    exit 1
fi

root=$(pwd -P)
cargo_home=${CARGO_HOME:-$HOME/.cargo}
sysroot=$(rustc --print sysroot)

# O Rust grava nos programas o caminho dos arquivos compilados, para as
# mensagens de erro. Troca as pastas deste computador por nomes neutros.
# Quando dois caminhos combinam, vale o último.
sep=$(printf '\037')
CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=/build"
CARGO_ENCODED_RUSTFLAGS="$CARGO_ENCODED_RUSTFLAGS$sep--remap-path-prefix=$sysroot=/rust"
CARGO_ENCODED_RUSTFLAGS="$CARGO_ENCODED_RUSTFLAGS$sep--remap-path-prefix=$cargo_home=/cargo"
CARGO_ENCODED_RUSTFLAGS="$CARGO_ENCODED_RUSTFLAGS$sep--remap-path-prefix=$root=/epson-v39ii"
export CARGO_ENCODED_RUSTFLAGS

# O pacote leva programas de três crates, então compila tudo antes.
cargo build --release --locked --workspace
deb=$(cargo deb --package v39ii-gui --no-build --locked --no-dbgsym --strip | tail -n 1)

# Confere o pacote pronto e o apaga se sobrar algum caminho deste computador.
files=$(mktemp -d)
trap 'rm -rf "$files"' EXIT
dpkg-deb -R "$deb" "$files"
for path in "$HOME/" "$cargo_home" "$sysroot" "$root" /home/; do
    status=0
    grep -raFl -e "$path" "$files" >&2 || status=$?
    if [ "$status" -ne 1 ]; then
        rm -f "$deb"
        echo "erro: os arquivos acima contêm o caminho $path. Pacote apagado." >&2
        exit 1
    fi
done

echo "Pacote sem caminhos deste computador:"
echo "$deb"
