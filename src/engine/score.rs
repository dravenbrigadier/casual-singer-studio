//! Punteggio: confronto con la melodia del cantante originale.
use super::{
    melody::{notes, phrases, Note},
    pitch::{Curve, STEP},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Score {
    pub total: u32,
    pub pitch: u32,
    pub timing: u32,
    pub cover: u32,
    /// Tendenza: negativa = calante, positiva = crescente (centesimi di semitono)
    pub cents: f32,
    /// Ritardo medio in millisecondi (negativo = in anticipo)
    pub late: f32,
    pub phrases: Vec<Part>,
    /// Nota per nota, all'altezza a cui si è cantato
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<Hit>,
    /// Dalla nota più bassa alla più alta tenute davvero
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<[f32; 2]>,
}
/// Come è venuta una nota della tastiera, sommando tutte le volte che c'era.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Hit {
    pub midi: u8,
    /// Secondi cantati
    pub secs: f32,
    /// Quanta parte era intonata, da 0 a 1
    pub good: f32,
    /// Scarto medio in centesimi di semitono
    pub cents: f32,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Part {
    pub start: f64,
    pub end: f64,
    pub score: u32,
}

/// Distanza dalla nota giusta, senza contare le ottave.
fn off(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(12.);
    if d > 6. { d - 12. } else { d }
}

/// Ritardo della voce rispetto all'originale, in secondi: quello che fa coincidere meglio le melodie.
pub fn delay(me: &Curve, guide: &Curve) -> f64 {
    let sim = |lag: f64| -> f32 {
        let mut s = 0.;
        for (i, g) in guide.midi.iter().enumerate().step_by(2) {
            let u = me.at(i as f64 * STEP + lag);
            s += match (*g > 0., u > 0.) {
                (true, true) => (-(off(u, *g) / 0.7).powi(2)).exp(),
                (true, false) | (false, true) => -0.3,
                _ => 0.,
            };
        }
        s
    };
    // Si cerca più lontano di quanto si corregga: se il punto giusto è oltre, non se ne inventa uno più vicino
    (-120..=120).map(|k| k as f64 * 0.005).max_by(|a, b| (sim(*a) - a.abs() as f32).total_cmp(&(sim(*b) - b.abs() as f32))).unwrap_or(0.)
}

/// Quadri centrati, quadri cantati, quadri totali, ritardo dell'attacco (NaN se manca).
fn note_score(n: &Note, me: &Curve, guide: &Curve) -> (f32, f32, f32, f32) {
    let (a, b) = ((n.start / STEP) as usize, (n.end / STEP) as usize);
    let (mut hit, mut sung, mut tot) = (0f32, 0f32, 0f32);
    for i in a..b {
        let g = guide.midi.get(i).copied().unwrap_or(0.);
        if g <= 0. {
            continue;
        }
        tot += 1.;
        let u = me.midi.get(i).copied().unwrap_or(0.);
        if u <= 0. {
            continue;
        }
        sung += 1.;
        // Contro la nota centrale, per non penalizzare un vibrato diverso
        let d = if off(u, g).abs() < off(u, n.midi).abs() { off(u, g) } else { off(u, n.midi) };
        // Fino a un quarto di tono è intonato; oltre un semitono e mezzo è un'altra nota
        hit += (1. - (d.abs() - 0.4) / 1.1).clamp(0., 1.);
    }
    // Attacco: il primo quadro in cui la voce entra vicino all'inizio della nota
    let look = 20isize;
    let on = |i: isize| usize::try_from(i).ok().and_then(|i| me.midi.get(i)).is_some_and(|u| *u > 0. && off(*u, n.midi).abs() < 1.2);
    let late = (-look..=look).find(|d| on(a as isize + d) && !on(a as isize + d - 1)).map_or(f32::NAN, |d| d as f32 * STEP as f32);
    (hit, sung, tot, late)
}

/// `range`: la parte registrata. Le frasi fuori valgono zero e non contano nel totale.
pub fn score(me: &Curve, guide: &Curve, range: (f64, f64)) -> Score {
    let gn = notes(guide);
    let ph = phrases(guide, 0.35);
    let mut out = Score::default();
    let (mut h, mut s, mut t, mut lates) = (0., 0., 0., vec![]);
    let curve = |x: f32| 100. * x.clamp(0., 1.).powf(0.8);
    let mix = |h: f32, s: f32, t: f32, tm: f32| if t > 0. { (0.62 * curve(h / s.max(1.)) * (s / t).min(1.).sqrt() + 0.2 * tm + 0.18 * curve(s / t)).round().min(100.) as u32 } else { 0 };
    let tm = |l: &[f32]| if l.is_empty() { 0. } else { 100. * l.iter().map(|d| (1. - (d.abs() - 0.06) / 0.3).clamp(0., 1.)).sum::<f32>() / l.len() as f32 };
    for (a, b) in ph {
        if a < range.0 - 0.1 || b > range.1 + 0.3 {
            out.phrases.push(Part { start: a, end: b, score: 0 });
            continue;
        }
        let (mut ph, mut ps, mut pt, mut pl) = (0., 0., 0., vec![]);
        for n in gn.iter().filter(|n| n.start >= a - 0.01 && n.start < b) {
            let (x, y, z, l) = note_score(n, me, guide);
            ph += x;
            ps += y;
            pt += z;
            if l.is_finite() {
                pl.push(l);
            }
        }
        out.phrases.push(Part { start: a, end: b, score: mix(ph, ps, pt, tm(&pl)) });
        h += ph;
        s += ps;
        t += pt;
        lates.extend(pl);
    }
    out.pitch = curve(h / f32::max(s, 1.)).round() as u32;
    out.cover = curve(s / f32::max(t, 1.)).round() as u32;
    out.timing = tm(&lates).round() as u32;
    out.total = mix(h, s, t, tm(&lates));
    out.late = super::dsp::median(&mut lates) * 1000.;
    let mut d: Vec<f32> = me.midi.iter().zip(&guide.midi).filter(|(a, b)| **a > 0. && **b > 0.).map(|(a, b)| off(*a, *b)).filter(|d| d.abs() < 1.2).collect();
    out.cents = super::dsp::median(&mut d) * 100.;
    detail(&mut out, &gn, me, range);
    out
}
/// Quali note riescono e quali no, e fin dove si arriva.
fn detail(out: &mut Score, gn: &[Note], me: &Curve, range: (f64, f64)) {
    let mut by: std::collections::BTreeMap<u8, [f32; 3]> = Default::default();
    for n in gn.iter().filter(|n| n.start >= range.0 - 0.1 && n.end <= range.1 + 0.3) {
        let (a, b) = ((n.start / STEP) as usize, ((n.end / STEP) as usize).min(me.midi.len()));
        // L'attacco e la fine scivolano: si giudica il corpo della nota
        let e = (b.saturating_sub(a) / 6).min(5);
        let mut u: Vec<f32> = me.midi.get(a + e..b.saturating_sub(e)).unwrap_or_default().iter().copied().filter(|m| *m > 0.).collect();
        if u.len() < 5 {
            continue;
        }
        let len = u.len() as f32;
        let near = u.iter().filter(|m| off(**m, n.midi).abs() < 0.5).count() as f32;
        let mid = super::dsp::median(&mut u);
        let d = off(mid, n.midi);
        let k = by.entry((mid - d).round().clamp(0., 127.) as u8).or_default();
        k[0] += len;
        k[1] += near;
        k[2] += d.clamp(-2., 2.) * len;
    }
    out.notes = by.iter().map(|(m, k)| Hit { midi: *m, secs: (k[0] * STEP as f32 * 100.).round() / 100., good: (k[1] / k[0] * 100.).round() / 100., cents: (k[2] / k[0] * 100.).round() }).collect();
    let held: Vec<u8> = out.notes.iter().filter(|h| h.secs > 0.25 && h.good > 0.4).map(|h| h.midi).collect();
    out.range = held.first().zip(held.last()).map(|(a, b)| [*a as f32, *b as f32]);
}

/// Per ogni frase sceglie la ripresa cantata meglio: (inizio, fine, ripresa).
pub fn best(scores: &[Score]) -> Vec<(f64, f64, usize)> {
    let Some(f) = scores.first() else { return vec![] };
    (0..f.phrases.len())
        .map(|i| {
            let k = (0..scores.len()).max_by_key(|k| (scores[*k].phrases.get(i).map_or(0, |p| p.score), usize::MAX - k)).unwrap_or(0);
            (f.phrases[i].start, f.phrases[i].end, k)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn song(shift: f32, late: usize, gap: bool) -> Curve {
        let mut m = vec![0.; 20 + late];
        for (k, n) in [60., 62., 64., 65., 67., 64., 60., 62.].iter().enumerate() {
            m.extend(vec![if gap && k > 3 { 0. } else { n + shift }; 28]);
            m.extend(vec![0.; if k == 3 { 40 } else { 4 }]);
        }
        Curve { midi: m }
    }
    #[test]
    fn premia_chi_canta_bene() {
        let g = song(0., 0, false);
        let p = score(&song(0.1, 0, false), &g, (0., 1e9));
        assert!(p.total >= 97, "{p:?}");
        assert_eq!(p.phrases.len(), 2);
        assert!(score(&song(-12., 0, false), &g, (0., 1e9)).total >= 97, "un'ottava sotto vale uguale");
        assert_eq!((p.range, p.notes.len()), (Some([60., 67.]), 5));
        assert!(p.notes.iter().all(|h| h.good > 0.95 && (h.cents - 10.).abs() < 2.), "{:?}", p.notes);
        let flat = score(&song(-0.7, 0, false), &g, (0., 1e9));
        assert!(flat.total < p.total - 8 && flat.cents < -60., "{flat:?}");
        assert!(score(&song(2., 0, false), &g, (0., 1e9)).total < 45);
        let half = score(&song(0., 0, true), &g, (0., 1e9));
        assert!(half.total < 80 && half.phrases[0].score > 95 && half.phrases[1].score == 0, "{half:?}");
        assert_eq!(best(&[half, p]), vec![(best(&[flat.clone()])[0].0, best(&[flat.clone()])[0].1, 0), (best(&[flat.clone()])[1].0, best(&[flat])[1].1, 1)]);
    }
    #[test]
    fn misura_il_ritardo() {
        let g = song(0., 0, false);
        assert!((delay(&song(0., 5, false), &g) - 0.08).abs() < 0.011);
        assert!(delay(&g, &g).abs() < 0.006);
    }
}
