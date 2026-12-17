#!/usr/bin/env bash
# Arma la aplicación y el DMG. Uso: empaquetar.sh BINARIO VERSION SALIDA.dmg
# Con FIRMA (identidad «Developer ID Application») la firma para distribuir;
# sin ella usa una firma local que macOS no reconoce.
set -euo pipefail
bin=$1 version=$2 dmg=$3
aqui=$(cd "$(dirname "$0")" && pwd); raiz=$aqui/../..
tmp=$(mktemp -d); app="$tmp/dmg/Trineo Nocturno.app"
mkdir -p "$tmp/dmg"
"$aqui/app.sh" "$bin" "$version" "$app"
if [ -n "${FIRMA:-}" ]; then
  codesign --force --options runtime --timestamp --sign "$FIRMA" "$app"
else
  codesign --force --sign - "$app"
fi
codesign --verify --strict --verbose=2 "$app"
cp "$raiz/README.md" "$tmp/dmg/LEEME.md"
ln -s /Applications "$tmp/dmg/Applications"
# `hdiutil` falla a ratos con «Resource busy» en las máquinas de GitHub.
for intento in 1 2 3 4 5; do
  hdiutil create -volname "Trineo Nocturno" -srcfolder "$tmp/dmg" -format UDZO -ov "$dmg" && break
  [ "$intento" = 5 ] && exit 1
  sleep 10
done
if [ -n "${FIRMA:-}" ]; then codesign --force --timestamp --sign "$FIRMA" "$dmg"; fi
