# Night Sleigh

*[Español](README.es.md)* · Spanish title: *Trineo Nocturno*

A first-person Christmas Eve flight in Santa's sleigh over real cities and mountains.
The renderer, the music and the cities are programmed and generated on the spot, with no
game engine. The animals and the Three Kings are 3D models made with the help of generative
AI, and so are the images of Santa in the outside views, the elves and the alien.

| | |
|---|---|
| ![Santa's village at the North Pole, with the menu](docs/capturas/aldea-en.jpg) | ![Paris by night from the sleigh](docs/capturas/paris-en.jpg) |
| ![The sleigh and the reindeer on the Moon](docs/capturas/luna-en.jpg) | ![Santa and the reindeer over the snowy Alps](docs/capturas/alpes.jpg) |

- It starts at Santa's village at the North Pole, with elves, a workshop and auroras, and
  a menu to choose what to do and where to go.
- Reindeer or horses pull the sleigh, or you ride with the Three Kings: pick Melchior on his
  horse, Caspar on his dromedary or Balthazar on his elephant, and follow the star from the
  desert camp to Bethlehem.
- A sky with the stars and the Moon in their real position for the date and place.
- Terrain, streets and buildings of the whole world, from open maps.
- You can climb into space, see the whole Earth, reach the Moon and land among its
  craters, all without cuts; on the way back, the Earth grows from a blue dot.
- On the Moon there are widely scattered green domes that are also waiting for presents,
  and now and then a UFO goes by: there, on the way and over some town.
- Houses and buildings in eight styles, with curtains, blinds, balconies, shop windows
  and rooms you can see into.
- Traffic, traffic lights, Christmas lights and presents that drop down the chimneys by
  themselves.
- An autopilot that delivers, flies low, climbs above the clouds, lands and travels to
  the next town; or manual flight.
- A walnut and brass dashboard in the sleigh: a large compass, speedometer, altimeters,
  present counter, light-bulb signs and a speed lever.
- Snow only where there is some at that time of year: it depends on the month's average
  climate and the altitude.
- Six carols played by the game's own synthesizer.

## Download

The builds for Windows, macOS and Linux are under **Releases**; they are compiled in the
**Actions** tab (workflow *Ejecutables*).

- **Windows**: install it from the
  [Microsoft Store](https://apps.microsoft.com/detail/9N5298KRQP6J), or unzip the release
  and open `trineo.exe` (SmartScreen may warn you because that copy is not signed).
- **macOS**: open the `.dmg` and drag the app to *Applications*. It is signed and
  notarized by Apple.
- **Linux**: `./trineo`. It needs Vulkan drivers and ALSA.

You need a graphics card with Vulkan, Metal or DirectX 12. It was developed on a 4 GB
Quadro P1000. The first time in each area the maps are downloaded; after that they stay
saved. Without internet it works with made-up terrain and no towns.

## Controls

| Mouse | Action |
|---|---|
| drag with the left button | steer: sideways turns, up climbs, down descends |
| `C` | the mouse steers without pressing buttons, from the center of the window |
| wheel | speed up / slow down |
| right button | look around |
| middle button | change view |

Almost everything can also be done by clicking the sleigh's dashboard: the place sign or
the compass open the destinations, the sign on the right moves to the next routine, the
light bulbs switch the autopilot and the music on and off, the speedometer sets the
speed, and there are buttons for help, view, full screen and landing.

| Key | Action |
|---|---|
| `P` | autopilot on / off |
| `N` | next autopilot routine |
| `M` | destinations: nearby towns and cities of the world (arrows and `Enter`, or click) |
| `B` | music on / off |
| `A` `D` or `←` `→` | turn |
| `W` `S` or `↑` `↓` | dive / climb |
| `R` `F` | speed up / slow down: the higher you are, the faster it goes, almost without limit |
| `L` | land right here; on the ground, take off |
| `Shift` | boost |
| `V` | change view (the dashboard can only be read from the seat) |
| `H` | help and data on screen |
| `F11` | full screen (also when you maximize the window) |
| `Esc` | menu: continue, destinations, trip to the Moon, language, music, quit |

The lever to the right of the dashboard is dragged with the mouse: up goes faster, down
slows, and all the way down ("Stop") the sleigh lands. On the ground, raising it
takes off.

You can also play with an Xbox, PlayStation or generic controller; it can be plugged in
at any time. Vibration is switched on in the menu; it is off by default because some
controllers disconnect with it.

| Controller (Xbox / PlayStation) | Action |
|---|---|
| left stick | turn, climb (pull) and descend (push); can be inverted in the menu |
| right stick | look around |
| right / left trigger | speed up / slow down |
| `A` / cross | land or take off; accept in the menus |
| `B` / circle | go back in the menus |
| `X` / square | autopilot on / off |
| `Y` / triangle | change view |
| `LB` / `L1` | boost |
| `RB` / `R1` | next autopilot routine |
| D-pad | move through menus; in flight, up for destinations and down for music |
| `Start` / `Options` | main menu |
| `Select` / `Create` | help and data on screen |

You can touch the ground or a roof at any speed: the sleigh lands there. If it hits a
building it stops and drops to the street. To take off, press `L` or `S`.

To go to the Moon, choose *Fly to the Moon* in the menu, or point at it and speed up with
`R`. To come back, choose the trip to Earth in the menu, climb away from the Moon or pick
a destination.

The text is in Spanish or English depending on the system language; change it in the
menu or with `--lang es` / `--lang en`.

## Options

`trineo --help` lists them all (in Spanish). Some of them:

```bash
trineo --goto Praga      # also polo (the Pole) and luna (the Moon)
trineo --utc 2026-12-24T23:00 --lat 19.43 --lon -99.13
trineo --quality baja    # low quality
trineo --video vuelo.mp4 --seconds 60 --size 1920x1080   # needs ffmpeg
```

Videos come out without on-screen text; when you publish them, credit the map
("© OpenStreetMap contributors") or add `--hud`, which shows it.

## Building

With stable [Rust](https://rustup.rs); on Linux you also need `libasound2-dev`,
`libudev-dev` and `pkg-config`.

```bash
cargo run --release
```

## Support this project

☕ If you find this project useful, you can support it: [buy me a coffee](https://buymeacoffee.com/ellaguno).

## Credits and licenses

The code is released under the [Apache 2.0](LICENSE) license.

- **Idea, direction and testing**: [Eduardo Llaguno](https://www.linkedin.com/in/eduardollaguno/),
  for [SesoLibre](https://SesoLibre.com) and [Iurefficient](https://Iurefficient.com).
- **Programming**: Claude, by Anthropic.
- **Maps**: © [OpenStreetMap](https://www.openstreetmap.org/copyright) contributors
  (ODbL), served by [OpenFreeMap](https://openfreemap.org) with the
  © [OpenMapTiles](https://openmaptiles.org) schema.
- **Terrain**: [Terrain Tiles](https://registry.opendata.aws/terrain-tiles/) on AWS;
  [sources and attribution](https://github.com/tilezen/joerd/blob/master/docs/attribution.md).
- **Climate**: NCEP/NCAR Reanalysis 1, 1991–2020 means, NOAA Physical Sciences Laboratory.
- **Stars**: Yale Bright Star Catalog, 5th edition.
- **Moon**: CGI Moon Kit, NASA Scientific Visualization Studio.
- **Instrument samples**: VSCO 2 Community Edition, Versilian Studios
  ([details](assets/audio/CREDITOS.md)).
- **Typeface**: [Fontdiner Swanky](https://fonts.google.com/specimen/Fontdiner+Swanky), Font
  Diner, Apache 2.0 ([license](assets/FontdinerSwanky-LICENCIA.txt)).
- **Figures of Santa, the elves and the alien**: images provided by the author, generated
  with Gemini.
- **Animals and the Three Kings**: 3D models generated with Tripo from AI-made images.
- **Carols**: in the public domain, with arrangements made for this game.
