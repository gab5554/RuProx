"""Rigenera le icone di RuProx (serve Pillow): python assets/logo.py"""
from pathlib import Path
from PIL import Image, ImageDraw
INK, PAPER, GREEN = (20, 22, 21), (243, 244, 242), (95, 199, 156)
SHAPES = [([(13, 12), (22, 12), (22, 52), (13, 52)], PAPER),
          ([(26, 12), (36, 12), (51, 27), (36, 42), (26, 42), (41, 27)], PAPER),
          ([(31, 45), (41, 45), (48, 52), (38, 52)], GREEN)]
def icon(size):
    n = 16
    im = Image.new('RGBA', (64 * n, 64 * n)); d = ImageDraw.Draw(im)
    d.rounded_rectangle([0, 0, 64 * n - 1, 64 * n - 1], 15 * n, fill=INK)
    # Nelle misure piccole il segno occupa più spazio, per restare leggibile.
    z = 1.2 if size <= 24 else 1.08 if size <= 48 else 1.0
    for pts, c in SHAPES: d.polygon([((32 + (x - 32) * z) * n, (32 + (y - 32) * z) * n) for x, y in pts], fill=c)
    return im.resize((size, size), Image.LANCZOS)
here = Path(__file__).parent
for s in (32, 64): icon(s).save(here / f'ruprox-{s}.png')
sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
icon(256).save(here / 'ruprox.ico', sizes=[(s, s) for s in sizes], append_images=[icon(s) for s in sizes[:-1]])
