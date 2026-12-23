#!/bin/sh
# Remove o que o install-sane.sh instalou. A regra udev continua instalada.
set -eu

sudo rm -f /etc/sane.d/dll.d/v39ii \
    "/usr/lib/$(uname -m)-linux-gnu/sane/libsane-v39ii.so.1"

echo "Backend removido."
