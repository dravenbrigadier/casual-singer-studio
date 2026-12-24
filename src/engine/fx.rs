//! Banco: equalizzazione, dinamica, ambiente, livelli e master.
use super::{
    dsp::{median, undb, Biquad, Stereo, Stft},
    SR,
};
use serde::{Deserialize, Serialize};

/// Regolazioni della voce. Le manopole vanno da 0 a 1, i volumi sono in dB.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Mix {
    pub denoise: f32,
    pub dereverb: f32,
    /// Quanto il timbro si avvicina a quello della voce originale
    pub tone: f32,
    pub level: f32,
    pub comp: f32,
    pub deess: f32,
    pub warm: f32,
    pub air: f32,
    pub reverb: f32,
    /// Uno di `SPACES`
    pub space: String,
    pub echo: f32,
    /// Raddoppio: due copie appena sfasate ai lati
    pub wide: f32,
    /// Presenza: la voce davanti, compatta
    pub push: f32,
    /// Voce al telefono
    pub thin: f32,
    pub voice_db: f32,
    pub base_db: f32,
    pub choir_db: f32,
    /// Volume finale, in LUFS
    pub loud: f32,
}
impl Default for Mix {
    fn default() -> Self {
        Mix { denoise: 0.5, dereverb: 0., tone: 0.4, level: 0.6, comp: 0.5, deess: 0.4, warm: 0.25, air: 0.25, reverb: 0.3, space: "piastra".into(), echo: 0.1, wide: 0., push: 0., thin: 0., voice_db: 0., base_db: 0., choir_db: 0., loud: -14. }
    }
}

/// Lo spazio attorno alla voce: quello che uno stile cambia, e che nei ritornelli può essere diverso.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Look {
    pub reverb: f32,
    pub space: String,
    pub echo: f32,
    pub warm: f32,
    pub wide: f32,
    pub push: f32,
    pub thin: f32,
}
impl Look {
    fn on(&self, m: &Mix) -> Mix {
        Mix { reverb: self.reverb, space: self.space.clone(), echo: self.echo, warm: self.warm, wide: self.wide, push: self.push, thin: self.thin, ..m.clone() }
    }
}

const BANDS: [f32; 15] = [125., 180., 250., 355., 500., 710., 1000., 1400., 2000., 2800., 4000., 5600., 8000., 10500., 13500.];
/// Spettro medio delle parti cantate, in dB per banda.
fn tone_of(x: &[f32]) -> Option<[f32; 15]> {
    let st = Stft::new(4096, 4096);
    let s = st.forward(x);
    let b = st.bins();
    let e: Vec<f32> = s.chunks(b).map(|f| f.iter().map(|v| v.norm_sqr()).sum::<f32>()).collect();
    let top = e.iter().fold(0f32, |a, v| a.max(*v));
    let mut acc = [0f32; 15];
    let mut n = 0;
    for (f, e) in s.chunks(b).zip(&e) {
        if *e < top * 0.003 || *e <= 0. {
            continue;
        }
        n += 1;
        for (o, c) in acc.iter_mut().zip(BANDS) {
            let k = |h: f32| ((h * 4096. / SR as f32) as usize).min(b - 1);
            let (l, r) = (k(c / 1.19), k(c * 1.19));
            *o += f[l..=r].iter().map(|v| v.norm_sqr()).sum::<f32>() / e;
        }
    }
    (n > 10).then(|| acc.map(|v| 10. * (v / n as f32 + 1e-7).log10()))
}

/// Avvicina il timbro a quello di riferimento, al massimo di 6 dB per banda.
fn match_tone(x: &mut [f32], guide: Option<&[f32]>, amount: f32) {
    // Senza la voce originale: equilibrio tipico di una voce in primo piano
    const TYPICAL: [f32; 15] = [-17., -11., -8., -7., -6.5, -8., -10.5, -13., -15., -16., -18.5, -21.5, -24., -28., -34.];
    let Some(me) = tone_of(x) else { return };
    let want = guide.and_then(tone_of).unwrap_or(TYPICAL);
    let mut d: Vec<f32> = want.iter().zip(&me).map(|(a, b)| a - b).collect();
    let mean = d[2..12].iter().sum::<f32>() / 10.;
    d.iter_mut().for_each(|v| *v -= mean);
    // Agli estremi la voce originale può essere povera per colpa della separazione
    d[14] = d[14].clamp(-3., 3.);
    let sm: Vec<f32> = (0..15usize).map(|i| (d[i.saturating_sub(1)] + 2. * d[i] + d[(i + 1).min(14)]) / 4.).collect();
    for (c, g) in BANDS.iter().zip(&sm) {
        let g = (g * 0.8).clamp(-6., 6.) * amount;
        if g.abs() > 0.2 {
            Biquad::peak(*c, 1.6, g).all(x);
        }
    }
}

/// Mano sul fader: porta le frasi piano e forti verso lo stesso livello.
fn ride(x: &mut [f32], amount: f32) {
    let hop = 882;
    let lev = super::dsp::level_track(x, hop);
    let top = lev.iter().fold(-120f32, |a, b| a.max(*b));
    let on = |v: f32| v > top - 32.;
    let mut act: Vec<f32> = lev.iter().copied().filter(|v| on(*v)).collect();
    if act.is_empty() {
        return;
    }
    let mid = median(&mut act);
    // Media su 600 ms delle sole parti cantate
    let r = 15usize;
    let mut g: Vec<f32> = vec![];
    let mut last = 0.;
    for i in 0..lev.len() {
        let w: Vec<f32> = lev[i.saturating_sub(r)..(i + r + 1).min(lev.len())].iter().copied().filter(|v| on(*v)).collect();
        if w.len() >= 6 {
            last = ((mid - w.iter().sum::<f32>() / w.len() as f32) * amount).clamp(-7., 7.);
        }
        g.push(last);
    }
    let s: Vec<f32> = (0..g.len()).map(|i| { let w = &g[i.saturating_sub(8)..(i + 9).min(g.len())]; w.iter().sum::<f32>() / w.len() as f32 }).collect();
    for (i, v) in x.iter_mut().enumerate() {
        let p = i as f32 / hop as f32;
        let k = p as usize;
        let (a, b) = (s[k], s[(k + 1).min(s.len() - 1)]);
        *v *= undb(a + (b - a) * (p - k as f32));
    }
}

fn coef(ms: f32) -> f32 {
    1. - (-1000. / (ms * SR as f32)).exp()
}

/// Compressore con soglia relativa al livello medio della voce.
fn compress(x: &mut [f32], amount: f32) {
    let lev = super::dsp::level_track(x, 882);
    let top = lev.iter().fold(-120f32, |a, b| a.max(*b));
    let mut act: Vec<f32> = lev.into_iter().filter(|v| *v > top - 30.).collect();
    if act.is_empty() || top < -80. {
        return;
    }
    let thr = median(&mut act) - 7. * amount;
    let ratio = 1. + 3. * amount;
    let (ka, kr, kd) = (coef(6.), coef(110.), coef(4.));
    let (mut p, mut g) = (0f32, 0f32);
    for v in x.iter_mut() {
        p += kd * (*v * *v - p);
        let over = 10. * p.max(1e-12).log10() - thr;
        // Ginocchio morbido di 8 dB
        let o = if over < -4. { 0. } else if over > 4. { over } else { (over + 4.).powi(2) / 16. };
        let want = -o * (1. - 1. / ratio);
        g += if want < g { ka } else { kr } * (want - g);
        *v *= undb(g);
    }
}

/// Attenua le sibilanti solo quando superano il resto della voce.
fn deess(x: &mut [f32], amount: f32) {
    let (mut a, mut b) = (Biquad::lowpass(5200., 0.707), Biquad::bandpass(7200., 0.9));
    let (kf, ks, kg, kr) = (coef(3.), coef(40.), coef(1.5), coef(35.));
    let (mut hi, mut all, mut g) = (0f32, 0f32, 0f32);
    let thr = -7. - 9. * amount;
    for v in x.iter_mut() {
        let low = a.run(*v);
        let s = b.run(*v);
        hi += kf * (s * s - hi);
        all += if *v * *v > all { kf } else { ks } * (*v * *v - all);
        let r = 10. * ((hi + 1e-12) / (all + 1e-9)).log10();
        let want = -((r - thr).max(0.) * 0.9).min(12. * amount);
        g += if want < g { kg } else { kr } * (want - g);
        *v = low + (*v - low) * undb(g);
    }
}

/// Riverbero a otto linee con matrice di Hadamard.
pub const SPACES: [&str; 4] = ["stanza", "piastra", "sala", "freeverb"];

pub enum Reverb {
    Net(Net),
    Free(Freeverb),
}
impl Reverb {
    pub fn new(space: &str) -> Self {
        Reverb::at(space, SR)
    }
    /// Alla frequenza della scheda audio, per il ritorno in cuffia.
    pub fn at(space: &str, rate: usize) -> Self {
        if space == "freeverb" { Reverb::Free(Freeverb::new(rate)) } else { Reverb::Net(Net::new(space, rate)) }
    }
    #[inline]
    pub fn run(&mut self, x: f32) -> (f32, f32) {
        match self {
            Reverb::Net(r) => r.run(x),
            Reverb::Free(r) => r.run(x),
        }
    }
}

/// Freeverb, l'algoritmo di pubblico dominio di Jezar at Dreampoint: otto filtri a pettine e quattro passa-tutto per lato.
pub struct Freeverb {
    comb: [Vec<(Vec<f32>, usize, f32)>; 2],
    pass: [Vec<(Vec<f32>, usize)>; 2],
}
impl Freeverb {
    pub fn new(rate: usize) -> Self {
        let n = |k: usize, side: usize| ((k + side * 23) as f32 * rate as f32 / 44100.) as usize;
        let comb = |s| [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617].iter().map(|k| (vec![0.; n(*k, s)], 0, 0.)).collect();
        let pass = |s| [556, 441, 341, 225].iter().map(|k| (vec![0.; n(*k, s)], 0)).collect();
        Freeverb { comb: [comb(0), comb(1)], pass: [pass(0), pass(1)] }
    }
    #[inline]
    pub fn run(&mut self, x: f32) -> (f32, f32) {
        // Stanza 0,8 e smorzamento 0,35 nella scala originale
        const ROOM: f32 = 0.8 * 0.28 + 0.7;
        const DAMP: f32 = 0.35 * 0.4;
        let mut o = [0f32; 2];
        for (c, y) in self.comb.iter_mut().zip(&mut o) {
            for (b, i, lp) in c.iter_mut() {
                let v = b[*i];
                *lp = v * (1. - DAMP) + *lp * DAMP;
                b[*i] = x * 0.031 + *lp * ROOM + 1e-20;
                *i = (*i + 1) % b.len();
                *y += v;
            }
        }
        for (p, y) in self.pass.iter_mut().zip(&mut o) {
            for (b, i) in p.iter_mut() {
                let v = b[*i];
                b[*i] = *y + v * 0.5;
                *i = (*i + 1) % b.len();
                *y = v - *y;
            }
        }
        (o[0], o[1])
    }
}

pub struct Net {
    line: Vec<Vec<f32>>,
    at: [usize; 8],
    lp: [f32; 8],
    fb: [f32; 8],
    damp: f32,
    pre: Vec<f32>,
    pi: usize,
    diff: Vec<(Vec<f32>, usize)>,
}
impl Net {
    pub fn new(space: &str, rate: usize) -> Self {
        let q = rate as f32 / SR as f32;
        let (size, secs, damp, pre) = match space {
            "stanza" => (0.45, 0.6, 0.45, 0.004),
            "sala" => (1.35, 2.6, 0.62, 0.035),
            _ => (0.85, 1.6, 0.35, 0.018),
        };
        let base = [1031, 1327, 1523, 1801, 2053, 2311, 2593, 2857];
        let line: Vec<Vec<f32>> = base.iter().map(|n| vec![0.; (*n as f32 * size * q) as usize | 1]).collect();
        let mut fb = [0.; 8];
        for (f, l) in fb.iter_mut().zip(&line) {
            *f = 10f32.powf(-3. * l.len() as f32 / rate as f32 / secs);
        }
        Net { line, at: [0; 8], lp: [0.; 8], fb, damp, pre: vec![0.; ((pre * rate as f32) as usize).max(1)], pi: 0, diff: [142, 107, 379, 277].iter().map(|n| (vec![0.; (*n as f32 * q) as usize], 0)).collect() }
    }
    #[inline]
    pub fn run(&mut self, x: f32) -> (f32, f32) {
        let mut v = std::mem::replace(&mut self.pre[self.pi], x);
        self.pi = (self.pi + 1) % self.pre.len();
        for (b, i) in self.diff.iter_mut() {
            let d = b[*i];
            let y = d - 0.65 * v;
            b[*i] = v + 0.65 * y + 1e-20;
            *i = (*i + 1) % b.len();
            v = y;
        }
        let mut o = [0f32; 8];
        for i in 0..8 {
            o[i] = self.line[i][self.at[i]];
            self.lp[i] += (1. - self.damp) * (o[i] - self.lp[i]);
        }
        let mut h = self.lp;
        for s in [1, 2, 4] {
            for i in 0..8 {
                if i & s == 0 {
                    let (a, b) = (h[i], h[i | s]);
                    (h[i], h[i | s]) = (a + b, a - b);
                }
            }
        }
        for i in 0..8 {
            let k = self.at[i];
            self.line[i][k] = v * 0.35 + h[i] * 0.353_553_4 * self.fb[i];
            self.at[i] = (k + 1) % self.line[i].len();
        }
        (o[0] - o[2] + o[4] - o[6], o[1] - o[3] + o[5] - o[7])
    }
}

/// Catena completa della voce: da mono asciutto a stereo pronto per il banco.
/// `other`: uno spazio diverso per alcuni tratti, in secondi. Le code proseguono oltre il confine.
pub fn voice(x: &[f32], m: &Mix, other: Option<(&Look, &[(f64, f64)])>, guide: Option<&[f32]>, bpm: f32) -> Stereo {
    let v = shape(x, m, guide);
    let Some((look, spans)) = other.filter(|o| !o.1.is_empty()) else { return space(v, m, bpm) };
    let f = SR as f32 * 0.06;
    let mut b = vec![0f32; v.len()];
    for (s, e) in spans {
        let (s, e) = ((s * SR as f64) as i64, (e * SR as f64) as i64);
        for i in (s - f as i64).max(0)..(e + f as i64).min(v.len() as i64) {
            let g = ((i - s) as f32 / f + 0.5).min((e - i) as f32 / f + 0.5).clamp(0., 1.);
            b[i as usize] = b[i as usize].max(g);
        }
    }
    let a: Vec<f32> = v.iter().zip(&b).map(|(v, g)| v * (1. - g)).collect();
    b.iter_mut().zip(&v).for_each(|(g, v)| *g *= v);
    let mut o = space(a, m, bpm);
    o.add(&space(b, &look.on(m), bpm), 1.);
    o
}
/// Timbro e dinamica: la voce in primo piano, sempre allo stesso volume.
fn shape(x: &[f32], m: &Mix, guide: Option<&[f32]>) -> Vec<f32> {
    let mut v = x.to_vec();
    Biquad::highpass(85., 0.707).all(&mut v);
    Biquad::highpass(60., 0.707).all(&mut v);
    if m.tone > 0.01 {
        match_tone(&mut v, guide, m.tone);
    }
    if m.level > 0.01 {
        ride(&mut v, m.level);
    }
    if m.deess > 0.01 {
        deess(&mut v, m.deess);
    }
    if m.comp > 0.01 {
        compress(&mut v, m.comp);
    }
    let l = loudness(&Stereo::from_mono(&v));
    if l > -70. {
        let g = undb(-20. - l);
        v.iter_mut().for_each(|s| *s *= g);
    }
    v
}
/// Colore e ambiente attorno alla voce.
fn space(mut v: Vec<f32>, m: &Mix, bpm: f32) -> Stereo {
    // Chi cambia il suono non deve cambiarne il volume
    let level = |v: &[f32]| loudness(&Stereo::from_mono(v));
    let was = if m.push > 0.01 || m.thin > 0.01 { level(&v) } else { -99. };
    if m.push > 0.01 {
        let mut y = v.clone();
        compress(&mut y, 1.);
        Biquad::peak(3200., 0.8, 5.).all(&mut y);
        let k = 0.75 * m.push;
        v.iter_mut().zip(&y).for_each(|(a, b)| *a += (b - *a) * k);
    }
    if m.thin > 0.01 {
        let mut y = v.clone();
        for _ in 0..2 {
            Biquad::highpass(420., 0.8).all(&mut y);
            Biquad::lowpass(3100., 0.8).all(&mut y);
        }
        y.iter_mut().for_each(|s| *s = (*s * 5.).tanh() * 0.24);
        v.iter_mut().zip(&y).for_each(|(a, b)| *a += (b - *a) * m.thin.min(1.));
    }
    if was > -70. {
        let g = undb((was - level(&v)).clamp(-12., 18.));
        v.iter_mut().for_each(|s| *s *= g);
    }
    if m.warm > 0.01 {
        // Saturazione da nastro: armoniche pari e dispari, livello compensato
        let d = 1. + 3.5 * m.warm;
        let (bias, n) = (0.12 * m.warm, 1. / d);
        let off = (bias).tanh();
        v.iter_mut().for_each(|s| *s += m.warm.min(1.) * (((*s * d + bias).tanh() - off) * n - *s));
        Biquad::highpass(25., 0.707).all(&mut v);
    }
    if m.air > 0.01 {
        Biquad::high_shelf(9000., 5. * m.air).all(&mut v);
    }
    let mut o = Stereo::from_mono(&v);
    if m.wide > 0.01 {
        let mut y = v.clone();
        Biquad::highpass(220., 0.707).all(&mut y);
        let g = 0.55 * m.wide.min(1.);
        // Ritardi che respirano piano, diversi ai due lati
        for (c, (ms, hz)) in [(&mut o.l, (13., 0.61)), (&mut o.r, (21., 0.47))] {
            for (i, s) in c.iter_mut().enumerate() {
                let d = (ms + 1.6 * (std::f64::consts::TAU * hz * i as f64 / SR as f64).sin()) * SR as f64 / 1000.;
                let k = i as f64 - d;
                if k >= 1. {
                    let (j, q) = (k as usize, k.fract() as f32);
                    *s += g * (y[j] * (1. - q) + y[(j + 1).min(i)] * q);
                }
            }
        }
        o.gain(1. / (1. + 0.6 * g * g).sqrt());
    }
    if m.reverb > 0.01 {
        let mut r = Reverb::new(&m.space);
        let (mut hp, mut lp) = (Biquad::highpass(220., 0.707), Biquad::lowpass(8500., 0.707));
        let g = 0.42 * m.reverb.powf(1.3);
        for i in 0..v.len() {
            let (a, b) = r.run(lp.run(hp.run(v[i])));
            o.l[i] += a * g;
            o.r[i] += b * g;
        }
    }
    if m.echo > 0.01 {
        // Eco a tempo: un ottavo puntato, alternato tra i due lati
        let d = ((60. / bpm.clamp(50., 200.) * 0.75) * SR as f32) as usize;
        let (mut a, mut b) = (vec![0f32; d], vec![0f32; d]);
        let (mut l1, mut l2, mut hp) = (Biquad::lowpass(3200., 0.707), Biquad::lowpass(3200., 0.707), Biquad::highpass(300., 0.707));
        let (mut e, k) = (0f32, coef(180.));
        for i in 0..v.len() {
            let j = i % d;
            let (p, q) = (a[j], b[j]);
            a[j] = hp.run(v[i]) + 0.32 * l1.run(q);
            b[j] = l2.run(p);
            // Mentre si canta l'eco si abbassa, nelle pause emerge
            e += k * (v[i].abs() - e);
            let g = 0.5 * m.echo * (1. - (e * 9.).min(0.65));
            o.l[i] += p * g * 0.9 + q * g * 0.25;
            o.r[i] += q * g * 0.9 + p * g * 0.25;
        }
    }
    o
}

/// Cori: ogni voce al suo posto nello stereo, tutte dietro alla principale.
pub fn choir(parts: &[(Vec<f32>, f32, f32)], n: usize) -> Stereo {
    let mut o = Stereo::zeros(n);
    let mut r = Reverb::new("sala");
    let mut send = vec![0f32; n];
    for (x, g, pan) in parts {
        let mut v = x.clone();
        v.resize(n, 0.);
        Biquad::highpass(180., 0.707).all(&mut v);
        Biquad::high_shelf(6000., -3.).all(&mut v);
        compress(&mut v, 0.7);
        let l = loudness(&Stereo::from_mono(&v));
        let k = if l > -70. { undb(-24. - l) } else { 0. } * g;
        let a = (pan.clamp(-1., 1.) + 1.) * std::f32::consts::FRAC_PI_4;
        let (gl, gr) = (a.cos() * 1.414 * k, a.sin() * 1.414 * k);
        for i in 0..n {
            o.l[i] += v[i] * gl;
            o.r[i] += v[i] * gr;
            send[i] += v[i] * k;
        }
    }
    for i in 0..n {
        let (a, b) = r.run(send[i]);
        o.l[i] += a * 0.14;
        o.r[i] += b * 0.14;
    }
    o
}

/// Volume percepito (ITU-R BS.1770, con doppia soglia), in LUFS.
pub fn loudness(s: &Stereo) -> f32 {
    let sr = SR as f64;
    // Filtri K ricalcolati per 44,1 kHz
    let shelf = {
        let (f, g, q) = (1681.974450955533, 3.999843853973347, 0.7071752369554196);
        let k = (std::f64::consts::PI * f / sr).tan();
        let vh = 10f64.powf(g / 20.);
        let vb = vh.powf(0.4996667741545416);
        let a = 1. + k / q + k * k;
        ([(vh + vb * k / q + k * k) / a, 2. * (k * k - vh) / a, (vh - vb * k / q + k * k) / a], [2. * (k * k - 1.) / a, (1. - k / q + k * k) / a])
    };
    let hp = {
        let (f, q) = (38.13547087602444, 0.5003270373238773);
        let k = (std::f64::consts::PI * f / sr).tan();
        let a = 1. + k / q + k * k;
        ([1., -2., 1.], [2. * (k * k - 1.) / a, (1. - k / q + k * k) / a])
    };
    let hop = SR / 10;
    let mut e = vec![0f64; s.len() / hop];
    for ch in [&s.l, &s.r] {
        let mut z = [[0f64; 2]; 2];
        for (i, x) in ch.iter().enumerate().take(e.len() * hop) {
            let mut v = *x as f64;
            for (z, (b, a)) in z.iter_mut().zip([&shelf, &hp]) {
                let y = b[0] * v + z[0];
                z[0] = b[1] * v - a[0] * y + z[1];
                z[1] = b[2] * v - a[1] * y;
                v = y;
            }
            e[i / hop] += v * v / hop as f64;
        }
    }
    let bl: Vec<f64> = e.windows(4).map(|w| w.iter().sum::<f64>() / 4.).collect();
    let lk = |v: f64| -0.691 + 10. * v.max(1e-12).log10();
    let mean = |t: f64| {
        let v: Vec<f64> = bl.iter().copied().filter(|b| lk(*b) > t).collect();
        if v.is_empty() { None } else { Some(lk(v.iter().sum::<f64>() / v.len() as f64)) }
    };
    mean(-70.).and_then(|r| mean(r - 10.)).unwrap_or(-120.) as f32
}

/// Limitatore con anticipo di 4 ms: nessun picco oltre `ceil`.
pub fn limit(s: &mut Stereo, ceil: f32) {
    let look = SR * 4 / 1000;
    let n = s.len();
    let need: Vec<f32> = (0..n).map(|i| {
        // Stima dei picchi tra un campione e l'altro
        let pk = |x: &[f32]| { let a = x[i].abs(); if i + 1 < n && i > 0 && i + 2 < n { a.max((0.5625 * (x[i] + x[i + 1]) - 0.0625 * (x[i - 1] + x[i + 2])).abs()) } else { a } };
        (ceil / pk(&s.l).max(pk(&s.r)).max(1e-9)).min(1.)
    }).collect();
    // Minimo mobile su `look`, poi media mobile della stessa lunghezza
    let mut q: std::collections::VecDeque<usize> = Default::default();
    let mut mn = vec![1f32; n + look];
    for i in 0..n + look {
        if i < n {
            while q.back().is_some_and(|b| need[*b] >= need[i]) {
                q.pop_back();
            }
            q.push_back(i);
        }
        while q.front().is_some_and(|f| f + look < i) {
            q.pop_front();
        }
        mn[i] = q.front().map_or(1., |f| need[*f]);
    }
    let rel = coef(90.);
    let mut g = 1f32;
    for v in mn.iter_mut() {
        g = if *v < g { *v } else { g + rel * (*v - g) };
        *v = g;
    }
    let mut sum: f64 = look as f64;
    for i in 0..n {
        // mn[i + look] riassume i prossimi campioni; la media rende dolce l'attacco
        sum += mn[i + look] as f64 - if i == 0 { 1. } else { mn[i] as f64 };
        if i == 0 {
            sum = mn[1..=look].iter().map(|v| *v as f64).sum();
        }
        let k = ((sum / look as f64) as f32).min(need[i]);
        s.l[i] *= k;
        s.r[i] *= k;
    }
}

/// Livello della voce rispetto alla base: lo stesso rapporto del brano originale.
pub fn balance(base: &Stereo, guide: Option<&Stereo>) -> f32 {
    let b = loudness(base);
    let v = guide.map(loudness).filter(|v| *v > -45.).unwrap_or(b - 1.);
    (v - b).clamp(-7., 3.) + b
}

/// Master: colla leggera, volume finale e limitatore.
pub fn master(s: &mut Stereo, lufs: f32) {
    let l = loudness(s);
    if l < -70. {
        return;
    }
    s.gain(undb(-16. - l));
    let (ka, kr) = (coef(25.), coef(200.));
    let (mut p, mut g) = (0f32, 0f32);
    for i in 0..s.len() {
        let e = 0.5 * (s.l[i] * s.l[i] + s.r[i] * s.r[i]);
        p += coef(10.) * (e - p);
        let over = (10. * p.max(1e-12).log10() + 15.).max(0.);
        let want = -over * 0.4;
        g += if want < g { ka } else { kr } * (want - g);
        let k = undb(g);
        s.l[i] *= k;
        s.r[i] *= k;
    }
    // Il limitatore toglie un po' di volume: si ripete per arrivare all'obiettivo
    for _ in 0..3 {
        let l = loudness(s);
        if (lufs - l).abs() < 0.2 {
            break;
        }
        s.gain(undb(lufs - l));
        limit(s, undb(-1.2));
    }
    if s.peak() > undb(-1.1) {
        limit(s, undb(-1.2));
    }
}

/// Regolazioni iniziali scelte ascoltando la ripresa.
pub fn auto(x: &[f32], guide: Option<&[f32]>) -> Mix {
    let mut m = Mix::default();
    let lev = super::dsp::level_track(x, 882);
    let mut s = lev.clone();
    s.sort_by(|a, b| a.total_cmp(b));
    if s.len() < 20 {
        return m;
    }
    let q = |p: usize| s[(s.len() * p / 100).min(s.len() - 1)];
    // Rumore di fondo: il livello delle pause rispetto alle parti cantate
    let snr = q(85) - q(8);
    m.denoise = ((52. - snr) / 34.).clamp(0.12, 1.);
    // Eco della stanza: quanto tempo serve al suono per calare da -5 a -20 dB dopo ogni frase
    let mut fall = vec![];
    for i in 10..lev.len().saturating_sub(21) {
        let top = lev[i - 10..=i].iter().fold(-120f32, |a, b| a.max(*b));
        if top > q(70) - 6. && lev[i] >= top - 5. && lev[i + 1] < top - 5. {
            // Fino a -20 dB, o fino alla frase dopo: una coda che non fa in tempo a spegnersi è eco
            let up = (1..=20).find(|k| lev[i + k] > top - 4.).unwrap_or(21);
            match (1..up).find(|k| lev[i + k] < top - 20.) {
                Some(k) => fall.push(k as f32),
                None if up >= 8 => fall.push(up as f32),
                None => {}
            }
        }
    }
    if fall.len() >= 5 {
        m.dereverb = ((median(&mut fall) - 5.) / 8.).clamp(0., 0.6);
    }
    // Dinamica: più è ampia, più serve la mano sul fader
    let act: Vec<f32> = lev.iter().copied().filter(|v| *v > q(95) - 26.).collect();
    let mean = act.iter().sum::<f32>() / act.len().max(1) as f32;
    let sd = (act.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / act.len().max(1) as f32).sqrt();
    m.level = ((sd - 2.) / 6.).clamp(0.3, 0.9);
    m.comp = ((sd - 1.) / 9.).clamp(0.35, 0.75);
    if let Some(t) = tone_of(x) {
        let sib = t[11].max(t[12]) - t[6];
        m.deess = ((sib + 13.) / 14.).clamp(0.2, 0.9);
        m.air = ((-sib - 9.) / 22.).clamp(0.05, 0.5);
    }
    m.tone = if guide.is_some() { 0.5 } else { 0.35 };
    m
}

/// Somma finale. `voice` e `choir` hanno già il livello giusto (vedi `voice_gain`): qui contano i fader.
pub fn mixdown(base: &Stereo, voice: Option<&Stereo>, choir: Option<&Stereo>, m: &Mix) -> Stereo {
    let mut o = base.clone();
    o.gain(undb(m.base_db));
    if let Some(v) = voice {
        o.add(v, undb(m.voice_db));
    }
    if let Some(c) = choir {
        o.add(c, undb(m.choir_db));
    }
    master(&mut o, m.loud);
    o
}
/// Guadagno che porta la voce al posto giusto nella base.
pub fn voice_gain(base: &Stereo, guide: Option<&Stereo>, voice: &Stereo) -> f32 {
    let l = loudness(voice);
    if l < -70. { 0. } else { undb(balance(base, guide) - l) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{dsp::{db, rms}, melody::tone};
    #[test]
    fn volume_percepito() {
        // Riferimento EBU: 1 kHz stereo a -23 dBFS di picco = -23 LUFS
        let x: Vec<f32> = (0..SR * 5).map(|i| (std::f32::consts::TAU * 1000. * i as f32 / SR as f32).sin() * undb(-23.)).collect();
        let l = loudness(&Stereo::from_mono(&x));
        assert!((l + 23.).abs() < 0.1, "{l}");
    }
    #[test]
    fn limitatore() {
        let mut x = tone(60., SR);
        for i in (5000..40000).step_by(7000) {
            x[i] = 2.5;
        }
        let mut s = Stereo::from_mono(&x);
        limit(&mut s, 0.5);
        assert!(s.peak() <= 0.5001);
        assert!((s.l[2000] - x[2000]).abs() < 1e-4);
    }
    #[test]
    fn master_al_volume_giusto() {
        let mut s = Stereo::from_mono(&(0..SR * 6).map(|i| tone(50., 1)[0] + (i as f32 * 0.03).sin() * (0.2 + 0.15 * (i as f32 * 0.0005).sin()) + (i as f32 * 0.31).sin() * 0.1).collect::<Vec<_>>());
        master(&mut s, -14.);
        assert!((loudness(&s) + 14.).abs() < 0.6, "{}", loudness(&s));
        assert!(s.peak() < undb(-1.));
    }
    #[test]
    fn riverbero_si_spegne() {
        for sp in SPACES {
            let mut r = Reverb::new(sp);
            let y: Vec<f32> = (0..SR * 4).map(|i| r.run(if i == 0 { 1. } else { 0. }).0).collect();
            assert!(rms(&y[1000..10000]) > 1e-4);
            // Tutti gli ambienti hanno più o meno lo stesso peso
            eprintln!("{sp}: energia {:.1} dB", db((y.iter().map(|v| v * v).sum::<f32>()).sqrt()));
            assert!(db(rms(&y[SR * 3..])) < db(rms(&y[2000..10000])) - 40., "{sp}");
        }
    }
    #[test]
    fn riconosce_la_stanza() {
        // Frasi asciutte, poi le stesse con un riverbero lungo
        let x: Vec<f32> = (0..SR * 12).map(|i| { let t = i as f32 / SR as f32 % 0.8; (i as f32 * 0.04).sin() * 0.3 * if t < 0.4 { 1. } else { (-(t - 0.4) * 60.).exp() } }).collect();
        let mut r = Reverb::new("sala");
        let y: Vec<f32> = x.iter().map(|v| v + 0.9 * r.run(*v).0).collect();
        assert!(auto(&x, None).dereverb < 0.05, "{}", auto(&x, None).dereverb);
        assert!(auto(&y, None).dereverb > 0.2, "{}", auto(&y, None).dereverb);
    }
    #[test]
    fn catena_sempre_finita() {
        let mut x = tone(57., SR * 2);
        x.extend(vec![0.; SR]);
        let v = voice(&x, &Mix { echo: 1., reverb: 1., warm: 1., comp: 1., air: 1., deess: 1., level: 1., ..Default::default() }, None, None, 120.);
        assert!(v.l.iter().chain(&v.r).all(|s| s.is_finite()) && v.peak() < 2.);
        assert!(voice(&vec![0.; SR], &Mix::default(), None, None, 120.).peak() < 1e-6);
    }
}
