#!/usr/bin/env python3
"""Convierte los datos astronómicos crudos a los assets que empaqueta el juego.

  build_assets.py BSC5_GZ MOON_TIF DIR_SALIDA

Fuentes (dominio público):
  BSC5_GZ   Yale Bright Star Catalog 5: http://tdc-www.harvard.edu/catalogs/bsc5.dat.gz
  MOON_TIF  NASA SVS CGI Moon Kit: https://svs.gsfc.nasa.gov/4720 (lroc_color_poles_2k.tif)

Salida:
  stars.bin  registros de 7 f32 LE: x,y,z (vector ecuatorial J2000), magnitud, r,g,b
  moon.png   mapa de color 2048x1024, RGB 8 bits
"""
import gzip, math, struct, sys
from PIL import Image

def bv_to_rgb(bv):
    bv = max(-0.4, min(2.0, bv))
    t = 4600.0 * (1.0 / (0.92 * bv + 1.7) + 1.0 / (0.92 * bv + 0.62))  # Ballesteros
    t /= 100.0  # aproximación de cuerpo negro de Tanner Helland
    r = 255.0 if t <= 66 else 329.698727446 * (t - 60) ** -0.1332047592
    g = 99.4708025861 * math.log(t) - 161.1195681661 if t <= 66 else 288.1221695283 * (t - 60) ** -0.0755148492
    b = 255.0 if t >= 66 else (0.0 if t <= 19 else 138.5177312231 * math.log(t - 10) - 305.0447927307)
    c = [max(0.0, min(255.0, v)) / 255.0 for v in (r, g, b)]
    c = [v ** 2.2 for v in c]  # a lineal
    m = max(c)
    return [v / m for v in c]

def stars(src, dst):
    out = bytearray()
    n = 0
    for line in gzip.open(src, "rt", encoding="latin-1"):
        try:
            ra = (int(line[75:77]) + int(line[77:79]) / 60 + float(line[79:83]) / 3600) * 15
            de = int(line[84:86]) + int(line[86:88]) / 60 + int(line[88:90]) / 3600
            if line[83] == "-":
                de = -de
            mag = float(line[102:107])
        except ValueError:
            continue  # entradas retiradas del catálogo (sin coordenadas)
        try:
            bv = float(line[109:114])
        except ValueError:
            bv = 0.6
        a, d = math.radians(ra), math.radians(de)
        v = (math.cos(d) * math.cos(a), math.cos(d) * math.sin(a), math.sin(d))
        out += struct.pack("<7f", *v, mag, *bv_to_rgb(bv))
        n += 1
    open(dst, "wb").write(out)
    print(f"{n} estrellas -> {dst}")

def moon(src, dst):
    im = Image.open(src).convert("RGB")
    assert im.size == (2048, 1024), im.size
    im.save(dst, optimize=True)
    print(f"luna {im.size} -> {dst}")

if __name__ == "__main__":
    bsc, tif, out = sys.argv[1:4]
    stars(bsc, f"{out}/stars.bin")
    moon(tif, f"{out}/moon.png")
