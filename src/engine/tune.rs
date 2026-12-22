//! Correzione dell'intonazione con timbro conservato (TD-PSOLA) e voci aggiunte.
use super::{
    dsp::midi_hz,
    melody::{Key, Note},
    pitch::{Curve, STEP},
    SR,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Follow {
    /// Le note del cantante originale
    Melodia,
    /// La scala della tonalità
    Scala,
    /// Il semitono più vicino
    Cromatica,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Tune {
    pub on: bool,
    pub follow: Follow,
    /// 0..1: quanto ogni nota va verso quella giusta
    pub amount: f32,
    /// Tempo per raggiungere la nota, in millisecondi
    pub speed: f32,
    /// 0..1: quanto si fermano le oscillazioni lente dentro la nota
    pub steady: f32,
    /// 0..1: quanto vibrato resta
    pub vibrato: f32,
}
impl Default for Tune {
    fn default() -> Self {
        Tune { on: true, follow: Follow::Melodia, amount: 0.85, speed: 60., steady: 0.5, vibrato: 1. }
    }
}

/// Di quante ottave il cantante sta sopra o sotto l'originale.
pub fn octave(notes: &[Note], guide: &Curve) -> i32 {
    let mut v = vec![];
    for n in notes {
        let g = guide_note(n, guide);
        if g > 0. {
            v.push(((n.midi - g) / 12.).round());
        }
    }
    super::dsp::median(&mut v) as i32
}
fn guide_note(n: &Note, g: &Curve) -> f32 {
    // Il centro della nota conta di più dei bordi: chi canta può arrivare un po' tardi
    let d = n.end - n.start;
    let (a, b) = (((n.start + d * 0.1) / STEP) as usize, ((n.end - d * 0.1) / STEP).ceil() as usize);
    let b = b.min(g.midi.len());
    if a >= b {
        return 0.;
    }
    let mut v: Vec<f32> = g.midi[a..b].iter().copied().filter(|m| *m > 0.).collect();
    if v.len() * 5 < (b - a) * 2 {
        return 0.;
    }
    super::dsp::median(&mut v)
}

/// Sceglie la nota giusta per ogni nota cantata. Quelle spostate a mano non si toccano.
pub fn targets(notes: &mut [Note], guide: Option<&Curve>, key: &Key, follow: Follow) {
    let oct = guide.map_or(0, |g| octave(notes, g));
    for n in notes.iter_mut().filter(|n| !n.edited) {
        n.to = match (follow, guide) {
            (Follow::Cromatica, _) => key.snap(n.midi),
            (Follow::Melodia, Some(g)) => {
                let r = guide_note(n, g);
                let t = key.snap(r) + 12. * oct as f32;
                // Troppo lontano: probabilmente un'altra melodia, voluta
                if r > 0. && (t - n.midi).abs() <= 3.5 { t } else { key.snap_scale(n.midi) }
            }
            _ => key.snap_scale(n.midi),
        };
    }
}

/// Spostamento in semitoni, un valore ogni 16 ms.
pub fn shifts(c: &Curve, notes: &[Note], t: &Tune) -> Vec<f32> {
    let n = c.midi.len();
    let mut s = vec![0f32; n];
    let mut hit = vec![false; n];
    for note in notes {
        let (a, b) = ((note.start / STEP).round() as usize, ((note.end / STEP).round() as usize).min(n));
        if a >= b {
            continue;
        }
        let m = &c.midi[a..b];
        for i in a..b {
            let k = i - a;
            let w = &m[k.saturating_sub(6)..(k + 7).min(m.len())];
            let mean = w.iter().sum::<f32>() / w.len() as f32;
            let drift = (mean - note.midi).clamp(-1.5, 1.5);
            let wave = m[k] - mean;
            // Una nota spostata a mano arriva sempre a destinazione
            let am = if note.edited { 1. } else { t.amount };
            s[i] = am * (note.to - note.midi - t.steady * drift - (1. - t.vibrato) * wave);
            hit[i] = true;
        }
    }
    // Passaggio graduale tra le note, dentro lo stesso tratto cantato
    let sig = (t.speed / 1000. / STEP as f32 / 2.).max(0.01);
    let r = (3. * sig).ceil() as isize;
    let src = s.clone();
    for i in 0..n {
        if !hit[i] {
            continue;
        }
        let (mut a, mut w) = (0., 0.);
        for dir in [-1isize, 1] {
            for d in (if dir < 0 { 0 } else { 1 })..=r {
                let j = i as isize + dir * d;
                if j < 0 || j >= n as isize || !hit[j as usize] {
                    break;
                }
                let g = (-0.5 * (d as f32 / sig).powi(2)).exp();
                a += src[j as usize] * g;
                w += g;
            }
        }
        s[i] = a / w;
    }
    s
}

fn hermite(x: &[f32], p: f64) -> f32 {
    let i = p.floor();
    let f = (p - i) as f32;
    let g = |k: isize| usize::try_from(i as isize + k).ok().and_then(|k| x.get(k)).copied().unwrap_or(0.);
    let (a, b, c, d) = (g(-1), g(0), g(1), g(2));
    let (m, n) = (0.5 * (c - a), 0.5 * (d - b));
    ((2. * b - 2. * c + m + n) * f + (-3. * b + 3. * c - 2. * m - n)) * f * f + m * f + b
}

#[derive(Clone, Copy)]
struct Mark {
    at: f64,
    voiced: bool,
}

/// Punti di riferimento: uno per periodo nelle note, ogni 5 ms altrove.
fn marks(x: &[f32], c: &Curve) -> Vec<Mark> {
    let gap = SR as f64 * 0.005;
    let mut out = vec![Mark { at: 0., voiced: false }];
    let n = x.len() as f64;
    let mut pos = gap;
    let mut on = false;
    while pos < n {
        let m = c.at(pos / SR as f64);
        if m <= 0. {
            out.push(Mark { at: pos, voiced: false });
            on = false;
            pos += gap;
            continue;
        }
        let per = SR as f64 / midi_hz(m) as f64;
        if !on {
            // Primo periodo: si parte dal picco
            let (a, b) = (pos as usize, ((pos + per) as usize).min(x.len()));
            if let Some(k) = (a..b).max_by(|i, j| x[*i].abs().total_cmp(&x[*j].abs())) {
                pos = (k as f64).max(pos);
            }
            on = true;
            out.push(Mark { at: pos, voiced: true });
            pos += per;
            continue;
        }
        // Il punto che più somiglia al periodo precedente
        let prev = out[out.len() - 1].at;
        let h = (per * 0.5) as isize;
        let r = (per * 0.18).max(2.) as isize;
        let (p0, q0) = (prev.round() as isize, (prev + per).round() as isize);
        let score = |q: isize| -> f32 {
            let (mut ab, mut bb, mut aa) = (0f32, 1e-9f32, 1e-9f32);
            for k in -h..=h {
                let (Some(a), Some(b)) = (usize::try_from(p0 + k).ok().and_then(|i| x.get(i)), usize::try_from(q + k).ok().and_then(|i| x.get(i))) else { continue };
                ab += a * b;
                aa += a * a;
                bb += b * b;
            }
            ab / (aa * bb).sqrt() - 0.15 * ((q - q0) as f32 / r as f32).powi(2)
        };
        let (mut best, mut bs) = (q0, f32::MIN);
        let mut v = vec![0f32; (2 * r + 1) as usize];
        for q in q0 - r..=q0 + r {
            let s = score(q);
            v[(q - q0 + r) as usize] = s;
            if s > bs {
                (best, bs) = (q, s);
            }
        }
        let k = (best - q0 + r) as usize;
        let mut f = 0.;
        if k > 0 && k + 1 < v.len() {
            let d = v[k - 1] - 2. * v[k] + v[k + 1];
            if d.abs() > 1e-9 {
                f = (0.5 * (v[k - 1] - v[k + 1]) / d).clamp(-0.5, 0.5) as f64;
            }
        }
        // `prev` era arrotondato: si conserva la sua parte frazionaria
        let at = (best as f64 + f + (prev - p0 as f64)).max(prev + per * 0.6);
        out.push(Mark { at, voiced: true });
        pos = at + per;
    }
    out.push(Mark { at: n, voiced: false });
    out
}

/// Applica gli spostamenti a una voce mono. `formant` > 1 schiarisce il timbro, < 1 lo scurisce.
pub fn shift(x: &[f32], c: &Curve, s: &[f32], formant: f32) -> Vec<f32> {
    let mk = marks(x, c);
    let n = x.len();
    let (mut y, mut w) = (vec![0f32; n], vec![0f32; n]);
    // Un tratto cantato che non cambia resta l'originale
    let mut wet = vec![0u8; mk.len()];
    let mut i = 0;
    while i < mk.len() {
        let a = i;
        while i < mk.len() && mk[i].voiced == mk[a].voiced {
            i += 1;
        }
        let used = mk[a].voiced && ((formant - 1.).abs() > 0.002 || mk[a..i].iter().any(|m| s.get((m.at / SR as f64 / STEP) as usize).is_some_and(|v| v.abs() > 0.02)));
        wet[a..i].fill(used as u8);
    }
    let mut k = 1;
    let mut t = mk.get(1).map_or(0., |m| m.at);
    while k + 1 < mk.len() && t < n as f64 {
        while k + 2 < mk.len() && (mk[k + 1].at - t).abs() < (mk[k].at - t).abs() {
            k += 1;
        }
        let m = mk[k];
        if !m.voiced {
            t = m.at; // fuori dalle note si torna in fase con l'originale
        }
        let (l, r) = (m.at - mk[k - 1].at, mk[k + 1].at - m.at);
        let ratio = if m.voiced { 2f64.powf(s.get((m.at / SR as f64 / STEP) as usize).copied().unwrap_or(0.) as f64 / 12.) } else { 1. };
        let ext = (1. / ratio).clamp(1., 1.12);
        let (gl, gr) = (l * ext, r * ext);
        let (a, b) = ((t - gl).ceil().max(0.) as usize, ((t + gr).floor() as usize).min(n.saturating_sub(1)));
        let fm = if m.voiced { formant as f64 } else { 1. };
        for i in a..=b {
            let d = i as f64 - t;
            let u = if d < 0. { -d / gl } else { d / gr };
            let h = 0.5 + 0.5 * (std::f64::consts::PI * u).cos() as f32;
            y[i] += h * hermite(x, m.at + d * fm);
            w[i] += h;
        }
        let next = if m.voiced { t + r / ratio } else { mk[k + 1].at };
        t = next.max(t + 8.);
        if !m.voiced {
            k += 1;
        }
    }
    // Miscela con l'originale, 4 ms di passaggio
    let mut mix = vec![0f32; n];
    for q in 0..mk.len() - 1 {
        if wet[q] == 1 {
            let (a, b) = (mk[q].at as usize, (mk[q + 1].at as usize).min(n));
            mix[a.min(b)..b].fill(1.);
        }
    }
    let g = 1. - (-1. / (0.002 * SR as f32)).exp();
    for dir in 0..2 {
        let mut e = 0f32;
        for i in 0..n {
            let i = if dir == 0 { i } else { n - 1 - i };
            e += g * (mix[i] - e);
            mix[i] = e;
        }
    }
    for i in 0..n {
        let v = y[i] / w[i].max(0.75);
        y[i] = x[i] + (v - x[i]) * mix[i];
    }
    y
}

/// Una voce di coro.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Choir {
    /// "midi1".."midi3" (controcanto scritto nel MIDI), "terza+", "terza-", "quinta+", "sesta-", "ottava+", "ottava-", "doppia"
    pub kind: String,
    pub on: bool,
    pub gain: f32,
    /// -1 sinistra, 1 destra
    pub pan: f32,
}
impl Default for Choir {
    fn default() -> Self {
        Choir { kind: "terza+".into(), on: false, gain: 0.5, pan: 0. }
    }
}
pub fn choirs() -> Vec<Choir> {
    [("terza+", 0.45, 0.45), ("terza-", 0.45, -0.45), ("quinta+", 0.35, 0.7), ("sesta-", 0.35, -0.7), ("ottava+", 0.25, 0.2), ("ottava-", 0.4, -0.2), ("doppia", 0.5, 0.8)].iter().map(|(k, g, p)| Choir { kind: (*k).into(), on: false, gain: *g, pan: *p }).collect()
}

/// Aggiunge o toglie i canali del controcanto scritto nel MIDI, conservando le regolazioni.
pub fn set_written(v: &mut Vec<Choir>, n: usize) {
    let old: Vec<Choir> = v.iter().filter(|c| c.kind.starts_with("midi")).cloned().collect();
    v.retain(|c| !c.kind.starts_with("midi"));
    for (i, (gain, pan)) in [(0.5, 0.4), (0.5, -0.4), (0.4, 0.7)].into_iter().take(n).enumerate() {
        let kind = format!("midi{}", i + 1);
        let c = old.iter().find(|c| c.kind == kind).cloned().unwrap_or(Choir { kind, on: true, gain, pan });
        v.insert(i, c);
    }
}

/// Canta la voce (già intonata) sulla linea scritta nel MIDI, e tace dove la linea tace.
/// `oct`: di quante ottave chi canta sta sopra o sotto la melodia.
pub fn written(x: &[f32], c: &Curve, notes: &[Note], line: &Curve, oct: i32, kind: &str) -> Vec<f32> {
    const SHORT: usize = 7; // circa un decimo di secondo
    let len = c.midi.len();
    let (mut s, mut on, mut note) = (vec![0f32; len], vec![false; len], vec![false; len]);
    let mut rng = kind.bytes().fold(11u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    let mut rnd = || {
        rng ^= rng << 13;
        rng ^= rng >> 17;
        rng ^= rng << 5;
        rng as f32 / u32::MAX as f32 * 2. - 1.
    };
    for n in notes {
        let (a, b) = ((n.start / STEP).round() as usize, ((n.end / STEP).round() as usize).min(len));
        if a >= b {
            continue;
        }
        note[a..b].fill(true);
        // Tratti di linea durante questa nota: (nota, quadri)
        let mut runs: Vec<(f32, usize)> = vec![];
        for i in a..b {
            let h = line.midi.get(i).copied().unwrap_or(0.);
            match runs.last_mut() {
                Some(r) if r.0 == h => r.1 += 1,
                _ => runs.push((h, 1)),
            }
        }
        let full: usize = runs.iter().filter(|r| r.0 > 0.).map(|r| r.1).sum();
        if full < SHORT.min(b - a) {
            continue;
        }
        // Chi canta non è mai preciso al centesimo: i ritagli si uniscono al tratto vicino
        while runs.len() > 1 {
            let Some(i) = (0..runs.len()).filter(|i| runs[*i].1 < SHORT || (runs[*i].0 == 0. && full * 5 >= (b - a) * 2)).min_by_key(|i| runs[*i].1) else { break };
            let near = match (i.checked_sub(1), (i + 1 < runs.len()).then_some(i + 1)) {
                (Some(p), Some(q)) => if runs[p].1 >= runs[q].1 { p } else { q },
                (p, q) => p.or(q).unwrap_or(0),
            };
            runs[near].1 += runs[i].1;
            runs.remove(i);
            runs.dedup_by(|b, a| a.0 == b.0 && { a.1 += b.1; true });
        }
        let off = 0.07 * rnd();
        let mut i = a;
        for (h, k) in runs {
            if h > 0. {
                let mut d = h + 12. * oct as f32 - n.to;
                while d > 12.5 { d -= 12. }
                while d < -12.5 { d += 12. }
                s[i..i + k].fill(d + off);
                on[i..i + k].fill(true);
            }
            i += k;
        }
        // Passaggio morbido quando la linea si muove sotto una nota tenuta
        let src = s[a..b].to_vec();
        for i in a..b {
            if on[i] {
                let v: Vec<f32> = (i.saturating_sub(2).max(a)..(i + 3).min(b)).filter(|j| on[*j]).map(|j| src[j - a]).collect();
                s[i] = v.iter().sum::<f32>() / v.len() as f32;
            }
        }
    }
    let ph = rnd() * 3.;
    s.iter_mut().enumerate().for_each(|(i, v)| *v += 0.05 * (i as f32 * 0.021 + ph).sin());
    let mut used: Vec<f32> = s.iter().zip(&on).filter(|x| *x.1).map(|x| *x.0).collect();
    let form = if used.is_empty() || super::dsp::median(&mut used) >= 0. { 1.03 } else { 0.97 };
    let y = shift(x, c, &s, form);
    // Le consonanti attorno a una nota le appartengono, purché non siano dentro un'altra nota
    const EDGE: usize = 9;
    let open: Vec<bool> = (0..len).map(|i| on[i] || (!note[i] && on[i.saturating_sub(EDGE)..(i + EDGE + 1).min(len)].iter().any(|v| *v))).collect();
    let mut g: Vec<f32> = (0..x.len()).map(|i| open.get((i as f64 / SR as f64 / STEP) as usize).is_some_and(|v| *v) as u8 as f32).collect();
    let k = 1. - (-1. / (0.008 * SR as f32)).exp();
    for dir in 0..2 {
        let mut e = 0f32;
        for i in 0..g.len() {
            let i = if dir == 0 { i } else { g.len() - 1 - i };
            e += k * (g[i] - e);
            g[i] = e;
        }
    }
    let d = (SR as f32 * (0.016 + 0.008 * rnd())) as usize;
    let mut o = vec![0.; x.len()];
    for i in d..x.len() {
        o[i] = y[i - d] * g[i - d];
    }
    o
}

/// Canta la voce (già intonata) su un'altra linea. Ogni voce ha piccole imprecisioni sue.
pub fn harmony(x: &[f32], c: &Curve, notes: &[Note], key: &Key, kind: &str) -> Vec<f32> {
    let k = match kind {
        "terza+" => 2,
        "terza-" => -2,
        "quinta+" => 4,
        "sesta-" => -5,
        _ => 0,
    };
    let fixed = match kind {
        "ottava+" => 12.,
        "ottava-" => -12.,
        _ => 0.,
    };
    let seed = kind.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    let mut rng = seed;
    let mut rnd = || {
        rng ^= rng << 13;
        rng ^= rng >> 17;
        rng ^= rng << 5;
        rng as f32 / u32::MAX as f32 * 2. - 1.
    };
    let mut s = vec![0f32; c.midi.len()];
    for n in notes {
        let d = if k != 0 { key.degree(n.to, k) - n.to } else { fixed } + 0.07 * rnd();
        let (a, b) = ((n.start / STEP).round() as usize, ((n.end / STEP).round() as usize).min(s.len()));
        if a < b {
            s[a..b].fill(d);
        }
    }
    let ph = rnd() * 3.;
    for (i, v) in s.iter_mut().enumerate() {
        *v += 0.05 * (i as f32 * 0.021 + ph).sin();
    }
    let form = match kind {
        "ottava+" => 1.06,
        "ottava-" => 0.94,
        "doppia" => 0.985,
        _ if k > 0 => 1.03,
        _ => 0.97,
    };
    let y = shift(x, c, &s, form);
    // Entrata leggermente diversa: 8-24 ms
    let d = (SR as f32 * (0.016 + 0.008 * rnd())) as usize;
    let mut o = vec![0.; x.len()];
    if d < x.len() {
        o[d..].copy_from_slice(&y[..x.len() - d]);
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::dsp::{hz_midi, rms};
    /// Una "vocale": impulsi filtrati da tre formanti.
    pub fn vowel(m: impl Fn(f64) -> f32, secs: f64) -> Vec<f32> {
        let n = (secs * SR as f64) as usize;
        let mut ph = 0f64;
        let mut x: Vec<f32> = (0..n)
            .map(|i| {
                let f = midi_hz(m(i as f64 / SR as f64)) as f64;
                ph += f / SR as f64;
                let h = (9000. / f) as usize;
                (1..=h).map(|k| (std::f64::consts::TAU * ph * k as f64).cos() as f32).sum::<f32>() / h as f32
            })
            .collect();
        let mut o = vec![0f32; n];
        for (f, g) in [(650., 1.), (1080., 0.5), (2650., 0.25)] {
            let mut y = x.clone();
            crate::engine::dsp::Biquad::bandpass(f, f / 90.).all(&mut y);
            o.iter_mut().zip(&y).for_each(|(a, b)| *a += b * g);
        }
        let r = rms(&o);
        o.iter_mut().for_each(|v| *v *= 0.12 / r);
        x.clear();
        o
    }
    fn pitch_at(x: &[f32], t: f64) -> f32 {
        let i = (t * SR as f64) as usize;
        crate::engine::pitch::yin(&x[i..i + 2048], SR).map_or(0., |p| p.0)
    }
    #[test]
    fn sposta_senza_cambiare_timbro() {
        for (from, d) in [(57., 1.), (57., -1.), (50., 0.4), (69., 2.), (64., -3.), (60., 4.), (60., 12.), (60., -12.)] {
            let x = vowel(|_| from, 1.5);
            let want = vowel(|_| from + d, 1.5);
            let c = Curve { midi: vec![from; 100] };
            let y = shift(&x, &c, &vec![d; 100], 1.);
            let p = pitch_at(&y, 0.7);
            assert!((p - from - d).abs() < 0.06, "{from}+{d}: {p}");
            // Confronto con la stessa vocale cantata davvero a quell'altezza
            let r = rms(&y[20000..50000]) / rms(&want[20000..50000]);
            assert!((0.6..1.6).contains(&r), "{from}+{d}: livello {r}");
            let st = crate::engine::dsp::Stft::new(1024, 512);
            let env = |x: &[f32]| -> Vec<f32> {
                let s = st.forward(&x[20000..50000]);
                (0..24).map(|b| (s.chunks(513).map(|f| f[2 + b * 5..7 + b * 5].iter().map(|v| v.norm_sqr()).sum::<f32>()).sum::<f32>() + 1e-3).log10() * 10.).collect()
            };
            let (a, b) = (env(&y), env(&want));
            let m = a.iter().zip(&b).map(|(p, q)| p - q).sum::<f32>() / 24.;
            let e = (a.iter().zip(&b).map(|(p, q)| (p - q - m).powi(2)).sum::<f32>() / 24.).sqrt();
            eprintln!("{from:+} {d:+}: nota {p:.2}, livello {r:.2}, timbro {e:.1} dB");
        }
    }
    #[test]
    fn non_tocca_chi_e_intonato() {
        let x = vowel(|_| 60., 1.);
        let c = Curve { midi: vec![60.; 70] };
        assert_eq!(shift(&x, &c, &[0.; 70], 1.), x);
    }
    #[test]
    fn corregge_e_conserva_il_vibrato() {
        // Nota calante di 40 centesimi, con vibrato
        let f = |t: f64| 59.6 + 0.35 * (t * 35.).sin() as f32;
        let x = vowel(f, 2.);
        let c = Curve { midi: (0..125).map(|i| f(i as f64 * STEP)).collect() };
        let mut n = crate::engine::melody::notes(&c);
        assert_eq!(n.len(), 1);
        targets(&mut n, None, &Key::default(), Follow::Scala);
        assert_eq!(n[0].to, 60.);
        let y = shift(&x, &c, &shifts(&c, &n, &Tune { amount: 1., ..Default::default() }), 1.);
        let v: Vec<f32> = (10..80).map(|i| pitch_at(&y, i as f64 * 0.02)).collect();
        let mean = v.iter().sum::<f32>() / v.len() as f32;
        let sd = (v.iter().map(|p| (p - mean).powi(2)).sum::<f32>() / v.len() as f32).sqrt();
        assert!((mean - 60.).abs() < 0.08, "media {mean}");
        assert!((0.17..0.32).contains(&sd), "vibrato {sd}");
        let y = shift(&x, &c, &shifts(&c, &n, &Tune { amount: 1., vibrato: 0., steady: 1., speed: 0., ..Default::default() }), 1.);
        let v: Vec<f32> = (10..80).map(|i| pitch_at(&y, i as f64 * 0.02)).collect();
        let sd = (v.iter().map(|p| (p - 60.).powi(2)).sum::<f32>() / v.len() as f32).sqrt();
        assert!(sd < 0.12, "voce piatta {sd}");
    }
    #[test]
    fn canta_la_linea_scritta() {
        // Una nota lunga: sotto, la linea sale da mi a fa; poi una seconda nota senza controcanto
        let x = vowel(|t| if t < 2. { 60. } else { 62. }, 3.);
        let c = Curve { midi: (0..188).map(|i| if i < 125 { 60. } else { 62. }).collect() };
        let n = vec![Note { start: 0., end: 2., midi: 60., to: 60., edited: false }, Note { start: 2., end: 3., midi: 62., to: 62., edited: false }];
        // La linea è scritta un'ottava sopra, come la melodia, e sfora un po' nella nota dopo
        let l = Curve { midi: (0..188).map(|i| if i < 62 { 76. } else if i < 129 { 77. } else { 0. }).collect() };
        let y = written(&x, &c, &n, &l, -1, "midi1");
        assert!((pitch_at(&y, 0.5) - 64.).abs() < 0.2 && (pitch_at(&y, 1.5) - 65.).abs() < 0.2, "{} {}", pitch_at(&y, 0.5), pitch_at(&y, 1.5));
        assert!(rms(&y[SR * 22 / 10..SR * 29 / 10]) < 0.01 * rms(&y[SR / 2..SR]), "deve tacere");
        let mut v = choirs();
        set_written(&mut v, 2);
        v[1].on = false;
        set_written(&mut v, 3);
        assert_eq!(v.iter().map(|c| c.on as u8).sum::<u8>(), 2);
        set_written(&mut v, 0);
        assert_eq!(v.len(), 7);
    }
    #[test]
    fn segue_la_melodia_un_ottava_sotto() {
        let g = Curve { midi: [vec![72.02; 60], vec![76.; 60]].concat() };
        let mut n = vec![Note { start: 0.1, end: 0.9, midi: 59.2, to: 0., edited: false }, Note { start: 1., end: 1.8, midi: 65.2, to: 0., edited: false }];
        targets(&mut n, Some(&g), &Key::default(), Follow::Melodia);
        assert_eq!((n[0].to, n[1].to), (60., 64.));
        let _ = hz_midi(440.);
    }
}
