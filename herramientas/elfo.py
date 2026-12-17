#!/usr/bin/env python3
"""Pasa una hoja de personaje (cinco vistas en fila sobre fondo transparente:
frente, 3/4 de frente, perfil a la derecha, 3/4 de espalda y espalda) a la tira
de celdas de 288x720 que usa el juego.  elfo.py HOJA.png assets/elfo_N.png [ALTO]"""
import sys
import numpy as np
from PIL import Image
from scipy import ndimage as nd

CW, CH, FEET = 288, 720, 704
# Alto de la figura: 690, o menos si es más bajo o no cabe a lo ancho.
TALL = int(sys.argv[3]) if len(sys.argv) > 3 else 690
im = np.array(Image.open(sys.argv[1]).convert("RGBA"))
lab, _ = nd.label(im[..., 3] > 40)
figs = [(s[1].start, i + 1, s) for i, s in enumerate(nd.find_objects(lab)) if (s[0].stop - s[0].start) > im.shape[0] * 0.5]
figs.sort()
assert len(figs) == 5, f"se esperaban cinco figuras separadas y hay {len(figs)}"
k = TALL / np.median([s[0].stop - s[0].start for _, _, s in figs])
out = Image.new("RGBA", (CW * 5, CH))
for n, (_, l, s) in enumerate(figs):
    m = nd.binary_dilation(lab == l, iterations=2)
    a = np.where(m[..., None], im, 0).astype(np.float32)
    ys, xs = np.where(lab == l)
    # El eje del cuerpo: la mediana del torso, entre hombros y cinturón.
    h = s[0].stop - s[0].start
    torso = (ys > s[0].start + h * 0.25) & (ys < s[0].start + h * 0.5)
    cx, foot = np.median(xs[torso]), s[0].stop
    a[..., :3] *= a[..., 3:] / 255
    src = (cx - CW / 2 / k, foot - FEET / k, cx + CW / 2 / k, foot + (CH - FEET) / k)
    ch = [np.array(Image.fromarray(a[..., c]).transform((CW, CH), Image.EXTENT, src, Image.BICUBIC if k >= 1 else Image.BILINEAR)) for c in range(4)]
    a = np.stack(ch, -1)
    a[..., :3] /= np.maximum(a[..., 3:] / 255, 1e-3)
    a[a[..., 3] < 1] = 0
    edge = np.where(a[..., 3].max(0) > 40)[0]
    print(f"vista {n}: columnas {edge[0]}..{edge[-1]} de {CW}")
    out.paste(Image.fromarray(np.clip(a, 0, 255).astype(np.uint8)), (CW * n, 0))
out.save(sys.argv[2], optimize=True)
