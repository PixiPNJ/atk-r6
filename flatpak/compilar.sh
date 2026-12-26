#!/usr/bin/env bash
# Compila e instala el Flatpak para tu usuario y crea AtkR6.flatpak.
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"
id=io.github.PixiPNJ.AtkR6
flathub=https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak remote-add --user --if-not-exists flathub "$flathub"
flatpak install --user -y --noninteractive flathub org.flatpak.Builder
flatpak run org.flatpak.Builder --user --install --install-deps-from=flathub --force-clean \
    --repo=repo construccion "$id.yml"
flatpak build-bundle repo ../AtkR6.flatpak "$id" --runtime-repo="$flathub"
echo "Listo: AtkR6.flatpak"
