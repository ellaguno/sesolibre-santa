#!/usr/bin/env bash
# Paquete para la Mac App Store. Uso: tienda.sh BINARIO VERSION COMPILACION CARPETA
# Deja en CARPETA la aplicación aislada (sandbox) y, si están FIRMA_APP
# («Apple Distribution»), FIRMA_PKG («Mac Installer Distribution») y PERFIL
# (archivo .provisionprofile), también el .pkg que se sube a Apple.
# Sin ellos la firma es local y solo sirve para probar el aislamiento.
set -euo pipefail
bin=$1 version=$2 compilacion=$3 carpeta=$4
aqui=$(cd "$(dirname "$0")" && pwd)
app="$carpeta/Trineo Nocturno.app"; permisos=$(mktemp)
mkdir -p "$carpeta"
"$aqui/app.sh" "$bin" "$version" "$app"
plutil -replace CFBundleVersion -string "$compilacion" "$app/Contents/Info.plist"
strip -x "$app/Contents/MacOS/trineo"
# Apple rechaza las funciones privadas: src/mac.rs define las de winit.
if nm -u "$app/Contents/MacOS/trineo" | grep -E '_(CGS|SLS)[A-Z]'; then
  echo "::error::El programa usa funciones privadas de macOS"; exit 1
fi
cp "$aqui/tienda.entitlements" "$permisos"
if [ -n "${PERFIL:-}" ]; then
  cp "$PERFIL" "$app/Contents/embedded.provisionprofile"
  security cms -D -i "$PERFIL" > "$permisos.perfil"
  for k in com.apple.application-identifier com.apple.developer.team-identifier; do
    v=$(/usr/libexec/PlistBuddy -c "Print :Entitlements:$k" "$permisos.perfil")
    /usr/libexec/PlistBuddy -c "Add :$k string $v" "$permisos"
  done
  id=$(plutil -extract CFBundleIdentifier raw "$app/Contents/Info.plist")
  case "$(/usr/libexec/PlistBuddy -c 'Print :com.apple.application-identifier' "$permisos")" in
    *".$id") ;;
    *) echo "::error::El perfil no es para $id"; exit 1 ;;
  esac
  xattr -cr "$app"
  codesign --force --timestamp --entitlements "$permisos" --sign "$FIRMA_APP" "$app"
  productbuild --component "$app" /Applications --sign "$FIRMA_PKG" "$carpeta/trineo-nocturno-mac-app-store.pkg"
  pkgutil --check-signature "$carpeta/trineo-nocturno-mac-app-store.pkg"
else
  codesign --force --entitlements "$permisos" --sign - "$app"
fi
codesign --verify --strict --verbose=2 "$app"
codesign -d --entitlements - "$app"
