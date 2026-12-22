//! Separazione della voce dalla base con le reti MDX-Net di Ultimate Vocal Remover.
use super::{dsp::Stereo, dsp::Stft, onnx::Net, Prog, Res};
use realfft::num_complex::Complex32;

const HOP: usize = 1024;

/// Parametri con cui è stata addestrata ogni rete.
#[derive(Clone, Copy, Debug)]
pub struct Mdx {
    pub n_fft: usize,
    pub dim_f: usize,
    pub dim_t: usize,
    pub gain: f32,
}

/// Applica una rete MDX a tutto il brano. `twice`: media con il segnale invertito, meno residui.
pub fn run(net: &Net, m: Mdx, x: &Stereo, twice: bool, p: Prog, what: &str) -> Res<Stereo> {
    let st = Stft::new(m.n_fft, HOP);
    let chunk = HOP * (m.dim_t - 1);
    let trim = m.n_fft / 2;
    let gen = chunk - 2 * trim;
    // Finestre sovrapposte per un quarto, con dissolvenza
    let fade = gen / 4;
    let step = gen - fade;
    let n = x.len();
    let count = n.div_ceil(step).max(1);
    let (mut out, mut wsum) = (Stereo::zeros(n), vec![0f32; n]);
    let bins = st.bins();
    for c in 0..count {
        p(c as f32 / count as f32, what)?;
        let start = (c * step) as isize - trim as isize - (fade / 2) as isize;
        let cut = |s: &[f32]| -> Vec<f32> { (0..chunk as isize).map(|i| usize::try_from(start + i).ok().and_then(|k| s.get(k)).copied().unwrap_or(0.)).collect() };
        let specs = [st.forward(&cut(&x.l)), st.forward(&cut(&x.r))];
        let mut inp = vec![0f32; 4 * m.dim_f * m.dim_t];
        for (ch, s) in specs.iter().enumerate() {
            for t in 0..m.dim_t {
                // Le prime tre righe (continua e sub-bassi) si azzerano, come nell'addestramento
                for f in 3..m.dim_f.min(bins) {
                    let v = s[t * bins + f];
                    inp[(2 * ch * m.dim_f + f) * m.dim_t + t] = v.re;
                    inp[((2 * ch + 1) * m.dim_f + f) * m.dim_t + t] = v.im;
                }
            }
        }
        let shape = [1, 4, m.dim_f, m.dim_t];
        let y = if twice {
            let neg = net.run(shape, inp.iter().map(|v| -v).collect())?;
            let mut y = net.run(shape, inp)?;
            y.iter_mut().zip(&neg).for_each(|(a, b)| *a = 0.5 * (*a - b));
            y
        } else {
            net.run(shape, inp)?
        };
        for (ch, dst) in [&mut out.l, &mut out.r].into_iter().enumerate() {
            let mut s = vec![Complex32::default(); bins * m.dim_t];
            for t in 0..m.dim_t {
                for f in 0..m.dim_f.min(bins) {
                    s[t * bins + f] = Complex32::new(y[(2 * ch * m.dim_f + f) * m.dim_t + t], y[((2 * ch + 1) * m.dim_f + f) * m.dim_t + t]);
                }
            }
            let w = st.inverse(&s, chunk);
            for i in 0..gen {
                let Ok(k) = usize::try_from(start + (trim + i) as isize) else { continue };
                if k >= n {
                    break;
                }
                let g = ((i.min(gen - 1 - i) as f32 + 0.5) / fade as f32).min(1.);
                dst[k] += w[trim + i] * g * m.gain;
                if ch == 0 {
                    wsum[k] += g;
                }
            }
        }
    }
    for i in 0..n {
        let g = wsum[i].max(1e-3);
        out.l[i] /= g;
        out.r[i] /= g;
    }
    p(1., what)?;
    Ok(out)
}

pub fn minus(a: &Stereo, b: &Stereo) -> Stereo {
    let f = |x: &[f32], y: &[f32]| x.iter().zip(y).map(|(p, q)| p - q).collect();
    Stereo::new(f(&a.l, &b.l), f(&a.r, &b.r))
}
