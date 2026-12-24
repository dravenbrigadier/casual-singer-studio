//! Video karaoke: disegna ogni fotogramma, lo comprime in H.264, aggiunge l'audio AAC e scrive un MP4.
use super::{cam::{Reel, Shot}, dsp::Stereo, lyrics::Line, melody::Note, pitch::Curve, pitch::STEP, Ctx, Prog, Res, SR};
use fontdue::{Font, FontSettings};
use openh264::{encoder, formats::YUVSource, OpenH264API};
use rayon::prelude::*;
use std::collections::HashMap;
use std::path::Path;

pub const W: usize = 1920;
pub const H: usize = 1080;
pub const FPS: usize = 30;
/// Da qui in giù ci sono le note.
const LANE: usize = 836;
/// Altezza del verso che si sta cantando.
const EYE: f32 = 372.;

type Rgb = [u8; 3];
const BG: Rgb = [0x26, 0x0d, 0x18];
const DARK: Rgb = [0x1c, 0x08, 0x11];
const LIGHT: Rgb = [0xff, 0xf3, 0xe8];
const SOFT: Rgb = [0xd0, 0xa9, 0xb4];
const PAST: Rgb = [0x85, 0x50, 0x5f];
const GOLD: Rgb = [0xff, 0xc6, 0x5c];
/// Il secondo cantante di un duetto
const MINT: Rgb = [0x5e, 0xe3, 0xba];
const LILAC: Rgb = [0xb9, 0x8f, 0xd6];
const LILAC_DONE: Rgb = [0x6d, 0x4a, 0x86];
const BLUE: Rgb = [0x7d, 0x8f, 0xd0];
const BLUE_DONE: Rgb = [0x45, 0x4d, 0x7c];

#[derive(Default)]
pub struct Scene {
    pub title: String,
    pub artist: String,
    pub singer: String,
    pub lines: Vec<Line>,
    pub guide: Vec<Note>,
    pub harmony: Vec<Note>,
    /// La mia voce, se si sente nel video
    pub sung: Option<Curve>,
    /// La voce del secondo, in un duetto
    pub sung2: Option<Curve>,
    /// Voto da mostrare alla fine
    pub score: Option<u32>,
    /// I due nomi e i loro voti
    pub duet: Option<[(String, Option<u32>); 2]>,
    /// Le immagini della webcam, per ognuno dei due (o solo per il primo)
    pub films: Vec<Film>,
    pub dur: f64,
}
/// Il filmato di un cantante: quale file vale in quale tratto del brano.
#[derive(Default)]
pub struct Film {
    pub part: u8,
    pub reels: HashMap<u32, Reel>,
    pub shots: Vec<super::project::Shot>,
    /// Secondi da aggiungere all'istante delle immagini
    pub late: f64,
}
impl Film {
    fn at(&mut self, t: f64) -> Option<&Shot> {
        let s = self.shots.iter().find(|s| t >= s.from && t < s.to).or_else(|| self.shots.iter().min_by(|a, b| { let d = |s: &super::project::Shot| (s.from - t).max(t - s.to); d(a).total_cmp(&d(b)) }))?;
        self.reels.get_mut(&s.file)?.at(t + self.late)
    }
}

struct Run {
    w: usize,
    h: usize,
    mask: Vec<u8>,
    /// Inizio e fine di ogni parola, in pixel
    words: Vec<(f32, f32)>,
}

pub struct Painter<'a> {
    s: &'a Scene,
    films: Vec<Film>,
    /// Lo sfondo di questo fotogramma: tinta unita o webcam
    back: Vec<u8>,
    /// Dove comincia la corsia delle note, dove sta il verso, quanto è grande
    lane: usize,
    eye: f32,
    zoom: f32,
    /// Da che altezza in giù si vede il testo
    roof: f32,
    fonts: [Font; 3],
    px: Vec<u8>,
    /// Per ogni verso: righe (parole da, a) e corpo del carattere quando si canta
    rows: Vec<(Vec<(usize, usize)>, f32)>,
    cache: HashMap<(usize, usize, usize, u32), Run>,
    range: (f32, f32),
    /// Secondi di titolo prima che cominci il brano, e di voto dopo
    pub lead: f64,
    pub tail: f64,
    card: f64,
    up: f32,
}

/// Riempie le colonne da `a` a `b` con l'immagine, tagliata per coprirle, più scura dove passa il testo.
fn show(px: &mut [u8], m: &Shot, a: usize, b: usize, dim: f32) {
    if a >= b || m.w < 2 || m.h < 2 {
        return;
    }
    // Mentre la divisione scorre l'immagine non cambia misura
    let wide = ((b - a) as f32).max(W as f32 / 2.);
    let k = (wide / m.w as f32).max(H as f32 / m.h as f32);
    let (ox, oy) = ((m.w as f32 - (b - a) as f32 / k) / 2., (m.h as f32 - H as f32 / k) / 2.);
    let xs: Vec<(usize, usize, i32)> = (a..b).map(|x| {
        let u = (ox + (x - a) as f32 / k).clamp(0., (m.w - 1) as f32 - 0.001);
        (u as usize * 3, (u as usize + 1).min(m.w - 1) * 3, (u.fract() * 256.) as i32)
    }).collect();
    px.par_chunks_exact_mut(W * 3).enumerate().for_each(|(y, row)| {
        let v = (oy + y as f32 / k).clamp(0., (m.h - 1) as f32 - 0.001);
        let (r0, r1, fy) = (&m.px[v as usize * m.w * 3..], &m.px[(v as usize + 1).min(m.h - 1) * m.w * 3..], (v.fract() * 256.) as i32);
        let f = y as f32;
        let shade = (0.5 + 0.5 * (f / 150.).min(1.)).min(1. - 0.68 * smooth(((f - 470.) / 330.) as f64)) * (1. - dim);
        let g = (shade * 256.) as i32;
        for (o, (i, j, fx)) in row[a * 3..b * 3].chunks_exact_mut(3).zip(&xs) {
            for n in 0..3 {
                let p = (r0[i + n] as i32 * (256 - fx) + r0[j + n] as i32 * fx) * (256 - fy) + (r1[i + n] as i32 * (256 - fx) + r1[j + n] as i32 * fx) * fy;
                o[n] = (((p >> 16) * g) >> 8) as u8;
            }
        }
    });
}
fn smooth(x: f64) -> f32 {
    let x = x.clamp(0., 1.) as f32;
    x * x * (3. - 2. * x)
}
fn lerp(a: Rgb, b: Rgb, k: f32) -> Rgb {
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * k.clamp(0., 1.)).round() as u8)
}

impl<'a> Painter<'a> {
    /// `films` passa qui: per leggere un'immagine il file deve poter scorrere.
    pub fn new(s: &'a Scene, films: Vec<Film>) -> Res<Self> {
        let film = !films.is_empty();
        let f = |b: &[u8]| Font::from_bytes(b, FontSettings { scale: 120., ..Default::default() }).map_err(|e| format!("Carattere non valido: {e}"));
        let fonts = [f(include_bytes!("../../assets/caratteri/insegna-500.ttf"))?, f(include_bytes!("../../assets/caratteri/insegna-700.ttf"))?, f(include_bytes!("../../assets/caratteri/insegna-800.ttf"))?];
        let mut m: Vec<f32> = s.guide.iter().chain(&s.harmony).map(|n| n.midi).collect();
        // La voce si disegna nell'ottava della melodia
        let mut d: Vec<f32> = s.sung.iter().flat_map(|c| s.guide.iter().filter_map(|n| {
            let v = *c.midi.get((0.5 * (n.start + n.end) / STEP) as usize)?;
            (v > 0.).then(|| ((n.midi - v) / 12.).round())
        })).collect();
        let up = 12. * super::dsp::median(&mut d);
        if m.is_empty() {
            m = s.sung.iter().flat_map(|c| c.midi.iter().copied().filter(|v| *v > 0.)).collect();
        }
        m.sort_by(|a, b| a.total_cmp(b));
        let range = if m.is_empty() { (48., 72.) } else {
            let (a, b) = (m[m.len() * 2 / 100], m[(m.len() * 98).div_ceil(100) - 1]);
            let (c, h) = ((a + b) / 2., ((b - a) / 2. + 2.5).max(6.5));
            (c - h, c + h)
        };
        let first = s.lines.first().map(|l| l.start).or(s.guide.first().map(|n| n.start)).unwrap_or(0.);
        let (lane, eye, zoom, roof) = if film { (H - 150, 742., 0.62, 520.) } else { (LANE, EYE, 1., 95.) };
        let mut p = Painter { s, films, back: vec![0; W * H * 3], lane, eye, zoom, roof, fonts, px: vec![0; W * H * 3], rows: vec![], cache: HashMap::new(), range, lead: (5.8 - first).clamp(0.4, 6.), tail: if s.score.is_some() { 5. } else { 1. }, card: first - 3.1, up };
        p.rows = s.lines.iter().map(|l| p.wrap(l)).collect();
        Ok(p)
    }
    fn width(&self, t: &str, font: usize, size: f32) -> f32 {
        t.chars().map(|c| self.fonts[font].metrics(c, size).advance_width - size * 0.02).sum()
    }
    /// Un verso lungo va su due righe, altrimenti si stringe il carattere.
    fn wrap(&self, l: &Line) -> (Vec<(usize, usize)>, f32) {
        const MAX: f32 = 1720.;
        let z = self.zoom;
        let n = l.words.len();
        let text = |a: usize, b: usize| l.words[a..b].iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
        let one = self.width(&text(0, n), 2, 100.).max(1.);
        let size = MAX / one * 100.;
        if size >= 92. * z || n < 2 {
            return (vec![(0, n)], size.clamp(40., 138. * z));
        }
        // Il taglio che lascia le due righe più simili
        let cut = (1..n).min_by_key(|c| (self.width(&text(0, *c), 2, 100.).max(self.width(&text(*c, n), 2, 100.)) * 10.) as i64).unwrap_or(1);
        let w = self.width(&text(0, cut), 2, 100.).max(self.width(&text(cut, n), 2, 100.));
        (vec![(0, cut), (cut, n)], (MAX / w * 100.).clamp(40., 112. * z))
    }
    fn run(&self, words: &[&str], font: usize, size: f32) -> Run {
        let f = &self.fonts[font];
        let asc = f.horizontal_line_metrics(size).map_or(size * 0.8, |m| m.ascent);
        let (mut x, mut at, mut glyphs) = (size * 0.1, vec![], vec![]);
        let gap = f.metrics(' ', size).advance_width - size * 0.02;
        for (i, w) in words.iter().enumerate() {
            if i > 0 {
                x += gap;
            }
            let a = x;
            for c in w.chars() {
                let (m, b) = f.rasterize(c, size);
                glyphs.push(((x + m.xmin as f32).round() as i64, (asc - m.ymin as f32 - m.height as f32).round() as i64, m.width, b));
                x += m.advance_width - size * 0.02;
            }
            at.push((a, x));
        }
        let (w, h) = ((x + size * 0.1).ceil() as usize, (size * 1.36).ceil() as usize);
        let mut mask = vec![0u8; w * h];
        for (gx, gy, gw, b) in glyphs {
            for (i, v) in b.iter().enumerate().filter(|v| *v.1 > 0) {
                let (px, py) = (gx + (i % gw) as i64, gy + (i / gw) as i64);
                if px >= 0 && py >= 0 && (px as usize) < w && (py as usize) < h {
                    let q = &mut mask[py as usize * w + px as usize];
                    *q = q.saturating_add(*v);
                }
            }
        }
        Run { w, h, mask, words: at }
    }
    fn stamp(px: &mut [u8], r: &Run, x: f32, y: f32, alpha: f32, color: impl Fn(f32) -> Rgb) {
        let (x0, y0) = (x.round() as i64, y.round() as i64);
        let a = (alpha.clamp(0., 1.) * 256.) as u32;
        if a == 0 {
            return;
        }
        for j in 0..r.h as i64 {
            let v = y0 + j;
            if !(0..H as i64).contains(&v) {
                continue;
            }
            for i in 0..r.w {
                let m = r.mask[j as usize * r.w + i] as u32;
                let u = x0 + i as i64;
                if m == 0 || !(0..W as i64).contains(&u) {
                    continue;
                }
                let k = m * a / 255;
                let c = color(i as f32);
                let q = &mut px[(v as usize * W + u as usize) * 3..][..3];
                for n in 0..3 {
                    q[n] = ((q[n] as u32 * (256 - k.min(256)) + c[n] as u32 * k.min(256)) >> 8) as u8;
                }
            }
        }
    }
    /// Una scritta centrata, stretta se non ci sta.
    fn centred(&mut self, t: &str, font: usize, size: f32, y: f32, alpha: f32, c: Rgb) {
        if alpha <= 0. || t.is_empty() {
            return;
        }
        let size = (size * (1720. / self.width(t, font, size).max(1.)).min(1.)).round();
        let r = self.run(&[t], font, size);
        Self::stamp(&mut self.px, &r, (W as f32 - r.w as f32) / 2., y - r.h as f32 / 2., alpha, |_| c);
    }
    /// Un tratto con le punte tonde.
    fn stroke(&mut self, (x0, y0): (f32, f32), (x1, y1): (f32, f32), r: f32, c: Rgb, alpha: f32, top: usize) {
        let (dx, dy) = (x1 - x0, y1 - y0);
        let q = (dx * dx + dy * dy).max(1e-6);
        let (a, b) = ((x0.min(x1) - r - 1.).max(0.) as usize, ((x0.max(x1) + r + 2.).max(0.) as usize).min(W));
        let (u, v) = (((y0.min(y1) - r - 1.).max(0.) as usize).max(top), ((y0.max(y1) + r + 2.).max(0.) as usize).min(H));
        for y in u..v {
            for x in a..b {
                let (px, py) = (x as f32 + 0.5 - x0, y as f32 + 0.5 - y0);
                let k = ((px * dx + py * dy) / q).clamp(0., 1.);
                let d = ((px - k * dx).powi(2) + (py - k * dy).powi(2)).sqrt();
                let m = (r - d + 0.5).clamp(0., 1.) * alpha;
                if m > 0. {
                    let o = &mut self.px[(y * W + x) * 3..][..3];
                    for n in 0..3 {
                        o[n] = (o[n] as f32 + (c[n] as f32 - o[n] as f32) * m).round() as u8;
                    }
                }
            }
        }
    }
    fn fill(&mut self, x: usize, y: usize, w: usize, h: usize, c: Rgb) {
        for r in self.px[y * W * 3..(y + h) * W * 3].chunks_exact_mut(W * 3) {
            r[x * 3..(x + w) * 3].chunks_exact_mut(3).for_each(|p| p.copy_from_slice(&c));
        }
    }

    /// Disegna il fotogramma del secondo `t` del brano (negativo prima dell'inizio).
    pub fn frame(&mut self, t: f64) -> &[u8] {
        let end = self.s.dur;
        // Titolo all'inizio, poi il palco, poi il voto
        let bare = self.s.lines.is_empty();
        let stage = smooth((t - self.card) / 0.5) * (1. - if self.s.score.is_some() { smooth((t - end) / 0.4) } else { 0. });
        let title = if bare { 1. - if self.s.score.is_some() { smooth((t - end) / 0.4) } else { 0. } } else { 1. - smooth((t - self.card + 0.4) / 0.4) };
        self.background(t, title.max(if t > end { smooth((t - end) / 0.4) } else { 0. }));
        self.px.copy_from_slice(&self.back);
        if stage > 0. {
            self.lane(t);
            if !bare {
                self.head();
                self.words(t);
            }
            if stage < 1. {
                // Entrata e uscita: si mescola con lo sfondo
                let k = (stage * 256.) as i32;
                self.px.par_iter_mut().zip(&self.back).for_each(|(p, b)| *p = (*b as i32 + (((*p as i32 - *b as i32) * k) >> 8)) as u8);
            }
        }
        if title > 0. {
            let (s, up) = (self.s, if self.s.singer.is_empty() { 0. } else { 40. });
            self.centred(&s.title, 2, 150., 400. - up, title, LIGHT);
            self.centred(&s.artist, 0, 62., 540. - up, title, SOFT);
            if let Some([a, b]) = &s.duet {
                self.pair(&a.0, &b.0, 1, 70., 660., title);
            } else if !s.singer.is_empty() {
                self.centred(&format!("Canta {}", s.singer), 1, 70., 660. - up, title, GOLD);
            }
        }
        if let Some(v) = self.s.score.filter(|_| t > end) {
            let k = smooth((t - end) / 1.6);
            let a = smooth((t - end - 0.2) / 0.4);
            if let Some([x, y]) = self.s.duet.as_ref().filter(|d| d.iter().all(|x| x.1.is_some())) {
                // Un voto a testa
                for (i, (p, c)) in [(x, GOLD), (y, MINT)].into_iter().enumerate() {
                    let mid = W as f32 * (0.27 + 0.46 * i as f32);
                    let n = self.run(&[&format!("{}", (p.1.unwrap_or(0) as f32 * k).round())], 2, 330.);
                    Self::stamp(&mut self.px, &n, mid - n.w as f32 / 2., 430. - n.h as f32 / 2., a, |_| c);
                    let size = (70. * (760. / self.width(&p.0, 1, 70.).max(1.)).min(1.)).round();
                    let n = self.run(&[&p.0], 1, size);
                    Self::stamp(&mut self.px, &n, mid - n.w as f32 / 2., 700. - n.h as f32 / 2., a, |_| LIGHT);
                }
                let t = self.s.title.clone();
                self.centred(&t, 0, 54., 880., a, SOFT);
            } else {
            self.centred(&format!("{}", (v as f32 * k).round()), 2, 430., 430., a, GOLD);
            let w = if self.s.singer.is_empty() { self.s.title.clone() } else { format!("{}, {}", self.s.singer, self.s.title) };
            self.centred(&w, 1, 60., 770., a, LIGHT);
            }
        }
        let dark = smooth((t + self.lead) / 0.4).min(1. - smooth((t - end - self.tail + 0.6) / 0.5));
        if dark < 1. {
            let k = (dark * 256.) as u32;
            self.px.par_iter_mut().for_each(|p| *p = ((*p as u32 * k) >> 8) as u8);
        }
        &self.px
    }
    /// Due nomi vicini, ognuno del suo colore.
    fn pair(&mut self, a: &str, b: &str, font: usize, size: f32, y: f32, alpha: f32) {
        let size = (size * (1600. / self.width(&format!("{a}   {b}"), font, size).max(1.)).min(1.)).round();
        let r = self.run(&[a, "e", b], font, size);
        let (e, z) = (r.words[1].0, r.words[2].0);
        Self::stamp(&mut self.px, &r, (W as f32 - r.w as f32) / 2., y - r.h as f32 / 2., alpha, |x| if x < e - 2. { GOLD } else if x < z - 2. { SOFT } else { MINT });
    }
    /// Il verso a cui si è arrivati.
    fn line(&self, t: f64) -> usize {
        self.s.lines.iter().position(|x| t < x.end + 0.15).unwrap_or(self.s.lines.len().saturating_sub(1))
    }
    /// La webcam, se c'è: in un duetto si vede chi sta cantando, e tutti e due quando cantano insieme.
    fn background(&mut self, t: f64, dim: f32) {
        self.back.par_chunks_exact_mut(3).for_each(|p| p.copy_from_slice(&BG));
        let d = 0.62 * dim;
        if self.films.len() == 2 && !self.s.lines.is_empty() {
            // La parte di schermo del primo: tutta, metà, niente
            let share = |who: u8| match who { 0 => 1., 1 => 0., _ => 0.5f32 };
            let i = self.line(t);
            let now = share(self.s.lines[i].who);
            let was = if i == 0 { now } else { share(self.s.lines[i - 1].who) };
            let e = if i == 0 { 1. } else { smooth((t - self.s.lines[i - 1].end - 0.15) / 0.45) };
            let cut = ((was + (now - was) * e) * W as f32).round() as usize;
            for f in self.films.iter_mut() {
                let (a, b) = if f.part == 0 { (0, cut) } else { (cut, W) };
                if a < b {
                    if let Some(m) = f.at(t) {
                        show(&mut self.back, m, a, b, d);
                    }
                }
            }
        } else if let Some(m) = self.films.first_mut().and_then(|f| f.at(t)) {
            show(&mut self.back, m, 0, W, d);
        }
    }
    /// Il colore di chi canta un verso, `k` da 0 a 1 lungo la riga.
    fn tint(&self, who: u8, k: f32) -> Rgb {
        if self.s.duet.is_none() { return GOLD; }
        match who { 0 => GOLD, 1 => MINT, _ => lerp(GOLD, MINT, k) }
    }
    fn head(&mut self) {
        let s = self.s;
        let a = self.run(&[&s.title], 1, 40.);
        Self::stamp(&mut self.px, &a, 72., 46., 1., |_| LIGHT);
        let who = if s.singer.is_empty() { s.artist.as_str() } else { s.singer.as_str() };
        if !who.is_empty() {
            let b = self.run(&[who], 0, 32.);
            Self::stamp(&mut self.px, &b, 72. + a.w as f32 + 22., 55., 1., |_| SOFT);
        }
    }
    fn words(&mut self, t: f64) {
        let l = &self.s.lines;
        let i = self.line(t);
        let duet = self.s.duet.is_some();
        let film = !self.films.is_empty();
        // Il testo scorre fino al verso nuovo
        let e = if i == 0 { 1. } else { smooth((t - l[i - 1].end - 0.15) / 0.4) };
        let cur = i as f32 - 1. + e;
        let (a, b) = (i.saturating_sub(3), (i + 5).min(l.len()));
        let shape: Vec<(f32, f32)> = (a..b).map(|k| {
            let d = (k as f32 - cur).abs();
            let (rows, big) = &self.rows[k];
            let small = (62. * self.zoom.max(0.75)).min(big * 0.9);
            let size = small + (big - small) * (1. - d).max(0.);
            (size, rows.len() as f32 * size * 1.14 + 30.)
        }).collect();
        let mut mid = vec![0f32; b - a];
        for k in 1..b - a {
            mid[k] = mid[k - 1] + 0.5 * (shape[k - 1].1 + shape[k].1);
        }
        let at = |k: usize| mid[k - a];
        let anchor = if i == 0 { at(0) } else { at(i - 1) + (at(i) - at(i - 1)) * e };
        if self.cache.len() > 90 {
            self.cache.clear();
        }
        for k in a..b {
            let d = k as f32 - cur;
            let (size, _) = shape[k - a];
            let size = (size * 2.).round() / 2.;
            let y = self.eye + at(k) - anchor;
            let fade = ((y - self.roof) / 70.).clamp(0., 1.) * ((self.lane as f32 - if film { 10. } else { 40. } - y) / if film { 50. } else { 110. }).clamp(0., 1.);
            if fade <= 0. {
                continue;
            }
            let near = (1. - d.abs()).max(0.);
            let who = l[k].who;
            let rest = if d < 0. { if film { SOFT } else { PAST } } else if duet { lerp(SOFT, self.tint(who, 0.5), 0.55) } else { SOFT };
            let color = lerp(rest, if duet { lerp(LIGHT, self.tint(who, 0.5), 0.28) } else { LIGHT }, near);
            let font = if near > 0.4 { 2 } else { 0 };
            let rows = self.rows[k].0.clone();
            for (r, (p, q)) in rows.iter().enumerate() {
                let key = (k, r, font, (size * 2.) as u32);
                if !self.cache.contains_key(&key) {
                    let w: Vec<&str> = l[k].words[*p..*q].iter().map(|w| w.text.as_str()).collect();
                    let run = self.run(&w, font, size);
                    self.cache.insert(key, run);
                }
                let run = &self.cache[&key];
                // Fin dove è arrivato il canto, in pixel
                let cut = if k != i { -1. } else {
                    l[k].words[*p..*q].iter().zip(&run.words).filter(|(w, _)| t >= w.start).map(|(w, x)| x.0 + (x.1 - x.0) * ((t - w.start) / (w.end - w.start).max(0.05)).min(1.) as f32).last().unwrap_or(-1.)
                };
                let y = y + (r as f32 - 0.5 * (rows.len() as f32 - 1.)) * size * 1.14 - run.h as f32 / 2.;
                let (g0, g1) = (self.tint(who, 0.), self.tint(who, 1.));
                let w = run.w as f32;
                if film {
                    // Un'ombra stacca le parole dall'immagine
                    Self::stamp(&mut self.px, run, (W as f32 - w) / 2. + 2., y + 3., fade * 0.7, |_| DARK);
                }
                Self::stamp(&mut self.px, run, (W as f32 - w) / 2., y, fade, |x| if x <= cut { if g0 == g1 { g0 } else { lerp(g0, g1, x / w) } } else { color });
            }
        }
        // Tre luci dicono quando attaccare dopo una pausa
        let left = l[i].start - t;
        let before = if i == 0 { -9. } else { l[i - 1].end };
        if left > 0. && left <= 3. && l[i].start - before >= 3.2 {
            for k in 0..3 {
                let on = left > (2 - k) as f64;
                let x = W as f32 / 2. + (k as f32 - 1.) * 62.;
                let y = if film { 610. } else { 172. };
                self.stroke((x, y), (x, y), 17., if on { GOLD } else { [0x4a, 0x20, 0x31] }, 1., 0);
            }
        }
    }
    fn lane(&mut self, t: f64) {
        let lane = self.lane;
        if self.films.is_empty() {
            self.fill(0, lane, W, H - lane, DARK);
        } else {
            self.px[lane * W * 3..].par_chunks_exact_mut(3).for_each(|p| for n in 0..3 { p[n] = ((p[n] as u32 * 90 + DARK[n] as u32 * 166) >> 8) as u8; });
        }
        let (lo, hi) = self.range;
        let h = (H - lane) as f32;
        let t0 = t - 2.6;
        let x = |s: f64| ((s - t0) / 9. * W as f64) as f32;
        let y = |m: f32| H as f32 - (m - lo) / (hi - lo) * h;
        for m in lo.ceil() as i32..=hi as i32 {
            let k = m.rem_euclid(12);
            if ![1, 3, 6, 8, 10].contains(&k) {
                let v = y(m as f32) as usize;
                if v > lane && v + 1 < H && self.films.is_empty() {
                    self.fill(0, v, W, 1, if k == 0 { [0x54, 0x28, 0x3a] } else { [0x3b, 0x18, 0x26] });
                }
            }
        }
        let tall = (h / (hi - lo) * 0.9).clamp(9., 26.);
        let s = self.s;
        for (list, r, now, done) in [(&s.harmony, tall * 0.2, BLUE, BLUE_DONE), (&s.guide, tall * 0.5, LILAC, LILAC_DONE)] {
            for n in list.iter().filter(|n| n.end > t0 && n.start < t0 + 9.) {
                let (a, b) = (x(n.start) + r, x(n.end) - 3. - r);
                self.stroke((a, y(n.midi)), (b.max(a), y(n.midi)), r, if t > n.end { done } else { now }, 1., lane);
            }
        }
        let mut dots = vec![];
        for (c, ink) in [(&s.sung2, MINT), (&s.sung, GOLD)] {
            let Some(c) = c else { continue };
            let mut dot = None;
            let (a, b) = ((t0.max(0.) / STEP) as usize, ((t.max(0.) / STEP) as usize).min(c.midi.len()));
            let mut old: Option<(f32, f32, f32)> = None;
            for i in a..b {
                let m = c.midi[i];
                old = if m > 0. {
                    let p = (x(i as f64 * STEP), y(m + self.up), m);
                    if let Some(o) = old.filter(|o| (o.2 - m).abs() < 4.) {
                        self.stroke((o.0, o.1), (p.0, p.1), 3., ink, 1., lane);
                    }
                    if i + 4 >= b { dot = Some(p.1); }
                    Some(p)
                } else { None };
            }
            dots.extend(dot.map(|d| (d, ink)));
        }
        let head = x(t);
        self.fill(head as usize - 1, lane, 3, H - lane, LIGHT);
        for (v, ink) in dots {
            let v = v.clamp(lane as f32 + 14., H as f32 - 14.);
            self.stroke((head, v), (head, v), 15., DARK, 1., lane);
            self.stroke((head, v), (head, v), 12., ink, 1., lane);
        }
    }
}

struct Yuv {
    y: Vec<u8>,
    u: Vec<u8>,
    v: Vec<u8>,
}
impl Yuv {
    /// Da RGB a YUV 4:2:0, matrice BT.709 a livelli video.
    fn read(&mut self, px: &[u8]) {
        let one = |r: i32, g: i32, b: i32| ((11966 * r + 40254 * g + 4064 * b + (16 << 16) + 32768) >> 16) as u8;
        self.y.par_chunks_exact_mut(W).zip(px.par_chunks_exact(W * 3)).for_each(|(o, i)| {
            for (o, p) in o.iter_mut().zip(i.chunks_exact(3)) {
                *o = one(p[0] as i32, p[1] as i32, p[2] as i32);
            }
        });
        self.u.par_chunks_exact_mut(W / 2).zip(self.v.par_chunks_exact_mut(W / 2)).zip(px.par_chunks_exact(W * 6)).for_each(|((u, v), i)| {
            let (a, b) = i.split_at(W * 3);
            for (k, (u, v)) in u.iter_mut().zip(v).enumerate() {
                let s = |n: usize| [a[k * 6 + n], a[k * 6 + 3 + n], b[k * 6 + n], b[k * 6 + 3 + n]].iter().map(|x| *x as i32).sum::<i32>();
                let (r, g, b) = (s(0), s(1), s(2));
                *u = ((-6596 * r - 22189 * g + 28784 * b + (128 << 18) + 131072) >> 18) as u8;
                *v = ((28784 * r - 26145 * g - 2639 * b + (128 << 18) + 131072) >> 18) as u8;
            }
        });
    }
}
impl YUVSource for &Yuv {
    fn dimensions(&self) -> (usize, usize) { (W, H) }
    fn strides(&self) -> (usize, usize, usize) { (W, W / 2, W / 2) }
    fn y(&self) -> &[u8] { &self.y }
    fn u(&self) -> &[u8] { &self.u }
    fn v(&self) -> &[u8] { &self.v }
}

/// Scrive il video. `audio`: il suono del brano, senza titolo e coda.
pub fn export(path: &Path, s: &mut Scene, audio: &Stereo, p: Prog) -> Res<()> {
    let tmp = path.with_extension("mp4.parziale");
    let r = write(&tmp, s, audio, p).and_then(|_| std::fs::rename(&tmp, path).ctx("Il video non si salva"));
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}
fn write(path: &Path, s: &mut Scene, audio: &Stereo, p: Prog) -> Res<()> {
    let bad = |e: &dyn std::fmt::Display| format!("Il video non si scrive: {e}");
    let films = std::mem::take(&mut s.films);
    let mut paint = Painter::new(s, films)?;
    let total = ((paint.lead + s.dur + paint.tail) * FPS as f64).ceil() as usize;
    // Il decodificatore AAC restituisce il suono 1024 campioni dopo: si parte altrettanto prima
    p(0., "Preparo l'audio del video")?;
    let skip = rust_motion_aacenc::PRIMING_SAMPLES as i64 - (paint.lead * SR as f64).round() as i64;
    let len = total * SR / FPS;
    let fade = SR / 20;
    let x: Vec<f32> = (0..len as i64).flat_map(|i| {
        let k = i + skip;
        let g = if k < 0 || k as usize >= audio.len() { return [0., 0.] } else { (k as f32 / 200.).min(1.) * ((audio.len() - k as usize) as f32 / fade as f32).min(1.) };
        [audio.l[k as usize] * g, audio.r[k as usize] * g]
    }).collect();
    let mut aac = rust_motion_aacenc::AacEncoder::new(SR as u32, 2, 320_000).map_err(|e| bad(&e))?;
    let mut sound = aac.encode_interleaved_f32(&x).map_err(|e| bad(&e))?;
    sound.extend(aac.flush().map_err(|e| bad(&e))?);
    drop(x);

    let cfg = encoder::EncoderConfig::new()
        .bitrate(encoder::BitRate::from_bps(7_000_000))
        .max_frame_rate(encoder::FrameRate::from_hz(FPS as f32))
        .rate_control_mode(encoder::RateControlMode::Quality)
        .skip_frames(false)
        .complexity(encoder::Complexity::Medium)
        .intra_frame_period(encoder::IntraFramePeriod::from_num_frames(2 * FPS as u32))
        .num_threads(std::thread::available_parallelism().map_or(2, |n| n.get().min(8)) as u16)
        .vui(encoder::VuiConfig::bt709());
    let mut enc = encoder::Encoder::with_api_config(OpenH264API::from_source(), cfg).map_err(|e| bad(&e))?;
    let mut yuv = Yuv { y: vec![0; W * H], u: vec![0; W * H / 4], v: vec![0; W * H / 4] };
    let file = std::io::BufWriter::new(std::fs::File::create(path).ctx("Il video non si scrive")?);
    let brand = |b: &str| b.parse::<mp4::FourCC>().map_err(|e| bad(&e));
    let conf = mp4::Mp4Config { major_brand: brand("isom")?, minor_version: 512, compatible_brands: vec![brand("isom")?, brand("iso2")?, brand("avc1")?, brand("mp41")?], timescale: 1000 };
    let mut out = mp4::Mp4Writer::write_start(file, &conf).map_err(|e| bad(&e))?;
    let mut sound = sound.into_iter().enumerate().peekable();
    const TICK: u32 = 512;
    for i in 0..total {
        if i % 8 == 0 {
            p(0.02 + 0.97 * i as f32 / total as f32, "Disegno il video")?;
        }
        let t = i as f64 / FPS as f64;
        yuv.read(paint.frame(t - paint.lead));
        let bits = enc.encode_at(&&yuv, openh264::Timestamp::from_millis((t * 1000.) as u64)).map_err(|e| bad(&e))?;
        let (mut data, mut sps, mut pps) = (vec![], vec![], vec![]);
        for l in (0..bits.num_layers()).filter_map(|l| bits.layer(l)) {
            for n in (0..l.nal_count()).filter_map(|n| l.nal_unit(n)) {
                let n = &n[n.iter().position(|b| *b == 1).map_or(0, |k| k + 1)..];
                match n.first().map(|b| b & 31) {
                    Some(7) => sps = n.to_vec(),
                    Some(8) => pps = n.to_vec(),
                    Some(_) => {
                        data.extend((n.len() as u32).to_be_bytes());
                        data.extend(n);
                    }
                    None => {}
                }
            }
        }
        let key = matches!(bits.frame_type(), encoder::FrameType::IDR | encoder::FrameType::I);
        if i == 0 {
            out.add_track(&mp4::MediaConfig::AvcConfig(mp4::AvcConfig { width: W as u16, height: H as u16, seq_param_set: sps, pic_param_set: pps }).into_track(TICK * FPS as u32)).map_err(|e| bad(&e))?;
            out.add_track(&mp4::MediaConfig::AacConfig(mp4::AacConfig { bitrate: 320_000, profile: mp4::AudioObjectType::AacLowComplexity, freq_index: mp4::SampleFreqIndex::Freq44100, chan_conf: mp4::ChannelConfig::Stereo }).into_track(SR as u32)).map_err(|e| bad(&e))?;
        }
        if data.is_empty() {
            return Err("Il video non si scrive: un fotogramma è vuoto.".into());
        }
        out.write_sample(1, &mp4::Mp4Sample { start_time: i as u64 * TICK as u64, duration: TICK, rendering_offset: 0, is_sync: key, bytes: data.into() }).map_err(|e| bad(&e))?;
        // Suono e immagini alternati, così il video parte subito anche da una chiavetta
        while let Some((k, a)) = sound.next_if(|(k, _)| i + 1 == total || k * 1024 * FPS <= (i + 1) * SR) {
            out.write_sample(2, &mp4::Mp4Sample { start_time: k as u64 * 1024, duration: 1024, rendering_offset: 0, is_sync: true, bytes: a.data.into() }).map_err(|e| bad(&e))?;
        }
    }
    out.write_end().map_err(|e| bad(&e))?;
    std::io::Write::flush(&mut out.into_writer()).ctx("Il video non si scrive")?;
    p(1., "Pronto")
}

trait IntoTrack {
    fn into_track(self, timescale: u32) -> mp4::TrackConfig;
}
impl IntoTrack for mp4::MediaConfig {
    fn into_track(self, timescale: u32) -> mp4::TrackConfig {
        mp4::TrackConfig { timescale, language: "ita".into(), ..mp4::TrackConfig::from(self) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::lyrics::Word;
    fn scene() -> Scene {
        let line = |a: f64, t: &str| {
            let w: Vec<&str> = t.split(' ').collect();
            let d = 2. / w.len() as f64;
            Line { start: a, end: a + 2., words: w.iter().enumerate().map(|(i, x)| Word { start: a + i as f64 * d, end: a + (i + 1) as f64 * d, text: x.to_string() }).collect(), ..Default::default() }
        };
        Scene {
            title: "Prova".into(), artist: "Nessuno".into(), singer: "Anna".into(),
            lines: vec![line(1., "Perché la città è già qui"), line(3.5, "un verso davvero lunghissimo che da solo non potrebbe mai stare tutto quanto su una riga sola"), line(6., "fine")],
            guide: vec![Note { start: 1., end: 2.8, midi: 60., to: 60., edited: false }], score: Some(88), dur: 8.5, ..Default::default()
        }
    }
    #[test]
    fn disegna_testo_e_note() {
        let s = scene();
        let mut p = Painter::new(&s, vec![]).unwrap();
        assert_eq!((p.rows[0].0.len(), p.rows[1].0.len()), (1, 2));
        assert!(p.rows.iter().all(|r| r.1 >= 40.));
        let gold = |f: &[u8]| f[..LANE * W * 3].chunks_exact(3).filter(|c| *c == GOLD).count();
        // L'oro avanza con il canto
        let v: Vec<usize> = [1.05, 1.6, 2.2, 2.95].iter().map(|t| gold(p.frame(*t))).collect();
        assert!(v.windows(2).all(|w| w[0] < w[1]), "{v:?}");
        for t in [-9., -p.lead, 0., 4., 7., 9., 14., 99.] {
            p.frame(t);
        }
    }
    #[test]
    fn duetto_con_la_webcam() {
        let d = tempfile::tempdir().unwrap();
        let film = |part: u8| {
            let f = d.path().join(format!("{part}.cam"));
            crate::engine::cam::tests::fake(&f, 0., 270);
            Film { part, reels: [(1, Reel::open(&f).unwrap())].into(), shots: vec![crate::engine::project::Shot { file: 1, from: 0., to: 9. }], late: 0. }
        };
        let mut s = scene();
        (s.lines[1].who, s.lines[2].who) = (1, 2);
        s.duet = Some([("Anna".into(), Some(80)), ("Marco".into(), Some(70))]);
        let mut p = Painter::new(&s, vec![film(0), film(1)]).unwrap();
        let count = |f: &[u8], c: Rgb| f[..(H - 150) * W * 3].chunks_exact(3).filter(|x| *x == c).count();
        // Il primo canta in oro, il secondo in menta; dietro c'è la webcam e non lo sfondo
        let a = p.frame(2.5).to_vec();
        assert!(count(&a, GOLD) > 500 && count(&a, MINT) == 0);
        let b = p.frame(5.).to_vec();
        assert!(count(&b, MINT) > 500 && count(&b, GOLD) == 0);
        assert!(count(&b, BG) < 100, "{}", count(&b, BG));
        for t in [-p.lead, 6.5, 8., 11., 20.] {
            p.frame(t);
        }
    }
    #[test]
    fn colori_del_video() {
        let mut y = Yuv { y: vec![0; W * H], u: vec![0; W * H / 4], v: vec![0; W * H / 4] };
        y.read(&vec![255; W * H * 3]);
        assert_eq!((y.y[9], y.u[9], y.v[9]), (235, 128, 128));
        y.read(&[255, 0, 0].repeat(W * H));
        assert_eq!((y.y[9], y.u[9], y.v[9]), (63, 102, 240));
    }
}
