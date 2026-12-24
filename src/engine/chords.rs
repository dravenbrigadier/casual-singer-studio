//! Gli accordi della canzone: dal suono della base, oppure dalle note se è un MIDI.
use super::{dsp::hann, melody::Key, SR};
use realfft::RealFftPlanner;
use serde::{Deserialize, Serialize};

/// Un passo dell'analisi, in secondi.
pub const HOP: f64 = 4096. / SR as f64;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Chord {
    pub start: f64,
    pub end: f64,
    /// Fondamentale, 0 = Do
    pub root: u8,
    /// "", "m" oppure "7"
    pub kind: String,
}
/// Quanto suona ognuna delle dodici note, e quanto è forte ognuna nei bassi.
#[derive(Clone, Copy, Default)]
pub struct Frame {
    pub all: [f32; 12],
    pub low: [f32; 12],
}

/// Ascolta la base. `cents`: di quanto è accordata sopra il La a 440 Hz.
pub fn listen(x: &[f32], cents: f32) -> Vec<Frame> {
    const N: usize = 8192;
    let hop = (HOP * SR as f64) as usize;
    let (w, f) = (hann(N), RealFftPlanner::<f32>::new().plan_fft_forward(N));
    let mut sp = f.make_output_vec();
    let hz = |k: usize| k as f32 * SR as f32 / N as f32;
    let mut raw = vec![];
    for t in 0..x.len().div_ceil(hop) {
        let s = (t * hop) as i64 - N as i64 / 2;
        let mut b: Vec<f32> = (0..N).map(|i| usize::try_from(s + i as i64).ok().and_then(|k| x.get(k)).copied().unwrap_or(0.) * w[i]).collect();
        if f.process(&mut b, &mut sp).is_err() {
            break;
        }
        raw.push(sp.iter().map(|v| v.norm()).collect::<Vec<f32>>());
    }
    let mut out = vec![Frame::default(); raw.len()];
    for k in 11..390 {
        // I colpi di batteria durano un attimo: la mediana nel tempo li toglie
        let row: Vec<f32> = (0..raw.len()).map(|t| super::dsp::median(&mut raw[t.saturating_sub(2)..(t + 3).min(raw.len())].iter().map(|r| r[k]).collect::<Vec<_>>())).collect();
        for (t, o) in out.iter_mut().enumerate() {
            let (a, b, c) = (raw[t][k - 1], raw[t][k], raw[t][k + 1]);
            // Solo i picchi: tra una nota e l'altra non suona niente
            if b < a || b < c || b <= 0. {
                continue;
            }
            let (la, lb, lc) = (a.max(1e-9).ln(), b.ln(), c.max(1e-9).ln());
            let at = k as f32 + 0.5 * (la - lc) / (la - 2. * lb + lc).min(-1e-6);
            let m = super::dsp::hz_midi(at * SR as f32 / N as f32) - cents / 100.;
            let near = (1. - 2.2 * (m - m.round()).abs()).max(0.);
            let pc = (m.round() as i32).rem_euclid(12) as usize;
            let v = row[t].min(b).sqrt() * near;
            // Gli armonici alti confondono: contano meno
            o.all[pc] += v * (1. - (hz(k) / 2600.).min(0.8));
            if hz(k) < 230. {
                o.low[pc] += v;
            }
        }
    }
    out
}

const KINDS: [(&str, &[usize]); 3] = [("", &[0, 4, 7]), ("m", &[0, 3, 7]), ("7", &[0, 4, 7, 10])];

/// Dagli istanti agli accordi: la sequenza più probabile, che non cambia per un nonnulla.
pub fn find(f: &[Frame], key: &Key) -> Vec<Chord> {
    if f.is_empty() {
        return vec![];
    }
    let loud: Vec<f32> = f.iter().map(|f| f.all.iter().sum()).collect();
    let top = loud.iter().fold(0f32, |a, b| a.max(*b));
    // Mezzo secondo di contesto
    let smooth = |t: usize, g: fn(&Frame) -> &[f32; 12]| -> [f32; 12] {
        let r = &f[t.saturating_sub(2)..(t + 3).min(f.len())];
        std::array::from_fn(|i| r.iter().map(|f| g(f)[i]).sum::<f32>() / r.len() as f32)
    };
    const S: usize = 36;
    let mut fit = vec![[0f32; S + 1]; f.len()];
    for (t, o) in fit.iter_mut().enumerate() {
        let (c, b) = (smooth(t, |f| &f.all), smooth(t, |f| &f.low));
        let n = c.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9);
        let nb = b.iter().fold(1e-9f32, |a, v| a.max(*v));
        for s in 0..S {
            let (root, (kind, notes)) = (s % 12, KINDS[s / 12]);
            let hit: f32 = notes.iter().map(|i| c[(root + i) % 12]).sum::<f32>() / (n * (notes.len() as f32).sqrt());
            let home = notes.iter().all(|i| key.has((root + i) as i32));
            // Il quinto grado maggiore è di casa anche in minore
            let fifth = root == (key.tonic as usize + 7) % 12 && kind != "m";
            // Una settima si dichiara solo quando si sente bene
            o[s] = hit + 0.14 * b[root] / nb + if home || fifth { 0.05 } else { 0. } - if kind == "7" { 0.035 } else { 0. };
        }
        // Nessun accordo: silenzio o sola batteria
        o[S] = if loud[t] < 0.06 * top { 1.6 } else { 0.55 };
    }
    let hold = 0.9;
    let mut best = fit[0];
    let mut from = vec![[0u8; S + 1]; f.len()];
    for t in 1..f.len() {
        let (k, v) = best.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map(|(k, v)| (k, *v)).unwrap_or((0, 0.));
        best = std::array::from_fn(|s| {
            let stay = best[s] >= v - hold;
            from[t][s] = if stay { s } else { k } as u8;
            fit[t][s] + if stay { best[s] } else { v - hold }
        });
    }
    let mut s = best.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map_or(S, |k| k.0);
    let mut path = vec![S; f.len()];
    for t in (0..f.len()).rev() {
        path[t] = s;
        s = from[t][s] as usize;
    }
    let mut out: Vec<Chord> = vec![];
    let mut a = 0;
    for t in 1..=path.len() {
        if t == path.len() || path[t] != path[a] {
            if path[a] < S && (t - a) as f64 * HOP >= 0.25 {
                let c = Chord { start: (a as f64 - 0.5).max(0.) * HOP, end: (t as f64 - 0.5) * HOP, root: (path[a] % 12) as u8, kind: KINDS[path[a] / 12].0.into() };
                match out.last_mut() {
                    Some(l) if l.root == c.root && l.kind == c.kind && c.start - l.end < 0.6 => l.end = c.end,
                    _ => out.push(c),
                }
            }
            a = t;
        }
    }
    out.iter_mut().for_each(|c| (c.start, c.end) = ((c.start * 100.).round() / 100., (c.end * 100.).round() / 100.));
    out
}
pub fn moved(c: &[Chord], up: i32) -> Vec<Chord> {
    c.iter().map(|c| Chord { root: (c.root as i32 + up).rem_euclid(12) as u8, ..c.clone() }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::dsp::midi_hz;
    #[test]
    fn riconosce_un_giro() {
        // Do, La minore, Re minore, Sol settima: due secondi l'uno, con basso e colpi di rumore
        let seq: [(&[f32], u8, &str); 4] = [(&[36., 60., 64., 67.], 0, ""), (&[45., 57., 60., 64.], 9, "m"), (&[38., 62., 65., 69.], 2, "m"), (&[43., 59., 62., 65., 67.], 7, "7")];
        let mut s = 1u32;
        let x: Vec<f32> = (0..SR * 16).map(|i| {
            let t = i as f32 / SR as f32;
            let n = seq[(t / 2.) as usize % 4].0;
            s ^= s << 13; s ^= s >> 17; s ^= s << 5;
            let hit = if t % 0.5 < 0.04 { (s as f32 / u32::MAX as f32 - 0.5) * 0.5 } else { 0. };
            n.iter().map(|m| (1..5).map(|h| (std::f32::consts::TAU * midi_hz(*m) * h as f32 * t).sin() / (h * h) as f32).sum::<f32>()).sum::<f32>() * 0.08 + hit
        }).collect();
        let key = Key { tonic: 0, minor: false, cents: 0. };
        let c = find(&listen(&x, 0.), &key);
        assert_eq!(c.len(), 8, "{c:?}");
        for (i, c) in c.iter().enumerate() {
            assert_eq!((c.root, c.kind.as_str()), (seq[i % 4].1, seq[i % 4].2), "{i}: {c:?}");
            assert!((c.start - i as f64 * 2.).abs() < 0.25, "{c:?}");
        }
        assert_eq!(moved(&c, -1)[0].root, 11);
        assert!(find(&listen(&vec![0.; SR * 3], 0.), &key).is_empty());
        assert!(find(&[], &key).is_empty());
    }
}
