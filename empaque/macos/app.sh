#!/usr/bin/env bash
# Arma la aplicación sin firmar. Uso: app.sh BINARIO VERSION "RUTA/Nombre.app"
set -euo pipefail
bin=$1 version=$2 app=$3
aqui=$(cd "$(dirname "$0")" && pwd); raiz=$aqui/../..
tmp=$(mktemp -d)
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$tmp/icono.iconset"
cp "$bin" "$app/Contents/MacOS/trineo"
sed "s/@VERSION@/$version/g" "$aqui/Info.plist" > "$app/Contents/Info.plist"
cp "$raiz/LICENSE" "$raiz/assets/audio/CREDITOS.md" "$app/Contents/Resources/"
for s in 16 32 128 256 512; do
  sips -z $s $s "$raiz/empaque/icono.png" --out "$tmp/icono.iconset/icon_${s}x${s}.png" >/dev/null
  sips -z $((s*2)) $((s*2)) "$raiz/empaque/icono.png" --out "$tmp/icono.iconset/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$tmp/icono.iconset" -o "$app/Contents/Resources/icono.icns"
rm -r "$tmp"
