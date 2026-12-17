#!/usr/bin/env bash
# Prepara en esta computadora lo que pide la Mac App Store. Lo corre la
# persona dueña de la cuenta de Apple; nada secreto se muestra ni queda en el
# repositorio: todo vive en ~/apple-trineo.
#   certificados.sh solicitud   crea la llave y la solicitud (CSR)
#   certificados.sh guardar     junta los certificados y el perfil que se
#                               bajaron de Apple a ~/apple-trineo y los guarda
#                               como secretos del repositorio en GitHub
set -euo pipefail
umask 077
d=$HOME/apple-trineo; repo=ellaguno/sesolibre-santa
mkdir -p "$d"; cd "$d"
case "${1:-}" in
  solicitud)
    [ -e llave.pem ] || openssl genrsa -out llave.pem 2048 2>/dev/null
    openssl req -new -key llave.pem -subj "/CN=Trineo Nocturno/C=MX" -out solicitud.certSigningRequest
    echo "Listo: sube $d/solicitud.certSigningRequest a Apple, para los dos certificados." ;;
  guardar)
    shopt -s nullglob
    perfiles=(*.provisionprofile); cers=(*.cer)
    [ ${#cers[@]} = 2 ] || { echo "En $d debe haber 2 certificados .cer y hay ${#cers[@]}"; exit 1; }
    [ ${#perfiles[@]} = 1 ] || { echo "En $d debe haber 1 archivo .provisionprofile y hay ${#perfiles[@]}"; exit 1; }
    mia=$(openssl rsa -in llave.pem -pubout 2>/dev/null); nombres=; : > certs.pem
    for c in "${cers[@]}"; do
      openssl x509 -inform DER -in "$c" >> certs.pem
      [ "$(openssl x509 -inform DER -in "$c" -noout -pubkey)" = "$mia" ] || { echo "$c no salió de esta solicitud"; exit 1; }
      nombres+="$(openssl x509 -inform DER -in "$c" -noout -subject)"$'\n'
    done
    grep -q 'Apple Distribution' <<< "$nombres" || { echo "Falta el certificado «Apple Distribution»"; exit 1; }
    grep -q 'Installer' <<< "$nombres" || { echo "Falta el certificado «Mac Installer Distribution»"; exit 1; }
    clave=$(openssl rand -hex 24)
    viejo=; openssl pkcs12 -help 2>&1 | grep -q -- -legacy && viejo=-legacy
    CLAVE=$clave openssl pkcs12 -export $viejo -inkey llave.pem -in certs.pem -out firma.p12 -passout env:CLAVE
    base64 < firma.p12 | gh secret set APPLE_STORE_P12 --repo $repo
    printf %s "$clave" | gh secret set APPLE_STORE_PASSWORD --repo $repo
    base64 < "${perfiles[0]}" | gh secret set APPLE_STORE_PROFILE --repo $repo
    rm firma.p12 certs.pem
    echo "Listo: los tres secretos APPLE_STORE_* quedaron en GitHub." ;;
  *) sed -n '2,10s/^# \{0,1\}//p' "$0"; exit 1 ;;
esac
