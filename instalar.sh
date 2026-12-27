#!/usr/bin/env bash
# Instala la app (sin Flatpak) para tu usuario y, con sudo, el permiso del mouse.
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"
command -v sudo >/dev/null || { echo "Aquí no hay sudo: usa la terminal de tu sistema."; exit 1; }

id=io.github.PixiPNJ.AtkR6
prog=atk-r6
[ -x "$prog" ] || prog=target/release/atk-r6
[ -x "$prog" ] || { echo "Falta el programa. Compílalo con: cargo build --release"; exit 1; }
"./$prog" --help >/dev/null || { echo "El programa no arranca en este sistema; no cambié nada."; exit 1; }

datos="$HOME/.local/share"
install -Dm755 "$prog" "$HOME/.local/bin/atk-r6"
install -Dm644 "datos/$id.svg" "$datos/icons/hicolor/scalable/apps/$id.svg"
mkdir -p "$datos/applications"
sed "s|^Exec=atk-r6|Exec=\"$HOME/.local/bin/atk-r6\"|" "datos/$id.desktop" > "$datos/applications/$id.desktop"
rm -f "$datos/applications/atk-r6.desktop" # nombre usado por versiones anteriores

# Refrescar iconos y menú; si algo falla, solo tardarán más en verse.
iconos="$datos/icons/hicolor"
touch "$iconos"
if [ -f "$iconos/icon-theme.cache" ] && command -v gtk-update-icon-cache >/dev/null; then
    gtk-update-icon-cache -qtf "$iconos" || true
fi
if command -v kbuildsycoca6 >/dev/null; then kbuildsycoca6 >/dev/null 2>&1 || true; fi

regla=/etc/udev/rules.d/60-atk-r6.rules
if cmp -s datos/60-atk-r6.rules "$regla"; then
    echo "Listo. Abre AtkR6 en el menú."
else
    echo "Instalando la regla udev (pide tu contraseña)..."
    sudo install -Dm644 datos/60-atk-r6.rules "$regla"
    sudo udevadm control --reload
    sudo udevadm trigger --subsystem-match=hidraw --action=add
    echo "Listo. Reconecta el mouse y abre AtkR6 en el menú."
fi
