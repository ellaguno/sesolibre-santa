# Trineo nocturno

Un vuelo de Nochebuena en el trineo de Santa, en primera persona, sobre ciudades
y montañas reales. Todo está programado: el motor gráfico, los renos, la música y
las ciudades se generan en el momento, sin motores de juego. La única excepción es la
figura de Santa de la vista lateral, una imagen hecha con IA generativa.

- Cielo con las estrellas y la luna en su posición real para la fecha y el lugar.
- Relieve, calles y edificios del mundo entero, a partir de mapas abiertos.
- Tráfico, semáforos, ventanas encendidas, luces navideñas y regalos que entran solos
  por las chimeneas.
- Piloto automático que reparte, vuela rasante, sube sobre las nubes, aterriza y viaja
  al siguiente pueblo; o vuelo manual.
- Tablero de nogal y latón en el trineo: brújula grande, velocímetro, altímetros,
  contador de regalos y letreros de foquitos.
- Nieve solo donde la hay en esa época: depende del clima medio del mes y la altitud.
- Seis villancicos tocados por un sintetizador propio.

## Descargar

Los ejecutables para Windows, macOS y Linux se compilan en la pestaña **Actions**
(flujo *Ejecutables*) y, cuando hay una versión publicada, están en **Releases**.

- **Windows**: descomprimir y abrir `trineo.exe`. SmartScreen puede avisar porque el
  programa no está firmado.
- **macOS**: abrir el `.dmg` y arrastrar la aplicación a *Aplicaciones*. Mientras no
  esté notarizada, macOS pide autorizarla en *Ajustes → Privacidad y seguridad*.
- **Linux**: `./trineo`. Necesita controladores Vulkan y ALSA.

Hace falta una tarjeta gráfica con Vulkan, Metal o DirectX 12. Se desarrolló en una
Quadro P1000 de 4 GB. La primera vez en cada zona se bajan los mapas; luego quedan
guardados. Sin internet funciona con relieve inventado y sin poblaciones.

## Teclas

| Mouse | Acción |
|---|---|
| arrastrar con el botón izquierdo | dirigir: a los lados gira, arriba sube, abajo baja |
| `C` | el mouse dirige sin apretar botones, desde el centro de la ventana |
| rueda | acelerar / frenar |
| botón derecho | mirar alrededor |
| botón central | cambiar de vista |

Casi todo se maneja también con clics en el tablero del trineo: el letrero del lugar o
la brújula abren los destinos, el letrero de la derecha pasa a la siguiente rutina, los
foquitos prenden y apagan el piloto y la música, el velocímetro fija la velocidad, y
hay botones de ayuda, vista y pantalla completa.

| Tecla | Acción |
|---|---|
| `P` | piloto automático sí / no |
| `N` | siguiente rutina del piloto |
| `M` | destinos: pueblos cercanos y ciudades del mundo (flechas y `Enter`, o clic) |
| `B` | música sí / no |
| `A` `D` o `←` `→` | girar |
| `W` `S` o `↑` `↓` | picar / subir |
| `R` `F` | acelerar / frenar |
| `Shift` | turbo |
| `V` | cambiar de vista (el tablero solo se lee desde el asiento) |
| `H` | ayuda y datos en pantalla |
| `F11` | pantalla completa (también al maximizar la ventana) |
| `Esc` | salir |

Para aterrizar, baje despacio hasta la nieve; para despegar, acelere con `R` y tire con `S`.

## Opciones

`trineo --help` las lista todas. Algunas:

```bash
trineo --goto Praga
trineo --utc 2026-12-24T23:00 --lat 19.43 --lon -99.13
trineo --quality baja
trineo --video vuelo.mp4 --seconds 60 --size 1920x1080   # necesita ffmpeg
```

Los videos salen sin letrero; al publicarlos, acredite el mapa
(«© colaboradores de OpenStreetMap») o añada `--hud`, que lo muestra.

## Compilar

Con [Rust](https://rustup.rs) estable; en Linux, además, `libasound2-dev` y `pkg-config`.

```bash
cargo run --release
```

## Créditos y licencias

El código se publica con licencia [Apache 2.0](LICENSE).

- **Mapas**: © colaboradores de [OpenStreetMap](https://www.openstreetmap.org/copyright)
  (ODbL), servidos por [OpenFreeMap](https://openfreemap.org) con el esquema
  © [OpenMapTiles](https://openmaptiles.org).
- **Relieve**: [Terrain Tiles](https://registry.opendata.aws/terrain-tiles/) en AWS;
  [fuentes y atribución](https://github.com/tilezen/joerd/blob/master/docs/attribution.md).
- **Clima**: NCEP/NCAR Reanalysis 1, medias 1991–2020, NOAA Physical Sciences Laboratory.
- **Estrellas**: Yale Bright Star Catalog, 5.ª edición.
- **Luna**: CGI Moon Kit, NASA Scientific Visualization Studio.
- **Muestras de instrumentos**: VSCO 2 Community Edition, Versilian Studios
  ([detalle](assets/audio/CREDITOS.md)).
- **Figura de Santa**: imagen aportada por el autor, generada con Gemini.
- **Villancicos**: de dominio público, con arreglos propios.
