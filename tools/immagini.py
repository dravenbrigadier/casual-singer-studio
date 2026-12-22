"""Disegna il marchio, l'icona, le immagini dell'installer e il banner. Font: Red Hat Display."""
import sys
import cairocffi as C
from PIL import Image
import io

SIP, VEL, VELC, ORO, LUCE, BUIO = "260d18", "371524", "5a2a3d", "ffc65c", "fff3e8", "1c0811"
rgb = lambda h: tuple(int(h[i:i + 2], 16) / 255 for i in (0, 2, 4))


def tela(w, h, col=None):
    s = C.ImageSurface(C.FORMAT_ARGB32, w, h)
    c = C.Context(s)
    if col:
        c.set_source_rgb(*rgb(col)); c.paint()
    return s, c


def img(s):
    b = io.BytesIO(); s.write_to_png(b); b.seek(0)
    return Image.open(b)


def tondo(c, x, y, w, h, r):
    c.new_sub_path()
    for a, (px, py) in enumerate([(x + w - r, y + r), (x + w - r, y + h - r), (x + r, y + h - r), (x + r, y + r)]):
        c.arc(px, py, r, (a - 1) * 1.5708, a * 1.5708)
    c.close_path()


def palco(c, x, y, k):
    """Un microfono sul palco, nel suo cerchio di luce. Riquadro 100 x 100."""
    c.save(); c.translate(x, y); c.scale(k, k)
    # cerchio di luce a terra
    c.save(); c.translate(50, 82); c.scale(1, .26); c.arc(0, 0, 33, 0, 6.2832); c.restore()
    c.set_source_rgb(*rgb(VELC)); c.fill()
    c.save(); c.translate(50, 82); c.scale(1, .26); c.arc(0, 0, 21, 0, 6.2832); c.restore()
    c.set_source_rgb(*rgb(ORO)); c.fill()
    # asta e archetto
    c.set_source_rgb(*rgb(LUCE)); c.set_line_width(5.2); c.set_line_cap(C.LINE_CAP_ROUND)
    c.move_to(50, 65); c.line_to(50, 81); c.stroke()
    c.arc(50, 42, 22, .12, 3.0216); c.stroke()
    # capsula
    tondo(c, 36.5, 13, 27, 44, 13.5); c.set_source_rgb(*rgb(ORO)); c.fill()
    c.set_source_rgb(*rgb(SIP)); c.set_line_width(3.2)
    for q in (27, 35, 43):
        c.move_to(43.5, q); c.line_to(56.5, q); c.stroke()
    c.restore()


def icona(n):
    s, c = tela(n, n)
    tondo(c, 0, 0, n, n, n * .23); c.set_source_rgb(*rgb(SIP)); c.fill()
    palco(c, n * .04, n * .04, n * .0092)
    return img(s)


def scritta(c, t, x, y, px, col, font="Red Hat Display", peso=C.FONT_WEIGHT_BOLD):
    c.select_font_face(font, C.FONT_SLANT_NORMAL, peso); c.set_font_size(px)
    c.set_source_rgb(*rgb(col)); c.move_to(x, y); c.show_text(t)


g = icona(1024)
q = lambda n: g.resize((n, n), Image.LANCZOS)
q(512).save("icons/icon.png"); q(128).save("icons/128x128.png"); q(32).save("icons/32x32.png")
g.resize((256, 256), Image.LANCZOS).save("icons/icon.ico", sizes=[(n, n) for n in (16, 20, 24, 32, 40, 48, 64, 128, 256)])
s, c = tela(192, 192); palco(c, 0, 0, 1.92); img(s).resize((96, 96), Image.LANCZOS).save("ui/img/marchio.png")

# installer
s, c = tela(328, 628, SIP)
c.move_to(-60, 640); c.curve_to(60, 470, 268, 470, 388, 640); c.close_path(); c.set_source_rgb(*rgb(VEL)); c.fill()
palco(c, 54, 345, 2.2)
for i, t in enumerate(("Casual", "Singer", "Studio")):
    scritta(c, t, 34, 74 + i * 48, 48, LUCE)
img(s).convert("RGB").save("installer/lato.bmp")
s, c = tela(300, 114, SIP); palco(c, 186, 6, 1.02); img(s).convert("RGB").save("installer/testata.bmp")

# banner
s, c = tela(1600, 400, SIP)
c.rectangle(0, 268, 1600, 132); c.set_source_rgb(*rgb(BUIO)); c.fill()
scritta(c, "Casual Singer Studio", 86, 158, 92, LUCE)
scritta(c, "Canta su una base. Al resto pensa l'IA del tuo computer.", 90, 218, 32, "e9cdd2", "Red Hat Text", C.FONT_WEIGHT_NORMAL)
note = [(90, 150, 3), (250, 90, 5), (350, 210, 4), (575, 120, 2), (705, 160, 3), (890, 90, 6), (990, 250, 5), (1255, 110, 3), (1375, 160, 4)]
y = lambda m: 386 - m * 17
for x, w, m in note:
    tondo(c, x, y(m) - 9, w, 18, 9); c.set_source_rgb(*rgb("b98fd6" if x > 700 else "6d4a86")); c.fill()
import math
c.set_source_rgb(*rgb(ORO)); c.set_line_width(5); c.set_line_join(C.LINE_JOIN_ROUND)
p = note[0][2]
for x in range(94, 760, 3):
    m = [n for n in note if n[0] <= x + 12][-1][2]; p += (m - p) * .13
    c.line_to(x, y(p + .13 * math.sin(x * .16)))
c.stroke()
c.rectangle(758, 268, 3, 132); c.set_source_rgb(*rgb(LUCE)); c.fill()
c.arc(759, y(p), 11, 0, 6.2832); c.set_source_rgb(*rgb(ORO)); c.fill()
palco(c, 1330, 34, 2.1)
img(s).convert("RGB").save("docs/banner.jpg", quality=92)
