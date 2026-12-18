# Trineo nocturno

*[English below](#night-sleigh)*

Un vuelo de Nochebuena en el trineo de Santa, en primera persona, sobre ciudades
y montañas reales. Todo está programado: el motor gráfico, los renos, la música y
las ciudades se generan en el momento, sin motores de juego. La única excepción es la
figura de Santa de las vistas exteriores, los elfos y el alien, imágenes hechas con IA generativa.

| | |
|---|---|
| ![La aldea de Santa en el Polo Norte, con el menú](docs/capturas/aldea.jpg) | ![París de noche desde el trineo](docs/capturas/paris.jpg) |
| ![El trineo y los renos sobre la Luna](docs/capturas/luna.jpg) | ![Santa y los renos sobre los Alpes nevados](docs/capturas/alpes.jpg) |

- Arranca en la aldea de Santa en el Polo Norte, con elfos, taller y auroras, y un menú
  para elegir qué hacer y a dónde ir.
- Cielo con las estrellas y la luna en su posición real para la fecha y el lugar.
- Relieve, calles y edificios del mundo entero, a partir de mapas abiertos.
- Se puede subir al espacio, ver la Tierra completa, llegar a la Luna y posarse entre
  sus cráteres, todo sin cortes; al volver, la Tierra crece desde un punto azul.
- En la Luna hay cúpulas verdes muy dispersas que también esperan regalos, y de vez en
  cuando pasa un ovni: allá, en el camino y sobre algún pueblo.
- Casas y edificios de ocho estilos, con cortinas, persianas, balcones, escaparates y
  habitaciones que se ven por dentro.
- Tráfico, semáforos, luces navideñas y regalos que entran solos
  por las chimeneas.
- Piloto automático que reparte, vuela rasante, sube sobre las nubes, aterriza y viaja
  al siguiente pueblo; o vuelo manual.
- Tablero de nogal y latón en el trineo: brújula grande, velocímetro, altímetros,
  contador de regalos, letreros de foquitos y una palanca de velocidad.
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
hay botones de ayuda, vista, pantalla completa y aterrizar.

| Tecla | Acción |
|---|---|
| `P` | piloto automático sí / no |
| `N` | siguiente rutina del piloto |
| `M` | destinos: pueblos cercanos y ciudades del mundo (flechas y `Enter`, o clic) |
| `B` | música sí / no |
| `A` `D` o `←` `→` | girar |
| `W` `S` o `↑` `↓` | picar / subir |
| `R` `F` | acelerar / frenar: cuanto más alto, más corre, casi sin límite |
| `L` | aterrizar aquí mismo; en tierra, despegar |
| `Shift` | turbo |
| `V` | cambiar de vista (el tablero solo se lee desde el asiento) |
| `H` | ayuda y datos en pantalla |
| `F11` | pantalla completa (también al maximizar la ventana) |
| `Esc` | menú: continuar, destinos, viaje a la Luna, idioma, música, salir |

La palanca a la derecha del tablero se arrastra con el mouse: arriba corre más, abajo
frena, y hasta el fondo («Alto») el trineo se posa. En tierra, subirla lo hace despegar.

También se juega con un control de Xbox, PlayStation o genérico; se puede conectar en
cualquier momento. La vibración se enciende en el menú; viene apagada porque hay controles que se
desconectan con ella.

| Control (Xbox / PlayStation) | Acción |
|---|---|
| palanca izquierda | girar, subir (jalar) y bajar (empujar); se invierte en el menú |
| palanca derecha | mirar alrededor |
| gatillo derecho / izquierdo | acelerar / frenar |
| `A` / cruz | aterrizar o despegar; aceptar en los menús |
| `B` / círculo | regresar en los menús |
| `X` / cuadrado | piloto automático sí / no |
| `Y` / triángulo | cambiar de vista |
| `LB` / `L1` | turbo |
| `RB` / `R1` | siguiente rutina del piloto |
| cruceta | recorrer menús; en vuelo, arriba destinos y abajo música |
| `Start` / `Options` | menú principal |
| `Select` / `Create` | ayuda y datos en pantalla |

Se puede tocar el suelo o un tejado a cualquier velocidad: el trineo se posa ahí. Si choca
contra un edificio se detiene y baja a la calle. Para despegar basta `L` o `S`.

Para ir a la Luna, elija *Viaje a la Luna* en el menú o apúntele y acelere con `R`. Para
volver, elija *Viaje a la Tierra*, suba desde ella o elija un destino.

Los textos salen en español o en inglés según el idioma del sistema; se cambia en el menú
o con `--lang es` / `--lang en`.

## Opciones

`trineo --help` las lista todas. Algunas:

```bash
trineo --goto Praga      # también polo y luna
trineo --utc 2026-12-24T23:00 --lat 19.43 --lon -99.13
trineo --quality baja
trineo --video vuelo.mp4 --seconds 60 --size 1920x1080   # necesita ffmpeg
```

Los videos salen sin letrero; al publicarlos, acredite el mapa
(«© colaboradores de OpenStreetMap») o añada `--hud`, que lo muestra.

## Night Sleigh

A first-person Christmas Eve flight in Santa's sleigh over real cities and mountains, with
its own renderer. It starts at Santa's village at the North Pole; from the menu you can start
delivering, pick a destination or fly to the Moon. The game follows your system language
(`--lang en` forces English). Keys: arrows or `WASD` fly, `R`/`F` speed, `L` land or take off,
`P` autopilot, `M` destinations, `V` view, `H` help, `F11` full screen, `Esc` menu. Xbox, PlayStation
and generic controllers work too. Builds for
Windows, macOS and Linux are under **Releases**.

![Paris by night from the sleigh](docs/capturas/paris.jpg)

## Compilar

Con [Rust](https://rustup.rs) estable; en Linux, además, `libasound2-dev`, `libudev-dev`
y `pkg-config`.

```bash
cargo run --release
```

## Créditos y licencias

El código se publica con licencia [Apache 2.0](LICENSE).

- **Idea, dirección y pruebas**: [Eduardo Llaguno](https://www.linkedin.com/in/eduardollaguno/),
  para [SesoLibre](https://SesoLibre.com) e [Iurefficient](https://Iurefficient.com).
- **Programación**: Claude, de Anthropic.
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
- **Tipografía**: [Fontdiner Swanky](https://fonts.google.com/specimen/Fontdiner+Swanky), Font
  Diner, Apache 2.0 ([licencia](assets/FontdinerSwanky-LICENCIA.txt)).
- **Figuras de Santa, los elfos y el alien**: imágenes aportadas por el autor, generadas con Gemini.
- **Villancicos**: de dominio público, con arreglos propios.
