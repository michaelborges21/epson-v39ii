#!/bin/sh
# Gera o pacote .deb em target/debian. Não pede sudo.
# Exige: cargo install cargo-deb --locked && sudo apt install dpkg-dev
set -eu

cd "$(dirname -- "$0")/.."

if ! cargo deb --version >/dev/null 2>&1; then
    echo "erro: falta o cargo-deb. Rode antes: cargo install cargo-deb --locked" >&2
    exit 1
fi

# O pacote leva programas de três crates, então compila tudo antes.
cargo build --release --locked --workspace
cargo deb --package v39ii-gui --no-build --locked --no-dbgsym --strip
