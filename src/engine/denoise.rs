//! Pulizia della voce: DeepFilterNet3 per il rumore, una rete MDX per l'eco della stanza.
use super::{dsp::resample, dsp::undb, onnx, Ctx, Prog, Res, SR};
use ort::{session::Session, value::Tensor};
use realfft::{num_complex::Complex32, RealFftPlanner};
use std::sync::{Mutex, OnceLock};

const N: usize = 960;
const HOP: usize = 480;
const BINS: usize = N / 2 + 1;
const ERB: usize = 32;
const DF: usize = 96;
const ORDER: usize = 5;
const LOOK: usize = 2;
const ALPHA: f32 = 0.99;

struct Nets {
    enc: Session,
    erb: Session,
    df: Session,
}
static NETS: OnceLock<Res<Mutex<Nets>>> = OnceLock::new();
fn nets() -> Res<&'static Mutex<Nets>> {
    NETS.get_or_init(|| {
        let o = |b| onnx::cpu(onnx::Src::Mem(b));
        Ok(Mutex::new(Nets { enc: o(include_bytes!("../../assets/df_enc.onnx"))?, erb: o(include_bytes!("../../assets/df_erb.onnx"))?, df: o(include_bytes!("../../assets/df_dec.onnx"))? }))
    })
    .as_ref()
    .map_err(|e| e.clone())
}

/// Larghezza delle 32 bande ERB, come nell'addestramento.
fn erb_bands() -> [usize; ERB] {
    let (f2e, e2f) = (|f: f32| 9.265 * (f / (24.7 * 9.265)).ln_1p(), |n: f32| 24.7 * 9.265 * ((n / 9.265).exp() - 1.));
    let step = f2e(24_000.) / ERB as f32;
    let mut o = [0; ERB];
    let (mut prev, mut over) = (0i32, 0i32);
    for i in 1..=ERB {
        let fb = (e2f(i as f32 * step) / 50.).round() as i32;
        let mut nb = fb - prev - over;
        if nb < 2 {
            over = 2 - nb;
            nb = 2;
        } else {
            over = 0;
        }
        o[i - 1] = nb as usize;
        prev = fb;
    }
    o[ERB - 1] += 1;
    let s: usize = o.iter().sum();
    o[ERB - 1] -= s - BINS;
    o
}

/// Toglie fruscio, ventole e rumori di fondo. `limit_db`: attenuazione massima.
pub fn clean(x: &[f32], limit_db: f32, p: Prog) -> Res<Vec<f32>> {
    let y = resample(x, SR, 48_000);
    let pi = std::f64::consts::PI;
    let win: Vec<f32> = (0..N).map(|i| (0.5 * pi * (0.5 * pi * (i as f64 + 0.5) / HOP as f64).sin().powi(2)).sin() as f32).collect();
    let mut pl = RealFftPlanner::<f32>::new();
    let (fw, bw) = (pl.plan_fft_forward(N), pl.plan_fft_inverse(N));
    let frames = y.len() / HOP + 2;
    // Analisi: ogni quadro copre il precedente e l'attuale
    let mut sp = vec![Complex32::default(); frames * BINS];
    let mut buf = vec![0f32; N];
    for t in 0..frames {
        let s = t as isize * HOP as isize - HOP as isize;
        for i in 0..N {
            buf[i] = usize::try_from(s + i as isize).ok().and_then(|k| y.get(k)).copied().unwrap_or(0.) * win[i];
        }
        fw.process(&mut buf, &mut sp[t * BINS..(t + 1) * BINS]).ctx("Pulizia")?;
    }
    let norm = 1. / N as f32;
    sp.iter_mut().for_each(|v| *v *= norm);
    // Caratteristiche con medie mobili
    let bands = erb_bands();
    let (mut fe, mut fs) = (vec![0f32; frames * ERB], vec![0f32; frames * 2 * DF]);
    let mut me: Vec<f32> = (0..ERB).map(|i| -60. - 30. * i as f32 / (ERB - 1) as f32).collect();
    let mut un: Vec<f32> = (0..DF).map(|i| 0.001 - 0.0009 * i as f32 / (DF - 1) as f32).collect();
    for t in 0..frames {
        let s = &sp[t * BINS..(t + 1) * BINS];
        let mut k = 0;
        for (b, &w) in bands.iter().enumerate() {
            let e = s[k..k + w].iter().map(|v| v.norm_sqr()).sum::<f32>() / w as f32;
            k += w;
            let v = (e + 1e-10).log10() * 10.;
            me[b] = v * (1. - ALPHA) + me[b] * ALPHA;
            fe[t * ERB + b] = (v - me[b]) / 40.;
        }
        for f in 0..DF {
            un[f] = s[f].norm() * (1. - ALPHA) + un[f] * ALPHA;
            let v = s[f] / un[f].sqrt();
            fs[t * DF + f] = v.re;
            fs[(frames + t) * DF + f] = v.im;
        }
    }
    let lim = undb(-limit_db.abs());
    let mut out = vec![Complex32::default(); frames * BINS];
    let mut g = nets()?.lock().map_err(|_| "Pulizia ferma.")?;
    const SEG: usize = 2000; // 20 s
    const WARM: usize = 300;
    let mut a = 0;
    while a < frames {
        p(a as f32 / frames as f32, "Tolgo i rumori")?;
        let from = a.saturating_sub(WARM);
        let to = (a + SEG + LOOK).min(frames);
        let s = to - from;
        let e = Tensor::from_array(([1, 1, s, ERB], fe[from * ERB..to * ERB].to_vec())).ctx("Pulizia")?;
        let mut c = fs[from * DF..to * DF].to_vec();
        c.extend_from_slice(&fs[(frames + from) * DF..(frames + to) * DF]);
        let c = Tensor::from_array(([1, 2, s, DF], c)).ctx("Pulizia")?;
        let Nets { enc, erb, df } = &mut *g;
        let o = enc.run(ort::inputs!["feat_erb" => e, "feat_spec" => c]).ctx("Pulizia non riuscita")?;
        let m = erb.run(ort::inputs!["emb" => &o["emb"], "e3" => &o["e3"], "e2" => &o["e2"], "e1" => &o["e1"], "e0" => &o["e0"]]).ctx("Pulizia non riuscita")?;
        let k = df.run(ort::inputs!["emb" => &o["emb"], "c0" => &o["c0"]]).ctx("Pulizia non riuscita")?;
        let m = m[0].try_extract_tensor::<f32>().ctx("Pulizia")?.1;
        let k = k[0].try_extract_tensor::<f32>().ctx("Pulizia")?.1;
        for t in a..(a + SEG).min(frames) {
            // Il modello guarda due quadri avanti
            let r = (t + LOOK).min(to - 1) - from;
            let src = &sp[t * BINS..(t + 1) * BINS];
            let dst = &mut out[t * BINS..(t + 1) * BINS];
            let mut q = 0;
            for (b, &w) in bands.iter().enumerate() {
                for f in q..q + w {
                    dst[f] = src[f] * m[r * ERB + b];
                }
                q += w;
            }
            for f in 0..DF {
                let mut z = Complex32::default();
                for i in 0..ORDER {
                    if let Some(u) = (t + i).checked_sub(LOOK).filter(|u| *u < frames) {
                        let j = (r * DF + f) * 2 * ORDER + 2 * i;
                        z += sp[u * BINS + f] * Complex32::new(k[j], k[j + 1]);
                    }
                }
                dst[f] = z;
            }
            for f in 0..BINS {
                dst[f] = dst[f] * (1. - lim) + src[f] * lim;
            }
        }
        a += SEG;
    }
    drop(g);
    let mut o = vec![0f32; frames * HOP + HOP];
    let mut sc = vec![Complex32::default(); BINS];
    for t in 0..frames {
        sc.copy_from_slice(&out[t * BINS..(t + 1) * BINS]);
        sc[0].im = 0.;
        sc[BINS - 1].im = 0.;
        bw.process(&mut sc, &mut buf).ctx("Pulizia")?;
        for i in 0..N {
            if let Some(k) = (t * HOP + i).checked_sub(HOP) {
                if k < o.len() {
                    o[k] += buf[i] * win[i];
                }
            }
        }
    }
    let mut z = resample(&o[..y.len()], 48_000, SR);
    z.resize(x.len(), 0.);
    p(1., "Tolgo i rumori")?;
    Ok(z)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bande_erb() {
        assert_eq!(erb_bands().iter().sum::<usize>(), BINS);
    }
}
