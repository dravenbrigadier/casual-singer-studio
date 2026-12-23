//! Note, tonalità, tempo e frasi ricavati dall'audio.
use super::{dsp::hann, dsp::median, dsp::midi_hz, pitch::Curve, pitch::STEP, SR};
use realfft::RealFftPlanner;
use serde::{Deserialize, Serialize};

pub const NAMES: [&str; 12] = ["Do", "Do♯", "Re", "Mi♭", "Mi", "Fa", "Fa♯", "Sol", "La♭", "La", "Si♭", "Si"];

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Key {
    pub tonic: u8,
    pub minor: bool,
    /// Di quanto l'accordatura del brano si scosta dal La a 440 Hz.
    pub cents: f32,
}
impl Default for Key {
    fn default() -> Self {
        Key { tonic: 0, minor: false, cents: 0. }
    }
}
impl Key {
    pub fn has(&self, pc: i32) -> bool {
        let d = (pc - self.tonic as i32).rem_euclid(12);
        // In minore si accetta anche la sensibile (settimo grado alzato)
        if self.minor { [0, 2, 3, 5, 7, 8, 10, 11].contains(&d) } else { [0, 2, 4, 5, 7, 9, 11].contains(&d) }
    }
    /// Semitono più vicino, tenendo conto dell'accordatura.
    pub fn snap(&self, m: f32) -> f32 {
        let c = self.cents / 100.;
        (m - c).round() + c
    }
    /// Nota della scala più vicina.
    pub fn snap_scale(&self, m: f32) -> f32 {
        let c = self.cents / 100.;
        let r = (m - c).round() as i32;
        let n = (r - 3..=r + 3).filter(|n| self.has(*n)).min_by(|a, b| (*a as f32 - m + c).abs().total_cmp(&(*b as f32 - m + c).abs())).unwrap_or(r);
        n as f32 + c
    }
    /// Sposta una nota di `k` gradi lungo la scala (2 = terza sopra, -2 = terza sotto).
    pub fn degree(&self, m: f32, k: i32) -> f32 {
        let c = self.cents / 100.;
        let mut n = (self.snap_scale(m) - c).round() as i32;
        let scale = |pc: i32| {
            let d = (pc - self.tonic as i32).rem_euclid(12);
            if self.minor { [0, 2, 3, 5, 7, 8, 10].contains(&d) } else { self.has(pc) }
        };
        for _ in 0..k.abs() {
            n += k.signum();
            while !scale(n) {
                n += k.signum();
            }
        }
        n as f32 + c
    }
    pub fn name(&self) -> String {
        format!("{} {}", NAMES[self.tonic as usize % 12], if self.minor { "minore" } else { "maggiore" })
    }
}

/// Tonalità e accordatura, dallo spettro della base e dalla melodia cantata.
pub fn key(base: &[f32], sung: Option<&Curve>) -> Key {
    let n = 8192;
    let w = hann(n);
    let f = RealFftPlanner::<f32>::new().plan_fft_forward(n);
    let mut out = f.make_output_vec();
    let mut peaks: Vec<(f32, f32)> = vec![];
    let hop = (base.len() / 600).max(4096);
    let mut s = 0;
    while s + n <= base.len() {
        let mut b: Vec<f32> = base[s..s + n].iter().zip(&w).map(|(a, b)| a * b).collect();
        s += hop;
        if f.process(&mut b, &mut out).is_err() {
            break;
        }
        let m: Vec<f32> = out.iter().map(|v| v.norm()).collect();
        let top = m.iter().fold(0f32, |a, b| a.max(*b));
        for i in 11..370 {
            if m[i] > m[i - 1] && m[i] >= m[i + 1] && m[i] > top * 0.03 {
                let (a, b, c) = (m[i - 1].max(1e-9).ln(), m[i].ln(), m[i + 1].max(1e-9).ln());
                let hz = (i as f32 + 0.5 * (a - c) / (a - 2. * b + c)) * SR as f32 / n as f32;
                peaks.push((super::dsp::hz_midi(hz), (m[i] / top).sqrt()));
            }
        }
    }
    // Accordatura: media circolare degli scarti dal semitono
    let (mut re, mut im) = (0f32, 0f32);
    for (m, w) in peaks.iter().filter(|p| p.0 > 50.) {
        let a = std::f32::consts::TAU * m;
        re += w * a.cos();
        im += w * a.sin();
    }
    let cents = if peaks.is_empty() { 0. } else { im.atan2(re) / std::f32::consts::TAU * 100. };
    let mut chroma = [0f32; 12];
    for (m, w) in &peaks {
        chroma[((m - cents / 100.).round() as i32).rem_euclid(12) as usize] += w;
    }
    if let Some(c) = sung {
        let tot: f32 = chroma.iter().sum::<f32>().max(1.);
        let v: Vec<f32> = c.midi.iter().copied().filter(|m| *m > 0.).collect();
        for m in &v {
            chroma[((m - cents / 100.).round() as i32).rem_euclid(12) as usize] += 0.5 * tot / v.len() as f32;
        }
    }
    const MAJ: [f32; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
    const MIN: [f32; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
    let corr = |p: &[f32; 12], t: usize| {
        let (ma, mb) = (chroma.iter().sum::<f32>() / 12., p.iter().sum::<f32>() / 12.);
        let (mut n, mut a, mut b) = (0., 1e-9, 1e-9);
        for i in 0..12 {
            let (x, y) = (chroma[(i + t) % 12] - ma, p[i] - mb);
            n += x * y;
            a += x * x;
            b += y * y;
        }
        n / (a * b).sqrt()
    };
    let (_, tonic, minor) = (0..12).flat_map(|t| [(corr(&MAJ, t), t, false), (corr(&MIN, t), t, true)]).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((0., 0, false));
    Key { tonic: tonic as u8, minor, cents: cents.round() }
}

/// Battiti al minuto stimati dalla base (60..180).
pub fn tempo(base: &[f32]) -> f32 {
    let hop = 441;
    let mut lp = super::dsp::Biquad::lowpass(160., 0.7);
    let low: Vec<f32> = base.iter().map(|v| lp.run(*v)).collect();
    let env = |x: &[f32]| -> Vec<f32> {
        let l: Vec<f32> = x.chunks(hop).map(|c| (super::dsp::rms(c) + 1e-4).ln()).collect();
        (0..l.len()).map(|i| if i == 0 { 0. } else { (l[i] - l[i - 1]).max(0.) }).collect()
    };
    let (a, b) = (env(base), env(&low));
    let e: Vec<f32> = a.iter().zip(&b).map(|(x, y)| x + y).collect();
    let m = e.iter().sum::<f32>() / e.len().max(1) as f32;
    let ac = |lag: usize| -> f32 { if lag >= e.len() { 0. } else { e.iter().zip(&e[lag..]).map(|(x, y)| (x - m) * (y - m)).sum::<f32>() / (e.len() - lag) as f32 } };
    let score = |bpm: f32| {
        let l = 6000. / bpm;
        let pr = (-0.5 * ((bpm / 110.).log2() / 0.7).powi(2)).exp();
        (1..=4).map(|k| ac((l * k as f32).round() as usize)).sum::<f32>() * pr
    };
    (0..=480).map(|i| 60. + i as f32 * 0.25).max_by(|a, b| score(*a).total_cmp(&score(*b))).unwrap_or(100.)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Note {
    pub start: f64,
    pub end: f64,
    /// Altezza cantata (mediana)
    pub midi: f32,
    /// Altezza voluta
    pub to: f32,
    /// Scelta a mano dall'utente
    #[serde(default)]
    pub edited: bool,
}

/// Divide la curva in note.
pub fn notes(c: &Curve) -> Vec<Note> {
    let m = &c.midi;
    let mut out = vec![];
    let mut i = 0;
    while i < m.len() {
        if m[i] <= 0. {
            i += 1;
            continue;
        }
        let a = i;
        while i < m.len() && m[i] > 0. {
            i += 1;
        }
        let run = &m[a..i];
        if run.len() < 4 {
            continue;
        }
        // La mediana su 200 ms spiana il vibrato e conserva i cambi di nota
        let med: Vec<f32> = (0..run.len()).map(|k| median(&mut run[k.saturating_sub(6)..(k + 7).min(run.len())].to_vec())).collect();
        let jump: Vec<f32> = (0..run.len()).map(|k| (med[(k + 3).min(run.len() - 1)] - med[k.saturating_sub(3)]).abs()).collect();
        let mut cuts = vec![0];
        let mut k = 1;
        while k < run.len() {
            if jump[k] > 0.7 {
                let s = k;
                while k < run.len() && jump[k] > 0.7 {
                    k += 1;
                }
                // Un glissato lungo diventa più note
                let len = k - s;
                let parts = (len / 14).max(1);
                for p in 0..parts {
                    cuts.push(s + (2 * p + 1) * len / (2 * parts));
                }
            }
            k += 1;
        }
        cuts.push(run.len());
        let mut seg: Vec<(usize, usize, f32)> = cuts.windows(2).filter(|w| w[1] > w[0]).map(|w| (w[0], w[1], center(&run[w[0]..w[1]]))).collect();
        // Le note troppo corte si uniscono alla vicina più simile
        while seg.len() > 1 {
            let Some(s) = seg.iter().position(|s| s.1 - s.0 < 5) else { break };
            let left = s > 0 && (s + 1 == seg.len() || (seg[s - 1].2 - seg[s].2).abs() <= (seg[s + 1].2 - seg[s].2).abs());
            let o = if left { s - 1 } else { s + 1 };
            let (x, y) = (s.min(o), s.max(o));
            let keep = seg[o].2;
            seg[x] = (seg[x].0, seg[y].1, keep);
            seg.remove(y);
        }
        for s in 1..seg.len() {
            if s < seg.len() && (seg[s].2 - seg[s - 1].2).abs() < 0.35 {
                let (p, q) = (seg[s - 1].0, seg[s].1);
                seg[s - 1] = (p, q, center(&run[p..q]));
                seg.remove(s);
            }
        }
        out.extend(seg.iter().map(|s| Note { start: (a + s.0) as f64 * STEP, end: (a + s.1) as f64 * STEP, midi: s.2, to: s.2, edited: false }));
    }
    out
}
fn center(x: &[f32]) -> f32 {
    let e = x.len() / 6;
    median(&mut x[e..x.len() - e].to_vec())
}

/// Tratti cantati, separati da almeno `gap` secondi di silenzio.
pub fn phrases(c: &Curve, gap: f64) -> Vec<(f64, f64)> {
    let g = (gap / STEP) as usize;
    let mut out: Vec<(usize, usize)> = vec![];
    for (i, _) in c.midi.iter().enumerate().filter(|m| *m.1 > 0.) {
        match out.last_mut() {
            Some(l) if i - l.1 <= g => l.1 = i,
            _ => out.push((i, i)),
        }
    }
    out.iter().filter(|p| p.1 - p.0 > 8).map(|p| (p.0 as f64 * STEP, (p.1 + 1) as f64 * STEP)).collect()
}

/// Di quanto spostare una canzone perché stia nella voce di chi canta.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Fit {
    /// Semitoni da dare alla base
    pub up: i32,
    /// Ottave tra la melodia e la voce (chi canta un'ottava sotto: -1)
    pub oct: i32,
    /// Estremi della melodia originale, senza le note di passaggio
    pub low: f32,
    pub high: f32,
    /// Parte della melodia che resta fuori, da 0 a 1: prima e dopo lo spostamento
    pub out: [f32; 2],
}
/// `n`: note della melodia originale; `voice`: nota più bassa e più alta comode.
pub fn fit(n: &[Note], voice: [f32; 2]) -> Option<Fit> {
    let mut v: Vec<(f32, f32)> = n.iter().map(|n| (n.midi, (n.end - n.start) as f32)).collect();
    let tot: f32 = v.iter().map(|x| x.1).sum();
    if tot < 1. || voice[1] - voice[0] < 3. {
        return None;
    }
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    let at = |q: f32| {
        let mut s = 0.;
        v.iter().find(|x| { s += x.1; s >= q * tot }).map_or(v[v.len() - 1].0, |x| x.0)
    };
    // Una nota troppo alta si sforza, una troppo bassa si perde: la prima pesa di più
    let cost = |k: i32| v.iter().map(|x| { let m = x.0 + k as f32; x.1 * (2. * (m - voice[1] - 0.3).max(0.) + (voice[0] - 0.3 - m).max(0.)) }).sum::<f32>() / tot;
    let out = |k: i32| v.iter().filter(|x| { let m = x.0 + k as f32; m > voice[1] + 0.5 || m < voice[0] - 0.5 }).map(|x| x.1).sum::<f32>() / tot;
    let best = |t: i32| (-3..=2).map(|o| (cost(t + 12 * o) + 0.02 * o.abs() as f32, o)).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((0., 0));
    let (c0, o0) = best(0);
    // Meno si sposta la base, meglio suona: ogni semitono deve meritarselo
    let (c, up, oct) = (-6..=6).map(|t: i32| { let (c, o) = best(t); (c + 0.05 * t.abs() as f32, t, o) }).min_by(|a, b| a.0.total_cmp(&b.0))?;
    let (up, oct) = if c0 - c < 0.02 { (0, o0) } else { (up, oct) };
    Some(Fit { up, oct, low: at(0.03), high: at(0.97), out: [out(12 * o0), out(up + 12 * oct)] })
}

/// Un tono puro di riferimento, usato nelle prove.
pub fn tone(m: f32, n: usize) -> Vec<f32> {
    (0..n).map(|i| (std::f32::consts::TAU * midi_hz(m) * i as f32 / SR as f32).sin() * 0.3).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn curve(v: &[(f32, usize)]) -> Curve {
        Curve { midi: v.iter().flat_map(|(m, n)| std::iter::repeat_n(*m, *n)).collect() }
    }
    #[test]
    fn trova_la_tonalita_per_la_voce() {
        let n = |a: &[f32]| a.iter().enumerate().map(|(i, m)| Note { start: i as f64, end: i as f64 + 0.9, midi: *m, to: *m, edited: false }).collect::<Vec<_>>();
        let song = n(&[60., 62., 64., 67., 69., 72., 71., 67., 64., 60.]);
        // Ci sta già: non si tocca
        assert_eq!(fit(&song, [55., 74.]).map(|f| (f.up, f.oct)), Some((0, 0)));
        // Voce maschile un'ottava sotto, stessa tonalità
        assert_eq!(fit(&song, [46., 62.]).map(|f| (f.up, f.oct)), Some((0, -1)));
        // La nota più alta non arriva: si abbassa quanto basta
        let f = fit(&song, [55., 69.]).unwrap();
        assert_eq!((f.up, f.oct), (-3, 0));
        assert!(f.out[0] > 0.15 && f.out[1] < 0.01, "{f:?}");
        assert!(fit(&n(&[60.]), [40., 60.]).is_none());
    }
    #[test]
    fn divide_le_note() {
        let mut c = curve(&[(0., 10), (60., 30), (62., 30), (0., 20), (64., 40)]);
        // vibrato sull'ultima nota: resta una sola nota
        for i in 90..130 {
            c.midi[i] += 0.5 * (i as f32 * 0.55).sin();
        }
        let n = notes(&c);
        assert_eq!(n.len(), 3, "{n:?}");
        assert!((n[0].midi - 60.).abs() < 0.1 && (n[1].midi - 62.).abs() < 0.1 && (n[2].midi - 64.).abs() < 0.3);
        assert_eq!(phrases(&c, 0.2).len(), 2);
    }
    #[test]
    fn tonalita() {
        // Do maggiore: accordi I IV V I, accordatura +20 centesimi
        let mut x = vec![];
        for ch in [[48., 64., 67., 72.], [53., 65., 69., 72.], [55., 67., 71., 74.], [48., 64., 67., 72.]] {
            let v: Vec<Vec<f32>> = ch.iter().map(|m| tone(m + 0.2, SR * 2)).collect();
            x.extend((0..SR * 2).map(|i| v.iter().map(|t| t[i]).sum::<f32>() * 0.4));
        }
        let k = key(&x, None);
        assert_eq!((k.tonic, k.minor), (0, false), "{k:?}");
        assert!((k.cents - 20.).abs() < 6., "{k:?}");
        assert_eq!(k.snap_scale(61.4), 62. + k.cents / 100.);
        let k0 = Key { cents: 0., ..k };
        assert_eq!(k0.degree(60., 2), 64.);
        assert_eq!(k0.degree(62., 2), 65.);
        assert_eq!(k0.degree(60., -2), 57.);
    }
    #[test]
    fn battiti() {
        let mut x = vec![0f32; SR * 20];
        let per = SR as f32 * 60. / 124.;
        for b in 0..40 {
            let s = (b as f32 * per) as usize;
            for i in 0..4000.min(x.len() - s) {
                x[s + i] += (i as f32 * 0.012).sin() * (-(i as f32) / 900.).exp();
            }
        }
        assert!((tempo(&x) - 124.).abs() < 1.5, "{}", tempo(&x));
    }
}
