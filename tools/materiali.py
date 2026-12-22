"""Disegna i materiali dell'interfaccia (noce, lamiera martellata, carta), l'icona e le immagini dell'installer."""
import math
import cairocffi as cairo
import numpy as np
from PIL import Image, ImageFilter

rng = np.random.default_rng(44)
OUT = "ui/img/"


def noise(h, w, sy, sx):
    """Rumore morbido e ripetibile ai bordi."""
    f = np.fft.fft2(rng.standard_normal((h, w)))
    y, x = np.fft.fftfreq(h)[:, None], np.fft.fftfreq(w)[None]
    n = np.fft.ifft2(f * np.exp(-2 * (np.pi**2) * ((y * sy) ** 2 + (x * sx) ** 2))).real
    return n / n.std()


def save(a, name, q=88):
    Image.fromarray(np.clip(a, 0, 255).astype("uint8")).save(OUT + name, quality=q)


def legno(w=1024, h=256):
    y = np.arange(h)[:, None] / h
    warp = noise(h, w, 26, 190) * 0.055
    vene = 0.5 + 0.5 * np.sin(2 * np.pi * (9 * y + 1.6 * np.sin(2 * np.pi * y) * 0.6 + warp * 9))
    fibra = noise(h, w, 0.7, 34) * 0.5 + noise(h, w, 1.5, 90) * 0.5
    pori = np.clip(noise(h, w, 0.6, 9) - 1.7, 0, 1)
    t = np.clip(0.42 + 0.30 * (vene - 0.5) + 0.10 * fibra + 0.05 * noise(h, w, 60, 200), 0, 1)[..., None]
    c = np.array([40, 21, 12]) * (1 - t) + np.array([122, 74, 40]) * t
    return c - pori[..., None] * np.array([26, 18, 12])


def martellata(n=256):
    """Vernice martellata: bolle fitte, illuminate dall'alto a sinistra."""
    p = rng.random((300, 2)) * n
    yy, xx = np.mgrid[0:n, 0:n]
    d1 = np.full((n, n), 1e9)
    d2 = np.full((n, n), 1e9)
    for px, py in p:
        dx, dy = np.abs(xx - px), np.abs(yy - py)
        d = np.hypot(np.minimum(dx, n - dx), np.minimum(dy, n - dy))
        d2 = np.where(d < d1, d1, np.minimum(d2, d))
        d1 = np.minimum(d1, d)
    z = np.clip((d2 - d1) / 9, 0, 1) ** 0.6
    z = np.real(np.fft.ifft2(np.fft.fft2(z) * np.exp(-2 * np.pi**2 * 1.2**2 * (np.fft.fftfreq(n)[:, None] ** 2 + np.fft.fftfreq(n)[None] ** 2))))
    gx, gy = np.roll(z, -1, 1) - np.roll(z, 1, 1), np.roll(z, -1, 0) - np.roll(z, 1, 0)
    luce = np.clip(-(gx * 0.7 + gy) * 1.5, -1, 1)
    c = np.array([84, 99, 95])[None, None] + luce[..., None] * 15 + (z[..., None] - 0.6) * 9
    return c


def carta(n=256):
    a = noise(n, n, 0.8, 0.8) * 1.3 + noise(n, n, 3, 3) * 0.5
    return np.array([238, 236, 226])[None, None] + a[..., None]


save(legno(), "noce.jpg")
save(martellata(), "martellata.jpg", 90)
save(carta(), "carta.jpg", 90)


def grad(x0, y0, x1, y1, stops, radial=None):
    g = cairo.RadialGradient(*radial) if radial else cairo.LinearGradient(x0, y0, x1, y1)
    for o, c in stops:
        g.add_color_stop_rgba(o, *[v / 255 for v in c[:3]], c[3] if len(c) > 3 else 1)
    return g


def rr(c, x, y, w, h, r):
    c.new_sub_path()
    for cx, cy, a in ((x + w - r, y + r, -90), (x + w - r, y + h - r, 0), (x + r, y + h - r, 90), (x + r, y + r, 180)):
        c.arc(cx, cy, r, math.radians(a), math.radians(a + 90))
    c.close_path()


def icona(n):
    """Un microfono a nastro davanti alla lampada accesa di uno strumento."""
    s = cairo.ImageSurface(cairo.FORMAT_ARGB32, n, n)
    c = cairo.Context(s)
    k = n / 256
    c.scale(k, k)
    rr(c, 6, 6, 244, 244, 52)
    c.clip()
    wood = legno(512, 512)
    im = Image.fromarray(np.clip(wood * 0.9, 0, 255).astype("uint8")).resize((n, n)).convert("RGBA")
    a = np.array(im)[..., [2, 1, 0, 3]].copy()
    ws = cairo.ImageSurface.create_for_data(memoryview(a.tobytes()).cast("B") if False else bytearray(a.tobytes()), cairo.FORMAT_ARGB32, n, n, n * 4)
    c.save()
    c.identity_matrix()
    c.set_source_surface(ws)
    c.paint()
    c.restore()
    c.set_source(grad(0, 0, 0, 0, [(0, (255, 214, 120, 0.95)), (0.55, (240, 170, 70, 0.55)), (1, (240, 150, 50, 0))], (128, 104, 8, 128, 104, 118)))
    c.paint()
    # corpo
    pts = [(128, 24), (184, 52), (184, 136), (128, 172), (72, 136), (72, 52)]
    c.set_line_join(cairo.LINE_JOIN_ROUND)

    def body(off=0):
        c.new_path()
        for i, (x, y) in enumerate(pts):
            (c.move_to if i == 0 else c.line_to)(128 + (x - 128) * (1 - off / 60), 98 + (y - 98) * (1 - off / 78))
        c.close_path()

    body()
    c.set_source(grad(72, 0, 184, 0, [(0, (70, 74, 76)), (0.3, (226, 230, 230)), (0.55, (150, 156, 158)), (1, (52, 55, 58))]))
    c.fill_preserve()
    c.set_line_width(10)
    c.stroke()
    body(9)
    c.set_source_rgb(0.10, 0.11, 0.12)
    c.fill_preserve()
    c.save()
    c.clip()
    c.set_line_width(3.2)
    for i in range(-20, 40):
        for d in (1, -1):
            c.move_to(20 + i * 9, 0)
            c.line_to(20 + i * 9 + d * 200, 200)
    c.set_source_rgba(0.80, 0.83, 0.83, 0.75)
    c.stroke()
    c.restore()
    rr(c, 70, 84, 116, 22, 4)
    c.set_source(grad(0, 84, 0, 106, [(0, (222, 186, 104)), (1, (150, 108, 46))]))
    c.fill()
    # forcella e asta
    c.set_line_cap(cairo.LINE_CAP_ROUND)
    c.set_source_rgb(0.12, 0.12, 0.13)
    c.set_line_width(11)
    c.move_to(58, 92)
    c.line_to(58, 150)
    c.curve_to(58, 196, 198, 196, 198, 150)
    c.line_to(198, 92)
    c.stroke()
    c.set_line_width(16)
    c.move_to(128, 190)
    c.line_to(128, 262)
    c.stroke()
    a = np.frombuffer(s.get_data(), "uint8").reshape(n, n, 4)[..., [2, 1, 0, 3]].copy()
    al = np.maximum(a[..., 3:4].astype(float), 1) / 255
    a[..., :3] = np.clip(a[..., :3] / al, 0, 255)
    return Image.fromarray(a, "RGBA")


big = icona(1024)
big.resize((512, 512), Image.LANCZOS).save("icons/icon.png")
for n, f in ((32, "32x32.png"), (128, "128x128.png")):
    big.resize((n, n), Image.LANCZOS).save("icons/" + f)
big.resize((256, 256), Image.LANCZOS).save("icons/icon.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
big.resize((96, 96), Image.LANCZOS).save(OUT + "marchio.png")

# Installer: fascia laterale 164x314 e testata 150x57, a doppia risoluzione
w = Image.fromarray(np.clip(legno(1024, 1024), 0, 255).astype("uint8"))
lato = w.crop((0, 0, 328, 628))
g = big.resize((250, 250), Image.LANCZOS)
sh = Image.new("RGBA", lato.size, (0, 0, 0, 0))
sh.paste((0, 0, 0, 150), (39, 176), g)
lato = Image.alpha_composite(lato.convert("RGBA"), sh.filter(ImageFilter.GaussianBlur(14)))
lato.alpha_composite(g, (39, 160))
lato.convert("RGB").save("installer/lato.bmp")
t = Image.new("RGB", (300, 114), (255, 255, 255))
t.paste(g.resize((96, 96), Image.LANCZOS), (190, 9), g.resize((96, 96), Image.LANCZOS))
t.save("installer/testata.bmp")
