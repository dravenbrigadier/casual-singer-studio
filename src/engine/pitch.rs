//! Intonazione: rete SwiftF0 per l'analisi accurata, YIN per l'ago in tempo reale.
use super::{dsp::hz_midi, dsp::resample, onnx, Ctx, Res, SR};
use ort::value::Tensor;
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, OnceLock};

/// Passo della curva: 256 campioni a 16 kHz.
pub const STEP: f64 = 0.016;
static NET: OnceLock<Res<Mutex<ort::session::Session>>> = OnceLock::new();

/// Curva dell'intonazione: un valore MIDI ogni 16 ms, 0 dove non c'è una nota.
#[derive(Clone, Default, Serialize, Deserialize, Debug)]
pub struct Curve {
    pub midi: Vec<f32>,
}
impl Curve {
    /// Nota al secondo `t`, interpolata tra valori vicini.
    pub fn at(&self, t: f64) -> f32 {
        let p = (t / STEP).max(0.);
        let i = p as usize;
        let (a, b) = (self.midi.get(i).copied().unwrap_or(0.), self.midi.get(i + 1).copied().unwrap_or(0.));
        match (a > 0., b > 0.) {
            (true, true) if (a - b).abs() < 4. => a + (b - a) * (p - i as f64) as f32,
            (true, _) if p - (i as f64) < 0.5 || b <= 0. => a,
            (_, true) => b,
            _ => 0.,
        }
    }
}

/// Analizza una voce (mono, 44,1 kHz).
pub fn detect(x: &[f32]) -> Res<Curve> {
    let net = NET.get_or_init(|| onnx::cpu(onnx::Src::Mem(include_bytes!("../../assets/swiftf0.onnx"))).map(Mutex::new)).as_ref().map_err(|e| e.clone())?;
    let mut y = resample(x, SR, 16_000);
    // Il modello lavora meglio a volume normale
    let pk = y.iter().fold(0f32, |m, v| m.max(v.abs()));
    if pk < 1e-4 {
        return Ok(Curve { midi: vec![0.; (y.len() / 256).max(1)] });
    }
    y.iter_mut().for_each(|v| *v *= 0.7 / pk);
    let n = (y.len() / 256).max(1);
    let (mut f, mut c) = (Vec::with_capacity(n), Vec::with_capacity(n));
    let mut s = 0;
    while s < n {
        let e = (s + 1875).min(n);
        let l = s.saturating_sub(11);
        let mut w = y[l * 256..if e < n { ((e + 10) * 256).min(y.len()) } else { y.len() }].to_vec();
        w.resize(w.len().max(2048), 0.);
        let len = w.len();
        let mut g = net.lock().map_err(|_| "Analisi dell'intonazione ferma.")?;
        let o = g
            .run(ort::inputs!["audio" => Tensor::from_array(([1, len], w)).ctx("Intonazione")?, "fmin" => Tensor::from_array(ndarray::arr0(60f32)).ctx("Intonazione")?, "fmax" => Tensor::from_array(ndarray::arr0(1250f32)).ctx("Intonazione")?])
            .ctx("Analisi dell'intonazione non riuscita")?;
        // A seconda della versione, il modello risponde con 32 o 64 bit
        let get = |k: &str| -> Res<Vec<f32>> {
            match o[k].try_extract_tensor::<f32>() {
                Ok(v) => Ok(v.1.to_vec()),
                Err(_) => Ok(o[k].try_extract_tensor::<f64>().ctx("Intonazione")?.1.iter().map(|v| *v as f32).collect()),
            }
        };
        let (p, k) = (get("pitch")?, get("confidence")?);
        f.extend_from_slice(&p[s - l..e - l]);
        c.extend_from_slice(&k[s - l..e - l]);
        s = e;
    }
    // Soglia di livello: il respiro e i rientri della base non sono note
    let lev: Vec<f32> = (0..n).map(|i| super::dsp::db(super::dsp::rms(&y[i * 256..((i + 1) * 256).min(y.len())]))).collect();
    let mut sorted = lev.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let floor = (sorted[(n * 95 / 100).min(n - 1)] - 38.).max(-62.);
    let mut m: Vec<f32> = (0..n).map(|i| if c[i] >= 0.5 && lev[i] > floor { hz_midi(f[i]) } else { 0. }).collect();
    clean(&mut m);
    Ok(Curve { midi: m })
}

/// Toglie isole brevissime, chiude buchi di un quadro e corregge i salti d'ottava isolati.
fn clean(m: &mut [f32]) {
    let n = m.len();
    for i in 1..n.saturating_sub(1) {
        if m[i] == 0. && m[i - 1] > 0. && m[i + 1] > 0. && (m[i - 1] - m[i + 1]).abs() < 1.5 {
            m[i] = 0.5 * (m[i - 1] + m[i + 1]);
        }
    }
    let mut i = 0;
    while i < n {
        if m[i] == 0. {
            i += 1;
            continue;
        }
        let a = i;
        while i < n && m[i] > 0. {
            i += 1;
        }
        if i - a < 3 {
            m[a..i].fill(0.);
            continue;
        }
        // Tratti brevi distanti circa un'ottava da ciò che li circonda
        let seg = &mut m[a..i];
        let src = seg.to_vec();
        for (k, v) in seg.iter_mut().enumerate() {
            let mut w = src[k.saturating_sub(9)..(k + 10).min(src.len())].to_vec();
            let d = *v - super::dsp::median(&mut w);
            if (d.abs() - 12.).abs() < 1. {
                *v -= 12. * d.signum();
            }
        }
    }
}

/// Nota istantanea con il metodo YIN: (MIDI, sicurezza 0..1). `x`: circa 46 ms.
pub fn yin(x: &[f32], sr: usize) -> Option<(f32, f32)> {
    let half = x.len() / 2;
    let (lo, hi) = (sr / 1200, (sr / 65).min(half - 1));
    let mut d = vec![0f32; hi + 1];
    for (t, o) in d.iter_mut().enumerate().skip(1) {
        *o = x[..half].iter().zip(&x[t..t + half]).map(|(a, b)| (a - b) * (a - b)).sum();
    }
    let mut run = 0.;
    for (t, v) in d.iter_mut().enumerate().skip(1) {
        run += *v;
        *v *= t as f32 / run.max(1e-12);
    }
    let mut t = lo.max(2);
    while t < hi {
        if d[t] < 0.18 {
            while t + 1 < hi && d[t + 1] < d[t] {
                t += 1;
            }
            let (a, b, c) = (d[t - 1], d[t], d[t + 1]);
            let q = a - 2. * b + c;
            let off = if q.abs() > 1e-9 { 0.5 * (a - c) / q } else { 0. };
            return Some((hz_midi(sr as f32 / (t as f32 + off.clamp(-1., 1.))), 1. - b));
        }
        t += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn yin_trova_il_la() {
        let x: Vec<f32> = (0..2048).map(|i| (i as f32 * std::f32::consts::TAU * 220. / 44100.).sin()).collect();
        let (m, _) = yin(&x, 44100).unwrap();
        assert!((m - 57.).abs() < 0.05, "{m}");
    }
    #[test]
    fn rete_trova_la_nota() {
        if std::env::var_os("ORT_DYLIB_PATH").is_none() {
            return;
        }
        let x: Vec<f32> = (0..88200)
            .map(|i| {
                let p = i as f32 * std::f32::consts::TAU * 330. / 44100.;
                (1..8).map(|h| (p * h as f32).sin() / h as f32).sum::<f32>() * 0.2
            })
            .collect();
        let c = detect(&x).unwrap();
        assert!((c.at(1.) - hz_midi(330.)).abs() < 0.1, "{}", c.at(1.));
    }
}
