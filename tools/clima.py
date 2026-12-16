#!/usr/bin/env python3
"""Genera assets/clima.bin: temperatura media mensual al nivel de 1000 hPa.

Fuente: NCEP/NCAR Reanalysis 1, medias 1991-2020, NOAA Physical Sciences
Laboratory (dominio público). Uso: clima.py t1000.txt, con el texto de
https://psl.noaa.gov/thredds/dodsC/Datasets/ncep.reanalysis.derived/pressure/air.mon.ltm.1991-2020.nc.ascii?air[0:1:11][0:1:0][0:1:72][0:1:143]

Salida: 12 meses x 73 latitudes (90 N a 90 S) x 144 longitudes (0 a 357.5 E),
un byte con signo por punto, en medios grados Celsius.
"""
import re, struct, sys, pathlib

rows = re.findall(r"^\[(\d+)\]\[0\]\[(\d+)\], (.*)$", open(sys.argv[1]).read(), re.M)
assert len(rows) == 12 * 73, len(rows)
vals = []
for k, (m, la, line) in enumerate(rows):
    assert (int(m), int(la)) == (k // 73, k % 73)
    v = [float(x) for x in line.split(",")]
    assert len(v) == 144
    if max(v) > 150: v = [x - 273.15 for x in v]
    vals += [max(-127, min(127, round(x * 2))) for x in v]
out = pathlib.Path(__file__).parent.parent / "assets/clima.bin"
out.write_bytes(struct.pack(f"{len(vals)}b", *vals))
print(out, len(vals), min(vals) / 2, max(vals) / 2)
