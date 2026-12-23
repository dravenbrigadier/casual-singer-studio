//! Toglie l'eco della stanza da una voce ripresa con un solo microfono, sul processore e senza reti neurali.
//!
//! Prima il WPE (Nakatani e altri, 2010): per ogni frequenza si impara quanto del suono di adesso è solo
//! il seguito di quello di poco fa, e lo si toglie. Poi un filtro sulle code: quel che resta dopo ogni
//! nota e cala come cala il suono in una stanza si abbassa, come fa un tecnico a mano.
use super::{dsp::Stft, Prog, Res, SR};
use realfft::num_complex::{Complex32, Complex64};
use rayon::prelude::*;

const N: usize = 2048;
const HOP: usize = 512;
/// Quanti istanti passati si guardano (370 ms), e da quanto lontano: sotto i 45 ms è ancora voce.
const TAPS: usize = 32;
const AWAY: usize = 4;
const ROUNDS: usize = 2;

/// `amount`: da 0 (niente) a 1 (stanza che rimbomba molto).
pub fn dry(x: &[f32], amount: f32, p: Prog) -> Res<Vec<f32>> {
    const WHAT: &str = "Tolgo l'eco della stanza";
    let a = amount.clamp(0., 1.);
    if a < 0.01 || x.len() < N * 4 {
        return Ok(x.to_vec());
    }
    p(0., WHAT)?;
    let st = Stft::new(N, HOP);
    let s = st.forward(x);
    let bins = st.bins();
    let frames = s.len() / bins;
    // Una riga per frequenza, così ognuna si lavora da sola
    let mut rows = vec![Complex32::default(); s.len()];
    rows.par_chunks_mut(frames).enumerate().for_each(|(f, r)| r.iter_mut().enumerate().for_each(|(t, v)| *v = s[t * bins + f]));
    drop(s);
    // Tempo di riverbero della stanza, lo stesso legame che usa `fx::auto` per scegliere `amount`
    let rt = 0.4 + 0.64 * a;
    let step = bins.div_ceil(12);
    for (i, block) in rows.chunks_mut(frames * step).enumerate() {
        p(0.05 + 0.85 * (i * step) as f32 / bins as f32, WHAT)?;
        block.par_chunks_mut(frames).for_each(|r| {
            wpe(r);
        });
    }
    p(0.92, WHAT)?;
    let cut = tails(&rows, frames, rt);
    let mut o = vec![Complex32::default(); rows.len()];
    o.par_chunks_mut(bins).enumerate().for_each(|(t, o)| {
        for (f, v) in o.iter_mut().enumerate() {
            // Il taglio si addolcisce con le frequenze vicine: niente suoni metallici
            let (lo, hi) = (f.saturating_sub(1), (f + 1).min(bins - 1));
            let g = (lo..=hi).map(|k| cut[k * frames + t]).sum::<f32>() / (hi - lo + 1) as f32;
            *v = rows[f * frames + t] * g;
        }
    });
    let y = st.inverse(&o, x.len());
    // Con poca eco si toglie poco: il risultato si dosa con l'originale
    let w = (a * 2.5).min(1.);
    p(1., WHAT)?;
    Ok(x.iter().zip(&y).map(|(x, y)| if y.is_finite() { x + (y - x) * w } else { *x }).collect())
}

/// Predizione lineare all'indietro pesata, su una frequenza.
fn wpe(s: &mut [Complex32]) {
    let n = s.len();
    let mean = s.iter().map(|v| v.norm_sqr()).sum::<f32>() / n as f32;
    if n <= TAPS + AWAY || mean < 1e-10 {
        return;
    }
    let past = |t: usize, k: usize| if t >= AWAY + k { s[t - AWAY - k] } else { Complex32::default() };
    let mut d = s.to_vec();
    for _ in 0..ROUNDS {
        let e: Vec<f32> = d.iter().map(|v| v.norm_sqr()).collect();
        let mut r = [[Complex32::default(); TAPS]; TAPS];
        let mut b = [Complex32::default(); TAPS];
        let (mut rr, mut bb) = ([[Complex64::default(); TAPS]; TAPS], [Complex64::default(); TAPS]);
        for t in AWAY..n {
            let l = (e[t - 1] + e[t] + e[(t + 1).min(n - 1)]) / 3.;
            let w = mean / l.max(1e-3 * mean);
            let v: [Complex32; TAPS] = std::array::from_fn(|k| past(t, k));
            for i in 0..TAPS {
                let vi = v[i] * w;
                for j in 0..=i {
                    r[i][j] += vi * v[j].conj();
                }
                b[i] += vi * s[t].conj();
            }
            // Le somme lunghe si raccolgono in doppia precisione
            if t % 256 == 255 || t == n - 1 {
                for i in 0..TAPS {
                    for j in 0..=i {
                        rr[i][j] += wide(std::mem::take(&mut r[i][j]));
                    }
                    bb[i] += wide(std::mem::take(&mut b[i]));
                }
            }
        }
        let trace = (0..TAPS).map(|i| rr[i][i].re).sum::<f64>() / TAPS as f64;
        // Il freno è forte apposta: una nota tenuta si prevede bene quasi quanto un'eco, e non va toccata
        for (i, row) in rr.iter_mut().enumerate() {
            row[i].re += trace * 0.01 + 1e-20;
        }
        let Some(g) = solve(rr, bb) else { return };
        let g = g.map(|v| Complex32::new(v.re as f32, -v.im as f32));
        for (t, o) in d.iter_mut().enumerate() {
            *o = s[t] - (0..TAPS).map(|k| g[k] * past(t, k)).sum::<Complex32>();
        }
    }
    s.copy_from_slice(&d);
}
fn wide(v: Complex32) -> Complex64 {
    Complex64::new(v.re as f64, v.im as f64)
}
/// Sistema hermitiano definito positivo (triangolo basso), con Cholesky.
fn solve(mut a: [[Complex64; TAPS]; TAPS], mut b: [Complex64; TAPS]) -> Option<[Complex64; TAPS]> {
    for i in 0..TAPS {
        for j in 0..=i {
            let v = a[i][j] - (0..j).map(|k| a[i][k] * a[j][k].conj()).sum::<Complex64>();
            if i == j {
                if !(v.re.is_finite() && v.re > 0.) {
                    return None;
                }
                a[i][i] = Complex64::new(v.re.sqrt(), 0.);
            } else {
                a[i][j] = v / a[j][j].re;
            }
        }
    }
    for i in 0..TAPS {
        b[i] = (b[i] - (0..i).map(|k| a[i][k] * b[k]).sum::<Complex64>()) / a[i][i].re;
    }
    for i in (0..TAPS).rev() {
        b[i] = (b[i] - (i + 1..TAPS).map(|k| a[k][i].conj() * b[k]).sum::<Complex64>()) / a[i][i].re;
    }
    Some(b)
}

/// Quanto lasciar passare, per ogni frequenza e istante: si abbassano solo le code, cioè le fasce dove il
/// suono sta calando. Si guarda la fascia e non la singola frequenza, altrimenti il vibrato sembra un calo.
fn tails(rows: &[Complex32], frames: usize, rt: f32) -> Vec<f32> {
    const DELAY: f32 = 0.05;
    let d = (DELAY * SR as f32 / HOP as f32).round() as usize;
    let k = 0.9 * 10f32.powf(-6. * DELAY / rt);
    // Finché la fascia non scende sotto il 60% di 50 ms prima, il suono è ancora tenuto
    const STILL: f32 = 0.6;
    let full = 1. - (k / STILL).sqrt();
    let bins = rows.len() / frames;
    let mut cut = vec![1f32; rows.len()];
    cut.par_chunks_mut(frames).enumerate().for_each(|(f, g)| {
        let r = (f * 12 / 100).max(6);
        let (lo, hi) = (f.saturating_sub(r), (f + r).min(bins - 1));
        let mut e = vec![1e-12f32; frames];
        for b in lo..=hi {
            e.iter_mut().zip(&rows[b * frames..][..frames]).for_each(|(e, v)| *e += v.norm_sqr());
        }
        let mut m = 0.;
        let slow: Vec<f32> = e.iter().map(|v| { m = 0.5 * (m + v); m }).collect();
        for t in d..frames {
            g[t] = ((1. - (k * slow[t - d] / e[t]).sqrt()) / full).clamp(0.1, 1.);
        }
    });
    cut
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::dsp::db;

    /// Sillabe con altezza che ondeggia: una voce finta ma con pause e armoniche.
    fn voice(n: usize) -> Vec<f32> {
        let mut ph = 0f32;
        (0..n).map(|i| {
            let t = i as f32 / SR as f32;
            let (w, k) = (t % 0.7, (t / 0.7) as usize);
            let f = [220., 262., 330., 294., 247.][k % 5] * (1. + 0.012 * (t * 34.).sin());
            ph += f / SR as f32;
            let e = if w < 0.4 { (w / 0.02).min(1.) * ((0.4 - w) / 0.03).min(1.) } else { 0. };
            e * 0.2 * (1..12).map(|h| (std::f32::consts::TAU * ph * h as f32).sin() / h as f32).sum::<f32>()
        }).collect()
    }
    fn room(x: &[f32], rt: f32) -> Vec<f32> {
        let mut s = 7u32;
        let h: Vec<(usize, f32)> = (0..500).map(|i| {
            let mut r = || { s ^= s << 13; s ^= s >> 17; s ^= s << 5; s as f32 / u32::MAX as f32 };
            let t = 0.04 + rt * (i as f32 + r()) / 500.;
            ((t * SR as f32) as usize, 10f32.powf(-3. * t / rt) * (r() - 0.5) * 0.35)
        }).collect();
        (0..x.len()).map(|i| x[i] + h.iter().filter(|(d, _)| *d <= i).map(|(d, g)| x[i - d] * g).sum::<f32>()).collect()
    }
    fn level(x: &[f32], from: f32, to: f32) -> f32 {
        let (mut e, mut n) = (0f64, 0.);
        for (i, v) in x.iter().enumerate() {
            let w = (i as f32 / SR as f32) % 0.7;
            if w >= from && w < to {
                e += (*v as f64).powi(2);
                n += 1.;
            }
        }
        db((e / n).sqrt() as f32)
    }
    #[test]
    fn dries_the_room_and_leaves_a_dry_voice_alone() {
        let x = voice(SR * 7);
        let y = room(&x, 0.7);
        let z = dry(&y, 0.5, &|_, _| Ok(())).unwrap();
        assert_eq!(z.len(), y.len());
        let (before, after) = (level(&y, 0.46, 0.68), level(&z, 0.46, 0.68));
        assert!(after < before - 8., "code: da {before} a {after}");
        // Il canto resta al suo livello, con o senza eco
        assert!((level(&z, 0.05, 0.35) - level(&x, 0.05, 0.35)).abs() < 1.5);
        let k = dry(&x, 0.5, &|_, _| Ok(())).unwrap();
        assert!((level(&k, 0.05, 0.35) - level(&x, 0.05, 0.35)).abs() < 1.);
        // Silenzio e ripresa cortissima
        assert!(dry(&vec![0.; SR], 1., &|_, _| Ok(())).unwrap().iter().all(|v| *v == 0.));
        assert_eq!(dry(&[0.5; 100], 1., &|_, _| Ok(())).unwrap().len(), 100);
    }
}
