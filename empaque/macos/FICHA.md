# Ficha para la Mac App Store

Identificador: `com.sesolibre.trineo-nocturno`. Las capturas (2560×1600) están
en `salida/tienda/mac/1.3.0`. El paquete lo arma el flujo «Mac App Store» de GitHub
Actions.

## Preparar la cuenta (una sola vez)

1. En esta computadora: `empaque/macos/certificados.sh solicitud`.
2. En <https://developer.apple.com/account/resources/certificates/add>, con la
   solicitud que quedó en `~/apple-trineo`, crear dos certificados: **Apple
   Distribution** y **Mac Installer Distribution**. Bajar los dos `.cer` a
   `~/apple-trineo`.
3. En <https://developer.apple.com/account/resources/identifiers/add/bundleId>,
   registrar un App ID de tipo App, explícito, `com.sesolibre.trineo-nocturno`.
   No marcar ninguna capacidad.
4. En <https://developer.apple.com/account/resources/profiles/add>, crear un
   perfil **Mac App Store Connect** (tipo Mac) con ese App ID y el certificado
   Apple Distribution. Bajarlo a `~/apple-trineo`.
5. `empaque/macos/certificados.sh guardar`.
6. En <https://appstoreconnect.apple.com/apps>, crear la aplicación: macOS,
   nombre «Trineo Nocturno», idioma principal español (México), ese
   identificador y SKU `trineo-nocturno`.

Los certificados y la llave quedan en `~/apple-trineo`, fuera del repositorio.

## Subir una versión

Correr el flujo «Mac App Store» con **subir** marcado. La versión sale de
`Cargo.toml` y el número de compilación, del número de corrida.

## Español (México)

**Nombre** (30): Trineo Nocturno

**Subtítulo** (30): Vuela con Santa sobre el mundo

**Texto promocional** (170): Llegan los Reyes Magos: elige a Melchor, Gaspar o Baltasar y sigue la estrella hasta Belén. O toma las riendas del trineo de Santa y vuela sobre el mundo real.

**Descripción**

Súbete al trineo de Santa y reparte regalos sobre el mundo real. Las montañas, las calles y los edificios salen de mapas reales, y las estrellas y la Luna están donde deben estar esa noche.

Despega desde la aldea del Polo Norte, elige una ciudad o déjate llevar por el piloto automático. Y si el reparto te queda corto, la Luna también espera.

O viaja con los Reyes Magos: elige a Melchor en su caballo, a Gaspar en su dromedario o a Baltasar en su elefante, mira desde sus ojos y sigue la estrella desde un campamento en el desierto hasta Belén.

• Relieve, calles y edificios tomados de mapas reales
• Aldea de Santa en el Polo Norte, con auroras y elfos
• Los tres Reyes Magos, cada uno en su animal
• Renos o caballos para tirar del trineo
• Viaje a la Luna sin cortes
• Tablero de madera y latón que se maneja con el mouse
• Piloto automático para solo mirar
• Villancicos con arreglos propios
• Teclado, mouse o control
• En español y en inglés

Necesita conexión a internet para bajar los mapas. Sin cuentas, compras ni anuncios.

Mapa © colaboradores de OpenStreetMap, OpenFreeMap, OpenMapTiles.

**Palabras clave** (100): navidad,santa,reyes magos,trineo,renos,vuelo,simulador,mapa,nieve,luna,villancicos,belén,regalos

**Novedades de la 1.3.0**

Llegan los Reyes Magos: viaja con Melchor en su caballo, Gaspar en su dromedario o Baltasar en su elefante, y sigue la estrella hasta Belén. Además, renos nuevos más realistas y caballos para tirar del trineo.

## English (U.S.)

**Name** (30): Night Sleigh

**Subtitle** (30): Fly with Santa over the world

**Promotional text** (170): The Three Kings are here: pick Melchior, Caspar or Balthazar and follow the star to Bethlehem. Or take the reins of Santa's sleigh and fly over the real world.

**Description**

Climb into Santa's sleigh and deliver presents over the real world. Mountains, streets and buildings come from real maps, and the stars and the Moon are where they should be that night.

Take off from the North Pole village, pick a city, or let the autopilot do the flying. And if the Earth isn't enough, the Moon is waiting too.

Or travel with the Three Kings: choose Melchior on his horse, Caspar on his dromedary or Balthazar on his elephant, see through his eyes and follow the star from a desert camp to Bethlehem.

• Terrain, streets and buildings taken from real maps
• Santa's village at the North Pole, with auroras and elves
• The Three Kings, each on his own animal
• Reindeer or horses to pull the sleigh
• A seamless trip to the Moon
• A wood and brass dashboard you can operate with the mouse
• Autopilot for when you just want to watch
• Carols arranged for this game
• Keyboard, mouse or controller
• In Spanish and English

An internet connection is needed to download the maps. No accounts, purchases or ads.

Map © OpenStreetMap contributors, OpenFreeMap, OpenMapTiles.

**Keywords** (100): christmas,santa,three kings,sleigh,reindeer,flight,simulator,map,snow,moon,carols,bethlehem,gifts

**What's new in 1.3.0**

The Three Kings are here: ride with Melchior on his horse, Caspar on his dromedary or Balthazar on his elephant, and follow the star to Bethlehem. Plus new, more realistic reindeer, and horses to pull the sleigh.

## Datos del formulario

- Precio: gratuita, en todos los países.
- Categoría: Juegos; subcategorías Simulación y Familia.
- Política de privacidad: <https://sesolibre.com/trineo/privacidad.html>
- Soporte: <https://github.com/ellaguno/sesolibre-santa/issues>
- Cifrado: solo HTTPS, con el del sistema operativo.
- Privacidad: no recoge datos. OpenFreeMap y AWS ven la dirección IP al servir
  los mapas.

**Notas para la revisión**

No account or sign-in is needed. An internet connection is required: the game downloads map tiles (OpenFreeMap) and elevation tiles (AWS open data) and caches them in its container.

Quick test: start the game and choose the first menu item to begin. Press P for the autopilot, M to choose a destination, L to land or take off, H for help, Esc for the menu. The menu also has the trip to the Moon. To ride with the Three Kings, change "Team" in the menu to "Three Kings" and pick one in the "King" line.

Entitlements: network.client downloads the maps. device.usb and device.bluetooth are used only to read game controllers through IOKit HID.
