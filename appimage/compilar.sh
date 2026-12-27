#!/usr/bin/env bash
# Empaqueta target/release/atk-r6 como AtkR6-x86_64.AppImage.
# Con "--solo-appdir" prepara la carpeta sin descargar las herramientas.
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")/.."
id=io.github.PixiPNJ.AtkR6
dir=target/appimage/AppDir
[ -x target/release/atk-r6 ] || { echo "Falta el programa. Compílalo con: cargo build --release"; exit 1; }

rm -rf target/appimage/AppDir
install -Dm755 target/release/atk-r6 "$dir/usr/bin/atk-r6"
install -Dm644 "datos/$id.desktop" -t "$dir/usr/share/applications"
install -Dm644 "datos/$id.metainfo.xml" -t "$dir/usr/share/metainfo"
install -Dm644 "datos/$id.svg" -t "$dir/usr/share/icons/hicolor/scalable/apps"
install -Dm644 LICENSE -t "$dir/usr/share/licenses/$id"
ln -s usr/bin/atk-r6 "$dir/AppRun"
ln -s "usr/share/applications/$id.desktop" "$dir/$id.desktop"
ln -s "usr/share/icons/hicolor/scalable/apps/$id.svg" "$dir/$id.svg"
ln -s "$id.svg" "$dir/.DirIcon"
if [ "${1:-}" = --solo-appdir ]; then exit; fi

# Versiones fijas y verificadas, para que el resultado no cambie sin avisar.
bajar() { # url sha256 destino
    [ -f "$3" ] || curl -fsSL "$1" -o "$3"
    echo "$2  $3" | sha256sum -c --quiet
}
github=https://github.com/AppImage
bajar "$github/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage" \
    ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0 target/appimage/appimagetool
bajar "$github/type2-runtime/releases/download/20251108/runtime-x86_64" \
    2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d target/appimage/runtime
chmod +x target/appimage/appimagetool
ARCH=x86_64 target/appimage/appimagetool --appimage-extract-and-run \
    --runtime-file target/appimage/runtime "$dir" AtkR6-x86_64.AppImage
