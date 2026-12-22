//! Mattoni comuni: stereo, ricampionamento, STFT, filtri.
use super::SR;
use realfft::{num_complex::Complex32, ComplexToReal, RealFftPlanner, RealToComplex};
use std::f32::consts::PI;
use std::sync::Arc;

#[derive(Clone, Default, Debug)]
pub struct Stereo {
    pub l: Vec<f32>,
    pub r: Vec<f32>,
}
impl Stereo {
    pub fn new(l: Vec<f32>, r: Vec<f32>) -> Self {
        debug_assert_eq!(l.len(), r.len());
        Stereo { l, r }
    }
    pub fn zeros(n: usize) -> Self {
        Stereo { l: vec![0.; n], r: vec![0.; n] }
    }
    pub fn from_mono(m: &[f32]) -> Self {
        Stereo { l: m.to_vec(), r: m.to_vec() }
    }
    pub fn len(&self) -> usize {
        self.l.len()
    }
    pub fn is_empty(&self) -> bool {
        self.l.is_empty()
    }
    pub fn mono(&self) -> Vec<f32> {
        self.l.iter().zip(&self.r).map(|(a, b)| 0.5 * (a + b)).collect()
    }
    pub fn resize(&mut self, n: usize) {
        self.l.resize(n, 0.);
        self.r.resize(n, 0.);
    }
    /// self += o * g, partendo da `at`.
    pub fn add(&mut self, o: &Stereo, g: f32) {
        for (a, b) in self.l.iter_mut().zip(&o.l) {
            *a += b * g;
        }
        for (a, b) in self.r.iter_mut().zip(&o.r) {
            *a += b * g;
        }
    }
    pub fn gain(&mut self, g: f32) {
        self.l.iter_mut().chain(self.r.iter_mut()).for_each(|x| *x *= g);
    }
    pub fn peak(&self) -> f32 {
        self.l.iter().chain(&self.r).fold(0., |m, x| m.max(x.abs()))
    }
}

pub fn db(g: f32) -> f32 {
    20. * g.max(1e-9).log10()
}
pub fn undb(d: f32) -> f32 {
    10f32.powf(d / 20.)
}
pub fn rms(x: &[f32]) -> f32 {
    if x.is_empty() {
        return 0.;
    }
    (x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len() as f64).sqrt() as f32
}
pub fn hz_midi(f: f32) -> f32 {
    69. + 12. * (f.max(1.) / 440.).log2()
}
pub fn midi_hz(m: f32) -> f32 {
    440. * 2f32.powf((m - 69.) / 12.)
}
pub fn median(v: &mut [f32]) -> f32 {
    if v.is_empty() {
        return 0.;
    }
    let k = v.len() / 2;
    *v.select_nth_unstable_by(k, |a, b| a.total_cmp(b)).1
}

/// Ricampionamento con filtro sinc (finestra di Kaiser). Fuori tempo reale.
pub fn resample(x: &[f32], from: usize, to: usize) -> Vec<f32> {
    if from == to || x.is_empty() {
        return x.to_vec();
    }
    const Z: usize = 32; // zeri per lato
    const RES: usize = 512;
    let cut = (to as f64 / from as f64).min(1.) * 0.97;
    let i0 = |v: f64| {
        let (mut s, mut t, mut k) = (1., 1., 1.);
        while t > 1e-10 * s {
            t *= (v / 2. / k) * (v / 2. / k);
            s += t;
            k += 1.;
        }
        s
    };
    let beta = 9.;
    let tab: Vec<f32> = (0..=Z * RES + 1)
        .map(|i| {
            let t = i as f64 / RES as f64;
            let w = if t >= Z as f64 { 0. } else { i0(beta * (1. - (t / Z as f64).powi(2)).sqrt()) / i0(beta) };
            let s = if t == 0. { 1. } else { (std::f64::consts::PI * t).sin() / (std::f64::consts::PI * t) };
            (s * w) as f32
        })
        .collect();
    let half = Z as f64 / cut;
    let n = (x.len() as u128 * to as u128).div_ceil(from as u128) as usize;
    use rayon::prelude::*;
    let mut out = vec![0.; n];
    out.par_chunks_mut(8192).enumerate().for_each(|(c, o)| {
        for (j, y) in o.iter_mut().enumerate() {
            let p = (c * 8192 + j) as f64 * from as f64 / to as f64;
            let a = (p - half).ceil().max(0.) as usize;
            let b = ((p + half).floor() as usize).min(x.len() - 1);
            let mut s = 0f32;
            for (i, v) in x.iter().enumerate().take(b + 1).skip(a) {
                let t = ((i as f64 - p).abs() * cut * RES as f64) as f32;
                let k = t as usize;
                let f = t - k as f32;
                s += v * (tab[k] + (tab[k + 1] - tab[k]) * f);
            }
            *y = s * cut as f32;
        }
    });
    out
}

pub fn hann(n: usize) -> Vec<f32> {
    (0..n).map(|i| 0.5 - 0.5 * (2. * PI * i as f32 / n as f32).cos()).collect()
}

/// STFT centrata con bordi a specchio, come `torch.stft(center=True)`.
pub struct Stft {
    pub n: usize,
    pub hop: usize,
    pub win: Vec<f32>,
    f: Arc<dyn RealToComplex<f32>>,
    b: Arc<dyn ComplexToReal<f32>>,
}
impl Stft {
    pub fn new(n: usize, hop: usize) -> Self {
        let mut p = RealFftPlanner::new();
        Stft { n, hop, win: hann(n), f: p.plan_fft_forward(n), b: p.plan_fft_inverse(n) }
    }
    pub fn bins(&self) -> usize {
        self.n / 2 + 1
    }
    /// Un quadro dopo l'altro, `bins` valori ciascuno.
    pub fn forward(&self, x: &[f32]) -> Vec<Complex32> {
        let (n, h) = (self.n, self.n / 2);
        let at = |i: isize| -> f32 {
            let l = x.len() as isize;
            let mut i = i;
            if i < 0 {
                i = -i;
            }
            if i >= l {
                i = 2 * (l - 1) - i;
            }
            if (0..l).contains(&i) {
                x[i as usize]
            } else {
                0.
            }
        };
        let frames = x.len() / self.hop + 1;
        let mut out = vec![Complex32::default(); frames * self.bins()];
        let mut buf = vec![0.; n];
        let mut sc = self.f.make_scratch_vec();
        for (t, o) in out.chunks_exact_mut(self.bins()).enumerate() {
            let s = (t * self.hop) as isize - h as isize;
            for (i, b) in buf.iter_mut().enumerate() {
                *b = at(s + i as isize) * self.win[i];
            }
            let _ = self.f.process_with_scratch(&mut buf, o, &mut sc);
        }
        out
    }
    pub fn inverse(&self, s: &[Complex32], len: usize) -> Vec<f32> {
        let h = self.n / 2;
        let frames = s.len() / self.bins();
        let mut y = vec![0f32; frames * self.hop + self.n];
        let mut w = vec![0f32; y.len()];
        let mut buf = vec![0.; self.n];
        let mut sc = self.b.make_scratch_vec();
        let mut sp = vec![Complex32::default(); self.bins()];
        for (t, f) in s.chunks_exact(self.bins()).enumerate() {
            sp.copy_from_slice(f);
            sp[0].im = 0.;
            sp[self.n / 2].im = 0.;
            let _ = self.b.process_with_scratch(&mut sp, &mut buf, &mut sc);
            let o = t * self.hop;
            for i in 0..self.n {
                y[o + i] += buf[i] * self.win[i] / self.n as f32;
                w[o + i] += self.win[i] * self.win[i];
            }
        }
        (0..len).map(|i| y.get(i + h).map_or(0., |v| if w[i + h] > 1e-6 { v / w[i + h] } else { 0. })).collect()
    }
}

/// Filtro del secondo ordine (formule RBJ).
#[derive(Clone, Copy, Debug)]
pub struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}
impl Biquad {
    fn make(b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) -> Self {
        Biquad { b: [b0 / a0, b1 / a0, b2 / a0], a: [a1 / a0, a2 / a0], z: [0.; 2] }
    }
    fn wq(f: f32, q: f32, sr: f32) -> (f32, f32) {
        let w = 2. * PI * f.min(sr * 0.48) / sr;
        (w.cos(), w.sin() / (2. * q))
    }
    pub fn highpass(f: f32, q: f32) -> Self {
        let (c, a) = Self::wq(f, q, SR as f32);
        Self::make((1. + c) / 2., -(1. + c), (1. + c) / 2., 1. + a, -2. * c, 1. - a)
    }
    pub fn lowpass(f: f32, q: f32) -> Self {
        let (c, a) = Self::wq(f, q, SR as f32);
        Self::make((1. - c) / 2., 1. - c, (1. - c) / 2., 1. + a, -2. * c, 1. - a)
    }
    pub fn bandpass(f: f32, q: f32) -> Self {
        let (c, a) = Self::wq(f, q, SR as f32);
        Self::make(a, 0., -a, 1. + a, -2. * c, 1. - a)
    }
    pub fn peak(f: f32, q: f32, gain_db: f32) -> Self {
        let (c, a) = Self::wq(f, q, SR as f32);
        let g = 10f32.powf(gain_db / 40.);
        Self::make(1. + a * g, -2. * c, 1. - a * g, 1. + a / g, -2. * c, 1. - a / g)
    }
    pub fn high_shelf(f: f32, gain_db: f32) -> Self {
        let (c, al) = Self::wq(f, 0.707, SR as f32);
        let g = 10f32.powf(gain_db / 40.);
        let s = 2. * g.sqrt() * al;
        Self::make(g * ((g + 1.) + (g - 1.) * c + s), -2. * g * ((g - 1.) + (g + 1.) * c), g * ((g + 1.) + (g - 1.) * c - s), (g + 1.) - (g - 1.) * c + s, 2. * ((g - 1.) - (g + 1.) * c), (g + 1.) - (g - 1.) * c - s)
    }
    /// Coefficienti normalizzati già pronti (b0, b1, b2, a1, a2).
    pub fn raw(b: [f32; 3], a: [f32; 2]) -> Self {
        Biquad { b, a, z: [0.; 2] }
    }
    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1] + 1e-20;
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
    pub fn all(mut self, x: &mut [f32]) {
        x.iter_mut().for_each(|v| *v = self.run(*v));
    }
}

/// Energia (dB) a passi di `hop` campioni.
pub fn level_track(x: &[f32], hop: usize) -> Vec<f32> {
    x.chunks(hop).map(|c| db(rms(c))).collect()
}

/// Sagoma per il disegno: (minimo, massimo) per ogni colonna, in centesimi.
pub fn peaks(x: &[f32], cols: usize) -> Vec<[i8; 2]> {
    let n = x.len().div_ceil(cols.max(1)).max(1);
    x.chunks(n)
        .map(|c| {
            let (a, b) = c.iter().fold((0f32, 0f32), |(a, b), v| (a.min(*v), b.max(*v)));
            [(a.max(-1.) * 100.) as i8, (b.min(1.) * 100.) as i8]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sine(f: f32, sr: usize, n: usize) -> Vec<f32> {
        (0..n).map(|i| (2. * PI * f * i as f32 / sr as f32).sin() * 0.5).collect()
    }
    #[test]
    fn ricampiona_senza_perdite() {
        let x = sine(1000., 48000, 48000);
        let y = resample(&x, 48000, SR);
        assert!((y.len() as i64 - 44100).abs() <= 1);
        let want = sine(1000., SR, y.len());
        let e: Vec<f32> = y[500..43000].iter().zip(&want[500..43000]).map(|(a, b)| a - b).collect();
        assert!(db(rms(&e)) < -65., "{}", db(rms(&e)));
    }
    #[test]
    fn stft_e_ritorno() {
        let x = sine(330., SR, 20000);
        let s = Stft::new(2048, 512);
        let y = s.inverse(&s.forward(&x), x.len());
        let e: Vec<f32> = x.iter().zip(&y).map(|(a, b)| a - b).collect();
        assert!(rms(&e[..19000]) < 1e-4);
    }
}
