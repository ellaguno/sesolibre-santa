#!/usr/bin/env bash
# Prepara las muestras de instrumentos que se incrustan en el ejecutable:
# mono, 48 kHz, 8 s como mucho, Ogg Vorbis. Uso: tools/muestras.sh [carpeta de proyectos]
set -euo pipefail
raiz="${1:-..}"
sonidos="$raiz/sesolibre-sonidos/assets/audio"
musica="$raiz/sesolibre-music/assets/audio"
dest="$(dirname "$0")/../assets/audio"
uno() { # origen destino
  mkdir -p "$(dirname "$2")"
  ffmpeg -y -loglevel error -i "$1" -ac 1 -ar 48000 -t 8 -af "afade=t=out:st=7:d=1" -c:a libvorbis -q:a 4 "$2"
}
for inst in harp vibes tubular_bells cello_sus viola_sus violin_sus flute_sus horn_sus; do
  for f in "$sonidos/instruments/$inst"/*.ogg; do uno "$f" "$dest/$inst/$(basename "$f")"; done
done
for f in "$musica/instruments/cello_pizz"/*; do uno "$f" "$dest/cello_pizz/$(basename "${f%.*}").ogg"; done
uno "$sonidos/events/windchimes/1.ogg" "$dest/windchimes/60.ogg"
# Tabla para include_bytes!
{
  echo "// Generado por tools/muestras.sh: (instrumento, nota MIDI, datos Ogg)."
  echo "pub const FILES: &[(&str, u8, &[u8])] = &["
  for f in $(cd "$dest" && ls */*.ogg | sort -t/ -k1,1 -k2,2n); do
    echo "    (\"$(dirname "$f")\", $(basename "$f" .ogg), include_bytes!(\"../../assets/audio/$f\")),"
  done
  echo "];"
} > "$(dirname "$0")/../src/audio/files.rs"
