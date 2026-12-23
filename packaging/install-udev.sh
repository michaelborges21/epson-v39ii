#!/bin/sh
# Instala a regra udev do V39 II. Pede sudo só para copiar e recarregar.
set -eu

rule=65-epson-v39ii.rules
source_dir=$(CDPATH='' cd -- "$(dirname -- "$0")/udev" && pwd)

sudo install -m 0644 "$source_dir/$rule" "/etc/udev/rules.d/$rule"
sudo udevadm control --reload
sudo udevadm trigger --action=change --subsystem-match=usb \
    --attr-match=idVendor=04b8 --attr-match=idProduct=013f
sudo udevadm settle

echo "Regra instalada em /etc/udev/rules.d/$rule"
echo "Se o acesso ainda falhar, reconecte o cabo do scanner."
