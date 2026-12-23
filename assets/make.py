"""Draws the Vow logo and file icon: `py assets/make.py` (needs Pillow).

The mark is a V that is also a tick: a promise, kept. The same shapes are
written as SVG and drawn as PNG and ICO.
"""
import os
from PIL import Image, ImageDraw

here = os.path.dirname(os.path.abspath(__file__))
INK, AMBER, PAPER, EDGE = "#1B1F3B", "#FFB703", "#FFFFFF", "#C9CEDC"
LEFT, RIGHT, WIDTH = [(66, 104), (114, 190)], [(114, 190), (196, 62)], 36

def line(d, pts, w, color, k):
    p = [(x * k, y * k) for x, y in pts]
    d.line(p, fill=color, width=round(w * k))
    r = w * k / 2
    for x, y in p: d.ellipse((x - r, y - r, x + r, y + r), fill=color)

def place(pts, s, dx, dy): return [(x * s + dx, y * s + dy) for x, y in pts]

def logo(size):
    k = size * 4 / 256
    im = Image.new("RGBA", (size * 4,) * 2)
    d = ImageDraw.Draw(im)
    d.rounded_rectangle((0, 0, 256 * k - 1, 256 * k - 1), 56 * k, fill=INK)
    line(d, LEFT, WIDTH, AMBER, k)
    line(d, RIGHT, WIDTH, PAPER, k)
    return im.resize((size, size), Image.LANCZOS)

PAGE = [(36, 8), (160, 8), (220, 68), (220, 248), (36, 248)]
FOLD = [(160, 8), (160, 68), (220, 68)]
def file_icon(size):
    k = size * 4 / 256
    im = Image.new("RGBA", (size * 4,) * 2)
    d = ImageDraw.Draw(im)
    s = lambda ps: [(x * k, y * k) for x, y in ps]
    d.polygon(s(PAGE), fill=PAPER)
    d.line(s(PAGE + PAGE[:2]), fill=INK, width=round(10 * k), joint="curve")
    d.polygon(s(FOLD), fill=EDGE)
    d.line(s(FOLD), fill=INK, width=round(10 * k), joint="curve")
    line(d, place(LEFT, .82, 20, 46), 32, AMBER, k)
    line(d, place(RIGHT, .82, 20, 46), 32, INK, k)
    return im.resize((size, size), Image.LANCZOS)

def svg(body): return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">\n{body}</svg>\n'
def path(pts): return "M" + "L".join(f"{x:g} {y:g}" for x, y in pts)
def arm(pts, w, c): return f'  <path d="{path(pts)}" stroke="{c}" stroke-width="{w}" stroke-linecap="round" fill="none"/>\n'

def save(name, draw, body):
    open(f"{here}/{name}.svg", "w", newline="\n").write(svg(body))
    draw(256).save(f"{here}/{name}.png")
    sizes = [16, 20, 24, 32, 48, 64, 128, 256]
    ims = [draw(s) for s in sizes]
    ims[-1].save(f"{here}/{name}.ico", sizes=[(s, s) for s in sizes], append_images=ims[:-1])

save("vow", logo, f'  <rect width="256" height="256" rx="56" fill="{INK}"/>\n' + arm(LEFT, WIDTH, AMBER) + arm(RIGHT, WIDTH, PAPER))
save("vow-file", file_icon, f'  <path d="{path(PAGE)}Z" fill="{PAPER}" stroke="{INK}" stroke-width="10" stroke-linejoin="round"/>\n'
     f'  <path d="{path(FOLD)}" fill="{EDGE}" stroke="{INK}" stroke-width="10" stroke-linejoin="round"/>\n'
     + arm(place(LEFT, .82, 20, 46), 32, AMBER) + arm(place(RIGHT, .82, 20, 46), 32, INK))
for n in ("vow", "vow-file"): Image.open(f"{here}/{n}.png").save(f"{here}/../editors/vscode/images/{n}.png")
