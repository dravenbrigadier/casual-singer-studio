//! Testo sincronizzato: trascrizione con Whisper, allineamento di un testo incollato, file LRC.
use super::{dsp::resample, melody::phrases, onnx, pitch::Curve, pitch::STEP, Ctx, Prog, Res, SR};
use ort::{
    session::Session,
    value::{DynValue, Tensor},
};
use realfft::RealFftPlanner;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Word {
    pub start: f64,
    pub end: f64,
    pub text: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Line {
    pub start: f64,
    pub end: f64,
    pub words: Vec<Word>,
    /// In un duetto, chi la canta: 0 il primo, 1 il secondo, 2 insieme
    #[serde(default, skip_serializing_if = "none")]
    pub who: u8,
    /// Se fa parte del ritornello, quando l'ha deciso chi usa il programma
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refrain: Option<bool>,
}
fn none(v: &u8) -> bool {
    *v == 0
}
/// Quali righe sono del ritornello: quelle segnate a mano, e per le altre quelle che tornano uguali.
pub fn refrains(l: &[Line]) -> Vec<bool> {
    let t: Vec<String> = l.iter().map(|l| l.words.iter().map(|w| norm(&w.text)).collect::<Vec<_>>().join(" ")).collect();
    let same = |i: usize, j: usize| t[i].len() > 3 && like(&t[i], &t[j]) > 0.78;
    let n = l.len();
    let mut on = vec![false; n];
    for i in 0..n {
        // Un ritornello torna a distanza: due righe uguali di fila sono solo una ripetizione
        for j in i + 3..n {
            if !same(i, j) {
                continue;
            }
            let run = (0..n - j).take_while(|k| i + k < j && same(i + k, j + k)).count();
            let words = |k: usize| l[i + k].words.len();
            if run >= 2 && (0..run).map(words).sum::<usize>() >= 6 {
                (0..run).for_each(|k| (on[i + k], on[j + k]) = (true, true));
            }
        }
    }
    // Una riga sola che cambia in mezzo al ritornello ne fa parte
    for i in 1..n.saturating_sub(1) {
        if on[i - 1] && on[i + 1] && l[i].start - l[i - 1].end < 3. && l[i + 1].start - l[i].end < 3. {
            on[i] = true;
        }
    }
    // Se si ripete quasi tutto non c'è niente da distinguere
    if on.iter().filter(|x| **x).count() * 10 > n * 8 {
        on.fill(false);
    }
    l.iter().zip(on).map(|(l, on)| l.refrain.unwrap_or(on)).collect()
}
/// I tratti di brano coperti dalle righe scelte da `on`, allargati fino a metà delle pause vicine.
pub fn spans(l: &[Line], on: &[bool]) -> Vec<(f64, f64)> {
    let mut v: Vec<(f64, f64)> = vec![];
    for i in (0..l.len()).filter(|i| on.get(*i).copied().unwrap_or(false)) {
        let a = if i == 0 { l[i].start - 0.5 } else { (l[i].start - 0.5).max(0.5 * (l[i - 1].end + l[i].start)).min(l[i].start) };
        let b = l.get(i + 1).map_or(l[i].end + 0.8, |n| (l[i].end + 0.8).min(0.5 * (l[i].end + n.start)).max(l[i].end));
        match v.last_mut() {
            Some(p) if on[i - 1] && a - p.1 < 2.5 => p.1 = b,
            _ => v.push((a.max(0.), b)),
        }
    }
    v
}
impl Line {
    pub fn text(&self) -> String {
        self.words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")
    }
}

const FRAMES: usize = 3000;

/// Spettrogramma mel logaritmico di 30 secondi, come vuole Whisper.
fn mel(x: &[f32], bands: usize) -> Vec<f32> {
    let n = 400;
    let win = super::dsp::hann(n);
    let f = RealFftPlanner::<f32>::new().plan_fft_forward(n);
    // Scala mel di Slaney, filtri normalizzati per area
    let to_mel = |h: f64| if h < 1000. { h * 3. / 200. } else { 15. + (h / 1000.).ln() * 27. / 6.4f64.ln() };
    let to_hz = |m: f64| if m < 15. { m * 200. / 3. } else { 1000. * ((m - 15.) * 6.4f64.ln() / 27.).exp() };
    let top = to_mel(8000.);
    let pt: Vec<f64> = (0..bands + 2).map(|i| to_hz(top * i as f64 / (bands + 1) as f64)).collect();
    let fb: Vec<Vec<(usize, f32)>> = (0..bands)
        .map(|b| {
            let (l, c, r) = (pt[b], pt[b + 1], pt[b + 2]);
            (0..201)
                .filter_map(|k| {
                    let h = k as f64 * 40.;
                    let w = ((h - l) / (c - l)).min((r - h) / (r - c));
                    (w > 0.).then_some((k, (w * 2. / (r - l)) as f32))
                })
                .collect()
        })
        .collect();
    let mut out = vec![0f32; bands * FRAMES];
    let mut sp = f.make_output_vec();
    let mut buf = vec![0f32; n];
    for t in 0..FRAMES {
        let s = t as isize * 160 - 200;
        for (i, b) in buf.iter_mut().enumerate() {
            let k = (s + i as isize).unsigned_abs();
            *b = x.get(k).copied().unwrap_or(0.) * win[i];
        }
        let _ = f.process(&mut buf, &mut sp);
        for (b, v) in fb.iter().enumerate() {
            out[b * FRAMES + t] = v.iter().map(|(k, w)| sp[*k].norm_sqr() * w).sum::<f32>().max(1e-10).log10();
        }
    }
    let m = out.iter().fold(f32::MIN, |a, b| a.max(*b));
    out.iter_mut().for_each(|v| *v = (v.max(m - 8.) + 4.) / 4.);
    out
}

pub struct Whisper {
    enc: Session,
    dec: Session,
    tok: Vec<Vec<u8>>,
    meta: HashMap<String, String>,
}
fn b64(s: &str) -> Vec<u8> {
    let (mut o, mut a, mut n) = (vec![], 0u32, 0);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        a = a << 6 | v as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            o.push((a >> n) as u8);
        }
    }
    o
}

impl Whisper {
    /// `dir` contiene *-encoder.int8.onnx, *-decoder.int8.onnx e *-tokens.txt.
    pub fn load(dir: &Path) -> Res<Whisper> {
        let find = |end: &str| std::fs::read_dir(dir).ctx("Manca il modello del testo")?.flatten().map(|e| e.path()).find(|p| p.to_string_lossy().ends_with(end)).ok_or_else(|| format!("Manca {end} nel modello del testo."));
        let enc = onnx::cpu(onnx::Src::File(&find("-encoder.int8.onnx")?))?;
        let dec = onnx::cpu(onnx::Src::File(&find("-decoder.int8.onnx")?))?;
        let mut tok = vec![];
        for l in std::fs::read_to_string(find("-tokens.txt")?).ctx("Modello del testo")?.lines() {
            if let Some((t, i)) = l.rsplit_once(' ') {
                let i: usize = i.trim().parse().ctx("Modello del testo")?;
                tok.resize(tok.len().max(i + 1), vec![]);
                tok[i] = b64(t);
            }
        }
        let mut meta = HashMap::new();
        {
            let m = enc.metadata().map_err(|e| e.to_string())?;
            for k in ["n_mels", "n_text_layer", "n_text_ctx", "n_text_state", "sot", "eot", "transcribe", "no_timestamps", "no_speech", "blank_id", "all_language_tokens", "all_language_codes", "n_vocab", "non_speech_tokens"] {
                if let Some(v) = m.custom(k) {
                    meta.insert(k.to_string(), v);
                }
            }
        }
        Ok(Whisper { enc, dec, tok, meta })
    }
    fn num(&self, k: &str) -> Res<usize> {
        self.meta.get(k).and_then(|v| v.parse().ok()).ok_or_else(|| format!("Modello del testo non valido ({k})."))
    }
    fn list(&self, k: &str) -> Vec<String> {
        self.meta.get(k).map(|v| v.split(',').map(|s| s.to_string()).collect()).unwrap_or_default()
    }

    /// Trascrive al massimo 30 secondi (mono a 16 kHz). Restituisce la lingua e i segmenti.
    fn window(&mut self, x: &[f32], lang: Option<&str>) -> Res<(String, Vec<(f64, f64, String)>)> {
        let e = "Trascrizione non riuscita";
        let (layers, ctx, dim, bands) = (self.num("n_text_layer")?, self.num("n_text_ctx")?, self.num("n_text_state")?, self.num("n_mels")?);
        let (sot, eot, tr, nots) = (self.num("sot")?, self.num("eot")?, self.num("transcribe")?, self.num("no_timestamps")?);
        let nospeech = self.num("no_speech").unwrap_or(nots - 1);
        let quiet: Vec<usize> = self.list("non_speech_tokens").iter().filter_map(|t| t.parse().ok()).collect();
        let ts0 = nots + 1;
        let m = Tensor::from_array(([1, bands, FRAMES], mel(x, bands))).ctx(e)?;
        let mut o = self.enc.run(ort::inputs!["mel" => m]).ctx(e)?;
        let ck = o.remove("n_layer_cross_k").ok_or(e)?;
        let cv = o.remove("n_layer_cross_v").ok_or(e)?;
        drop(o);
        let empty = || -> Res<DynValue> { Ok(Tensor::from_array(([layers, 1, ctx, dim], vec![0f32; layers * ctx * dim])).ctx(e)?.into_dyn()) };
        let dec = &mut self.dec;
        let mut step = |t: &[usize], at: usize, k: DynValue, v: DynValue| -> Res<(Vec<f32>, DynValue, DynValue)> {
            let ids = Tensor::from_array(([1, t.len()], t.iter().map(|x| *x as i64).collect::<Vec<_>>())).ctx(e)?;
            let of = Tensor::from_array(([1], vec![at as i64])).ctx(e)?;
            let mut o = dec.run(ort::inputs!["tokens" => ids, "in_n_layer_self_k_cache" => k, "in_n_layer_self_v_cache" => v, "n_layer_cross_k" => &ck, "n_layer_cross_v" => &cv, "offset" => of]).ctx(e)?;
            let l = {
                let (s, d) = o["logits"].try_extract_tensor::<f32>().ctx(e)?;
                d[d.len() - s[2] as usize..].to_vec()
            };
            Ok((l, o.remove("out_n_layer_self_k_cache").ok_or(e)?, o.remove("out_n_layer_self_v_cache").ok_or(e)?))
        };
        let arg = |l: &[f32]| (0..l.len()).max_by(|a, b| l[*a].total_cmp(&l[*b])).unwrap_or(eot);
        let toks: Vec<usize> = self.meta.get("all_language_tokens").map(|v| v.split(',').filter_map(|s| s.parse().ok()).collect()).unwrap_or_default();
        let codes: Vec<&str> = self.meta.get("all_language_codes").map(|v| v.split(',').collect()).unwrap_or_default();
        let li = match lang.and_then(|c| codes.iter().position(|x| *x == c)) {
            Some(i) => i,
            None => {
                let (l, _, _) = step(&[sot], 0, empty()?, empty()?)?;
                (0..toks.len()).max_by(|a, b| l[toks[*a]].total_cmp(&l[toks[*b]])).ok_or(e)?
            }
        };
        let mut hist: Vec<usize> = vec![];
        let (mut l, mut k, mut v) = step(&[sot, toks[li], tr], 0, empty()?, empty()?)?;
        let mut at = 3;
        let end = ts0 + (x.len() / 320).min(1500);
        let mut lp = 0f32;
        let p0 = softmax(&l)[nospeech];
        while at < ctx - 1 && hist.len() < 220 {
            for q in &quiet {
                l[*q] = f32::MIN;
            }
            l[nots] = f32::MIN;
            for t in l.iter_mut().take(nots).skip(eot + 1) {
                *t = f32::MIN;
            }
            for t in l.iter_mut().skip(end + 1) {
                *t = f32::MIN;
            }
            // I tempi vanno a coppie e non tornano indietro
            let last = hist.last().is_some_and(|t| *t >= ts0);
            let prev = hist.len() < 2 || hist[hist.len() - 2] >= ts0;
            if last {
                if prev {
                    l[ts0..].fill(f32::MIN);
                } else {
                    l[..eot].fill(f32::MIN);
                }
            }
            if let Some(t) = hist.iter().rev().find(|t| **t >= ts0) {
                let lim = if last && !prev { *t } else { *t + 1 };
                l[ts0..lim.min(end + 1)].fill(f32::MIN);
            }
            if hist.is_empty() {
                l[..ts0].fill(f32::MIN);
                l[(ts0 + 100).min(end + 1)..].fill(f32::MIN);
            }
            let p = softmax(&l);
            let sum: f32 = p[ts0..].iter().sum();
            let top = p[..ts0].iter().fold(0f32, |a, b| a.max(*b));
            if sum > top {
                l[..ts0].fill(f32::MIN);
            }
            let t = arg(&l);
            lp += p[t].max(1e-9).ln();
            if t == eot {
                break;
            }
            hist.push(t);
            if looping(&hist, ts0) {
                break;
            }
            let r = step(&[t], at, k, v)?;
            (l, k, v) = r;
            at += 1;
        }
        let avg = lp / (hist.len() + 1) as f32;
        let mut out = vec![];
        if !(p0 > 0.6 && avg < -1.) {
            let (mut st, mut by): (Option<f64>, Vec<u8>) = (None, vec![]);
            let dur = x.len() as f64 / 16_000.;
            for t in &hist {
                if *t < ts0 {
                    by.extend(&self.tok[*t]);
                    continue;
                }
                let s = (*t - ts0) as f64 * 0.02;
                if let Some(a) = st.filter(|_| !by.is_empty()) {
                    out.push((a, s.max(a + 0.2), String::from_utf8_lossy(&by).trim().to_string()));
                    by.clear();
                    st = None;
                } else {
                    st = Some(s);
                }
            }
            if !by.is_empty() {
                out.push((st.unwrap_or(0.), dur, String::from_utf8_lossy(&by).trim().to_string()));
            }
        }
        out.retain(|s| s.2.chars().any(|c| c.is_alphanumeric()));
        Ok((codes.get(li).unwrap_or(&"").to_string(), out))
    }

    /// Trascrive la voce isolata di tutto il brano.
    pub fn song(&mut self, voice: &[f32], c: &Curve, lang: Option<&str>, p: Prog) -> Res<(String, Vec<Line>)> {
        let x = resample(voice, SR, 16_000);
        let mut found: HashMap<String, f64> = HashMap::new();
        let mut segs: Vec<(f64, f64, String)> = vec![];
        let win = windows(c, x.len() as f64 / 16_000.);
        let mut lang = lang.filter(|l| !l.is_empty()).map(|s| s.to_string());
        for (i, (a, b)) in win.iter().enumerate() {
            p(i as f32 / win.len() as f32, "Ascolto le parole")?;
            let cut = &x[(a * 16_000.) as usize..((b * 16_000.) as usize).min(x.len())];
            let (l, s) = self.window(cut, lang.as_deref())?;
            *found.entry(l.clone()).or_default() += b - a;
            if lang.is_none() && i == 0 && b - a > 8. {
                lang = Some(l);
            }
            segs.extend(s.into_iter().map(|(s, e, t)| (a + s, (a + e).min(*b), t)));
        }
        let l = found.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0).unwrap_or_default();
        p(1., "Ascolto le parole")?;
        Ok((l, segs.iter().flat_map(|s| split(s.0, s.1, &s.2, c)).collect()))
    }
}
fn softmax(l: &[f32]) -> Vec<f32> {
    let m = l.iter().fold(f32::MIN, |a, b| a.max(*b));
    let mut o: Vec<f32> = l.iter().map(|v| (v - m).exp()).collect();
    let s: f32 = o.iter().sum();
    o.iter_mut().for_each(|v| *v /= s);
    o
}
/// La stessa sequenza di parole per più di quattro volte: il modello si è incantato.
fn looping(h: &[usize], ts0: usize) -> bool {
    let w: Vec<usize> = h.iter().copied().filter(|t| *t < ts0).collect();
    (1..=12).any(|n| w.len() >= n * 6 && (1..6).all(|k| w[w.len() - n..] == w[w.len() - n * (k + 1)..w.len() - n * k]))
}

/// Finestre di al massimo 28 secondi, tagliate nelle pause del canto.
fn windows(c: &Curve, dur: f64) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = vec![];
    for (a, b) in phrases(c, 0.45) {
        let (a, b) = ((a - 0.35).max(0.), (b + 0.35).min(dur));
        match out.last_mut() {
            Some(l) if b - l.0 <= 28. && a - l.1 < 4. => l.1 = b,
            _ => {
                let (mut s, a0) = (a, a);
                while b - s > 28. {
                    out.push((s, s + 27.));
                    s += 27.;
                }
                out.push((s.max(a0), b));
            }
        }
    }
    out
}

/// Peso di una parola: circa il numero di sillabe.
fn weight(w: &str) -> f64 {
    let (mut n, mut v) = (0, false);
    for c in w.to_lowercase().chars() {
        let k = "aeiouyàèéìíòóùúäöüâêîôûœæ".contains(c);
        if k && !v {
            n += 1;
        }
        v = k;
        if c as u32 > 0x3000 {
            n += 1; // ideogrammi: una sillaba ciascuno
        }
    }
    n.max(1) as f64 + 0.3
}

/// Distribuisce le parole sul tempo realmente cantato tra `a` e `b`.
pub fn spread(a: f64, b: f64, text: &[&str], c: &Curve) -> Vec<Word> {
    let (i0, i1) = ((a / STEP) as usize, ((b / STEP) as usize).max((a / STEP) as usize + 1));
    // Le consonanti non hanno nota: contano meno, ma contano
    let w: Vec<f64> = (i0..i1).map(|i| if c.midi.get(i).is_some_and(|m| *m > 0.) { 1. } else { 0.08 }).collect();
    let tot: f64 = w.iter().sum();
    let sum: f64 = text.iter().map(|t| weight(t)).sum();
    let at = |f: f64| {
        let mut s = 0.;
        for (i, v) in w.iter().enumerate() {
            if s + v >= f * tot {
                return a + (i as f64 + (f * tot - s) / v) * STEP;
            }
            s += v;
        }
        b
    };
    let mut acc = 0.;
    text.iter()
        .map(|t| {
            let s = at(acc / sum);
            acc += weight(t);
            Word { start: s.min(b), end: at(acc / sum).min(b), text: t.to_string() }
        })
        .collect()
}

/// Da un segmento a righe comode da leggere mentre si canta.
fn split(a: f64, b: f64, text: &str, c: &Curve) -> Vec<Line> {
    let mut t: Vec<&str> = text.split_whitespace().collect();
    let long: Vec<String>;
    if t.len() == 1 && t[0].chars().count() > 14 && t[0].chars().any(|c| c as u32 > 0x3000) {
        long = t[0].chars().collect::<Vec<_>>().chunks(2).map(|c| c.iter().collect()).collect();
        t = long.iter().map(|s| s.as_str()).collect();
    }
    let w = spread(a, b, &t, c);
    let mut out: Vec<Vec<Word>> = vec![vec![]];
    let mut len = 0;
    let total = text.chars().count();
    for x in w {
        let n = x.text.chars().count() + 1;
        let cur = out.last().map_or(0, |l| l.len());
        let stop = out.last().and_then(|l| l.last()).is_some_and(|p| p.text.ends_with([',', ';', '.', '!', '?', ':', '…']));
        if cur > 0 && (len + n > 44 || (stop && len > 16 && total > 36)) {
            out.push(vec![]);
            len = 0;
        }
        len += n;
        if let Some(l) = out.last_mut() {
            l.push(x);
        }
    }
    out.into_iter().filter_map(line).collect()
}
fn line(w: Vec<Word>) -> Option<Line> {
    Some(Line { start: w.first()?.start, end: w.last()?.end, words: w, ..Default::default() })
}

fn norm(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).map(|c| match c { 'à' | 'á' => 'a', 'è' | 'é' => 'e', 'ì' | 'í' => 'i', 'ò' | 'ó' => 'o', 'ù' | 'ú' => 'u', c => c }).collect()
}
fn like(a: &str, b: &str) -> f32 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.is_empty() || b.is_empty() {
        return 0.;
    }
    let mut d: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut p = d[0];
        d[0] = i;
        for j in 1..=b.len() {
            let t = d[j];
            d[j] = (p + (a[i - 1] != b[j - 1]) as usize).min(t + 1).min(d[j - 1] + 1);
            p = t;
        }
    }
    1. - d[b.len()] as f32 / a.len().max(b.len()) as f32
}

/// Mette in sincrono un testo incollato, usando le parole riconosciute come riferimento.
/// Senza riferimenti le righe si dividono tra le frasi cantate.
pub fn align(text: &str, heard: &[Line], c: &Curve) -> Vec<Line> {
    let rows: Vec<Vec<&str>> = text.lines().map(|l| l.split_whitespace().collect::<Vec<_>>()).filter(|l| !l.is_empty() && !(l[0].starts_with('[') && l[l.len() - 1].ends_with(']'))).collect();
    if rows.is_empty() {
        return vec![];
    }
    let hw: Vec<&Word> = heard.iter().flat_map(|l| &l.words).collect();
    let mine: Vec<(usize, &str)> = rows.iter().enumerate().flat_map(|(i, r)| r.iter().map(move |w| (i, *w))).collect();
    let (n, m) = (mine.len(), hw.len());
    let mut at: Vec<Option<(f64, f64)>> = vec![None; n];
    if m > 0 {
        let (a, b): (Vec<String>, Vec<String>) = (mine.iter().map(|w| norm(w.1)).collect(), hw.iter().map(|w| norm(&w.text)).collect());
        let mut s = vec![0f32; (n + 1) * (m + 1)];
        let ix = |i: usize, j: usize| i * (m + 1) + j;
        let sc = |i: usize, j: usize| { let l = like(&a[i], &b[j]); if l > 0.55 { l * 2. } else { -0.6 } };
        for i in 1..=n {
            for j in 1..=m {
                s[ix(i, j)] = (s[ix(i - 1, j - 1)] + sc(i - 1, j - 1)).max(s[ix(i - 1, j)]).max(s[ix(i, j - 1)]);
            }
        }
        let (mut i, mut j) = (n, m);
        while i > 0 && j > 0 {
            if s[ix(i, j)] == s[ix(i - 1, j)] {
                i -= 1;
            } else if s[ix(i, j)] == s[ix(i, j - 1)] {
                j -= 1;
            } else {
                (i, j) = (i - 1, j - 1);
                if like(&a[i], &b[j]) > 0.55 {
                    at[i] = Some((hw[j].start, hw[j].end));
                }
            }
        }
    }
    let ph = phrases(c, 0.35);
    let (first, last) = (ph.first().map_or(0., |p| p.0), ph.last().map_or(n as f64 * 0.4, |p| p.1));
    // Le parole senza riferimento si distribuiscono tra quelle vicine che lo hanno
    let mut i = 0;
    while i < n {
        if at[i].is_some() {
            i += 1;
            continue;
        }
        let a = i;
        while i < n && at[i].is_none() {
            i += 1;
        }
        let s = if a == 0 { first } else { at[a - 1].map_or(first, |x| x.1) };
        let e = if i == n { last.max(s + 0.2 * (n - a) as f64) } else { at[i].map_or(last, |x| x.0) }.max(s + 0.02);
        let w: Vec<&str> = mine[a..i].iter().map(|w| w.1).collect();
        for (k, x) in spread(s, e, &w, c).into_iter().enumerate() {
            at[a + k] = Some((x.start, x.end));
        }
    }
    let mut out: Vec<Vec<Word>> = vec![vec![]; rows.len()];
    for (w, t) in mine.iter().zip(at) {
        let (s, e) = t.unwrap_or_default();
        out[w.0].push(Word { start: s, end: e.max(s + 0.02), text: w.1.into() });
    }
    out.into_iter().filter_map(line).collect()
}

/// Cambia il testo di una riga e ne ridistribuisce le parole.
pub fn retime(l: &mut Line, text: &str, c: &Curve) {
    let t: Vec<&str> = text.split_whitespace().collect();
    if !t.is_empty() {
        l.words = spread(l.start, l.end, &t, c);
    }
}

pub fn from_lrc(s: &str, c: &Curve) -> Vec<Line> {
    let time = |t: &str| -> Option<f64> {
        let (m, s) = t.split_once(':')?;
        Some(m.trim().parse::<f64>().ok()? * 60. + s.trim().replace(',', ".").parse::<f64>().ok()?)
    };
    let mut v: Vec<(f64, String)> = vec![];
    for l in s.lines() {
        let mut r = l.trim_start_matches('\u{feff}').trim();
        let mut ts = vec![];
        while let Some((t, k)) = r.strip_prefix('[').and_then(|x| x.split_once(']')) {
            ts.extend(time(t));
            r = k.trim_start();
        }
        // Anche i tempi per parola <mm:ss.cc> si tolgono
        let mut txt = String::new();
        let mut skip = false;
        for ch in r.chars() {
            match ch {
                '<' => skip = true,
                '>' => skip = false,
                c if !skip => txt.push(c),
                _ => {}
            }
        }
        v.extend(ts.into_iter().map(|t| (t, txt.trim().to_string())));
    }
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    (0..v.len())
        .filter(|i| !v[*i].1.is_empty())
        .filter_map(|i| {
            let a = v[i].0;
            let next = v.get(i + 1).map_or(a + 5., |x| x.0);
            // La riga finisce con l'ultima nota cantata prima della successiva
            let end = (((a / STEP) as usize)..((next / STEP) as usize)).rev().find(|k| c.midi.get(*k).is_some_and(|m| *m > 0.)).map_or(next.min(a + 6.), |k| (k + 1) as f64 * STEP);
            line(spread(a, end.max(a + 0.3), &v[i].1.split_whitespace().collect::<Vec<_>>(), c))
        })
        .collect()
}
pub fn to_lrc(l: &[Line], title: &str, artist: &str) -> String {
    let t = |s: f64| format!("{:02}:{:05.2}", (s / 60.) as u32, s % 60.);
    let mut o = format!("[ti:{title}]\n[ar:{artist}]\n");
    for x in l {
        o += &format!("[{}]{}\n", t(x.start), x.text());
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    fn curve() -> Curve {
        Curve { midi: (0..2000).map(|i| if i % 250 < 200 { 60. } else { 0. }).collect() }
    }
    #[test]
    fn allinea_un_testo_incollato() {
        let c = curve();
        let heard = [split(0.5, 3., "la luna sale piano", &c), split(4.2, 7., "sopra il mare scuro", &c)].concat();
        let l = align("[Strofa]\nLa luna sale piano\n\nsopra un mare scuro e poi\n", &heard, &c);
        assert_eq!(l.len(), 2);
        assert!((l[0].start - 0.5).abs() < 0.05 && (l[1].start - 4.2).abs() < 0.1, "{l:?}");
        assert_eq!(l[1].words.len(), 6);
        assert!(l.iter().flat_map(|l| &l.words).zip(l.iter().flat_map(|l| &l.words).skip(1)).all(|(a, b)| a.start <= b.start), "{l:?}");
        assert_eq!(align("uno due\ntre", &[], &c).len(), 2);
    }
    #[test]
    fn lrc() {
        let c = curve();
        let l = from_lrc("[ti:Prova]\n[00:01.50]Prima riga\n[00:05.00]<00:05.0>Seconda <00:06.0>riga\n[00:09.00]\n", &c);
        assert_eq!(l.len(), 2);
        assert_eq!((l[0].start, l[1].text().as_str()), (1.5, "Seconda riga"));
        assert!(to_lrc(&l, "a", "b").contains("[00:05.00]Seconda riga"));
    }
    #[test]
    fn si_accorge_se_si_incanta() {
        assert!(looping(&[1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2], 100));
        assert!(!looping(&[1, 2, 1, 2, 1, 2, 3, 2], 100));
    }
}
