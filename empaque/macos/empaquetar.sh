#!/usr/bin/env bash
# Arma la aplicación y el DMG. Uso: empaquetar.sh BINARIO VERSION SALIDA.dmg
# Con FIRMA (identidad «Developer ID Application») la firma para distribuir;
# sin ella usa una firma local que macOS no reconoce.
set -euo pipefail
bin=$1 version=$2 dmg=$3
aqui=$(cd "$(dirname "$0")" && pwd); raiz=$aqui/../..
tmp=$(mktemp -d); app="$tmp/dmg/Trineo Nocturno.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$tmp/icono.iconset"
cp "$bin" "$app/Contents/MacOS/trineo"
sed "s/@VERSION@/$version/g" "$aqui/Info.plist" > "$app/Contents/Info.plist"
cp "$raiz/LICENSE" "$raiz/assets/audio/CREDITOS.md" "$app/Contents/Resources/"
for s in 16 32 128 256 512; do
  sips -z $s $s "$raiz/empaque/icono.png" --out "$tmp/icono.iconset/icon_${s}x${s}.png" >/dev/null
  sips -z $((s*2)) $((s*2)) "$raiz/empaque/icono.png" --out "$tmp/icono.iconset/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$tmp/icono.iconset" -o "$app/Contents/Resources/icono.icns"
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
