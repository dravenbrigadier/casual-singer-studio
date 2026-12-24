//! Karaoke MIDI (.mid, .kar): base suonata con un banco di strumenti, melodia e testo presi dal file.
use super::{
    dsp::Stereo,
    lyrics::{Line, Word},
    pitch::{Curve, STEP},
    Ctx, Prog, Res, SR,
};
use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};
use rustysynth::{SoundFont, Synthesizer, SynthesizerSettings};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, OnceLock};

/// Una parte: gli eventi di un canale dentro una traccia.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Part {
    pub track: usize,
    pub ch: u8,
}
/// Scelte dell'utente, conservate con la canzone.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Opts {
    /// La parte che contiene la melodia cantata
    pub melody: Option<Part>,
    /// Lascia la melodia anche nella base
    pub keep: bool,
    /// La parte scritta per l'armonizzatore: diventa il controcanto
    pub harmony: Option<Part>,
    /// Lascia anche quella nella base
    pub keep_harmony: bool,
    /// 1 = velocità originale
    pub speed: f32,
}
impl Default for Opts {
    fn default() -> Self {
        Opts { melody: None, keep: false, harmony: None, keep_harmony: false, speed: 1. }
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct Voice {
    #[serde(flatten)]
    pub part: Part,
    pub name: String,
    pub notes: usize,
}
#[derive(Clone, Copy, Debug)]
struct Note {
    a: f64,
    b: f64,
    key: u8,
}
struct Ev {
    t: f64,
    part: Part,
    cmd: u8,
    d1: u8,
    d2: u8,
}
pub struct Song {
    pub title: String,
    pub artist: String,
    pub voices: Vec<Voice>,
    pub guess: Option<Part>,
    pub harmony: Option<Part>,
    pub lyrics: Vec<Line>,
    pub bpm: f32,
    pub dur: f64,
    notes: Vec<(Part, Vec<Note>)>,
    ev: Vec<Ev>,
}

pub fn is_midi(p: &std::path::Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| ["mid", "midi", "kar", "rmi"].contains(&e.to_lowercase().as_str()))
}

/// Le lettere accentate italiane nei tre alfabeti che si trovano nei vecchi file: Windows, DOS e Mac.
const ACCENTS: [(char, u8, u8, u8); 13] = [
    ('à', 0xe0, 0x85, 0x88), ('è', 0xe8, 0x8a, 0x8f), ('é', 0xe9, 0x82, 0x8e), ('ì', 0xec, 0x8d, 0x93), ('ò', 0xf2, 0x95, 0x98), ('ù', 0xf9, 0x97, 0x9d),
    ('À', 0xc0, 0xb7, 0xcb), ('È', 0xc8, 0xd4, 0xe9), ('É', 0xc9, 0x90, 0x83), ('Ì', 0xcc, 0xde, 0xed), ('Ò', 0xd2, 0xe3, 0xf1), ('Ù', 0xd9, 0xeb, 0xf4), ('\'', 0x92, 0xef, 0xd5),
];
#[derive(Clone, Copy, PartialEq, Debug)]
enum Page {
    Windows,
    Dos,
    Mac,
}
/// Quale alfabeto usa il file: quello in cui i caratteri speciali diventano lettere italiane attaccate a una parola.
fn page<'a>(all: impl Iterator<Item = &'a [u8]>) -> Page {
    let mut n = [0; 3];
    for b in all.filter(|b| std::str::from_utf8(b).is_err()) {
        for (i, c) in b.iter().enumerate().filter(|c| *c.1 > 127) {
            // Nei karaoke una sillaba può essere il solo accento
            let near = b.len() == 1 || i > 0 && b[i - 1].is_ascii_alphabetic() || b.get(i + 1).is_none_or(|x| !x.is_ascii_digit());
            for a in ACCENTS.iter().filter(|_| near) {
                n[0] += (a.1 == *c) as i32;
                n[1] += (a.2 == *c) as i32;
                n[2] += (a.3 == *c) as i32;
            }
        }
    }
    if n[1] > n[0] && n[1] >= n[2] { Page::Dos } else if n[2] > n[0] { Page::Mac } else { Page::Windows }
}
fn text(b: &[u8], p: Page) -> String {
    const HI: [char; 32] = ['€', ' ', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', ' ', 'Ž', ' ', ' ', '\'', '\'', '"', '"', '•', '–', '—', '˜', '™', 'š', '›', 'œ', ' ', 'ž', 'Ÿ'];
    if let Ok(s) = std::str::from_utf8(b) {
        return s.replace('\0', "");
    }
    b.iter().filter(|c| **c != 0).map(|c| {
        let k = ACCENTS.iter().find(|a| *c > 127 && match p { Page::Windows => a.1, Page::Dos => a.2, Page::Mac => a.3 } == *c);
        match k {
            Some(a) => a.0,
            None if (0x80..0xa0).contains(c) => HI[*c as usize - 0x80],
            None => *c as char,
        }
    }).collect()
}
/// Rimette gli accenti nei nomi di file rovinati passando da un computer all'altro («CentocittÖ» → «Centocittà»).
/// Agisce solo davanti a un indizio sicuro, per non toccare i nomi stranieri.
pub fn mend(s: &str) -> String {
    const BAD: [(char, char); 12] = [('Ö', 'à'), ('ä', 'è'), ('Ç', 'é'), ('ç', 'ì'), ('ï', 'ò'), ('ó', 'ù'), ('∑', 'À'), ('‘', 'È'), ('ê', 'É'), ('ﬁ', 'Ì'), ('„', 'Ò'), ('Î', 'Ù')];
    let c: Vec<char> = s.chars().collect();
    let letter = |i: Option<usize>| i.and_then(|i| c.get(i)).is_some_and(|c| c.is_alphabetic());
    let sure = (0..c.len()).any(|i| {
        let (a, b) = (letter(i.checked_sub(1)), letter(Some(i + 1)));
        let low = i > 0 && c[i - 1].is_lowercase();
        match c[i] {
            // Una maiuscola accentata in fondo a una parola minuscola non esiste
            'Ö' | 'Ç' => low && !b,
            'ä' | 'ç' | 'ï' => low && !b,
            // Una virgoletta aperta da sola, tra due spazi
            '‘' => !a && c.get(i + 1).is_none_or(|x| *x == ' ' || *x == '\''),
            '∑' => true,
            _ => false,
        }
    });
    if !sure {
        return s.into();
    }
    c.iter().map(|c| BAD.iter().find(|b| b.0 == *c).map_or(*c, |b| b.1)).collect()
}

const GM: [&str; 16] = ["Pianoforte", "Percussione intonata", "Organo", "Chitarra", "Basso", "Archi", "Coro e insieme", "Ottoni", "Ance", "Flauti", "Sintetizzatore solista", "Tappeto", "Effetti sintetici", "Strumento etnico", "Percussioni", "Effetti sonori"];

/// Legge il file. I tempi sono già in secondi, alla velocità originale.
pub fn parse(data: &[u8]) -> Res<Song> {
    let bad = "Il file MIDI non è leggibile";
    // I file .rmi sono un MIDI dentro un contenitore
    let from = data.windows(4).take(4096).position(|w| w == b"MThd").ok_or_else(|| format!("{bad}."))?;
    let smf = Smf::parse(&data[from..]).ctx(bad)?;
    let mut tempo: Vec<(u64, f64)> = vec![];
    for t in &smf.tracks {
        let mut k = 0u64;
        for e in t {
            k += e.delta.as_int() as u64;
            if let TrackEventKind::Meta(MetaMessage::Tempo(u)) = e.kind {
                tempo.push((k, u.as_int().max(1) as f64 / 1e6));
            }
        }
    }
    tempo.sort_by_key(|t| t.0);
    let (tpq, fixed) = match smf.header.timing {
        Timing::Metrical(t) => (t.as_int().max(1) as f64, None),
        Timing::Timecode(f, s) => (1., Some(1. / (f.as_f32() as f64 * s.max(1) as f64))),
    };
    // Punti di cambio: (tick, secondi, secondi per tick)
    let mut map = vec![(0u64, 0f64, fixed.unwrap_or(0.5 / tpq))];
    if fixed.is_none() {
        for (k, q) in tempo {
            let l = map[map.len() - 1];
            let s = l.1 + (k - l.0) as f64 * l.2;
            if k == l.0 {
                map.pop();
            }
            map.push((k, s, q / tpq));
        }
    }
    let sec = |k: u64| {
        let m = map[map.partition_point(|m| m.0 <= k) - 1];
        m.1 + (k - m.0) as f64 * m.2
    };

    let pg = page(smf.tracks.iter().flatten().filter_map(|e| match e.kind {
        TrackEventKind::Meta(MetaMessage::TrackName(b) | MetaMessage::Lyric(b) | MetaMessage::Text(b)) => Some(b),
        _ => None,
    }));
    let mut ev: Vec<Ev> = vec![];
    let mut notes: Vec<(Part, Vec<Note>)> = vec![];
    let mut names: Vec<String> = vec![];
    let mut prog = [None::<u8>; 16];
    let (mut words, mut lyr): (Vec<Vec<(f64, String)>>, Vec<(f64, String)>) = (vec![], vec![]);
    let (mut title, mut artist) = (String::new(), String::new());
    let mut end = 0f64;
    for (ti, t) in smf.tracks.iter().enumerate() {
        let mut k = 0u64;
        let mut open: Vec<(Part, u8, f64)> = vec![];
        let (mut name, mut txt) = (String::new(), vec![]);
        for e in t {
            k += e.delta.as_int() as u64;
            let s = sec(k);
            match e.kind {
                TrackEventKind::Midi { channel, message } => {
                    let part = Part { track: ti, ch: channel.as_int() };
                    let mut put = |cmd: u8, d1: u8, d2: u8| ev.push(Ev { t: s, part, cmd, d1, d2 });
                    match message {
                        MidiMessage::NoteOn { key, vel } if vel.as_int() > 0 => {
                            put(0x90, key.as_int(), vel.as_int());
                            open.push((part, key.as_int(), s));
                        }
                        MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
                            put(0x80, key.as_int(), 0);
                            end = end.max(s);
                            if let Some(i) = open.iter().position(|o| o.0 == part && o.1 == key.as_int()) {
                                let o = open.remove(i);
                                let n = Note { a: o.2, b: s, key: o.1 };
                                match notes.iter_mut().find(|x| x.0 == part) {
                                    Some(x) => x.1.push(n),
                                    None => notes.push((part, vec![n])),
                                }
                            }
                        }
                        MidiMessage::Controller { controller, value } => put(0xb0, controller.as_int(), value.as_int()),
                        MidiMessage::ProgramChange { program } => {
                            prog[part.ch as usize].get_or_insert(program.as_int());
                            put(0xc0, program.as_int(), 0);
                        }
                        MidiMessage::PitchBend { bend } => {
                            let v = bend.0.as_int();
                            put(0xe0, (v & 127) as u8, (v >> 7) as u8);
                        }
                        _ => {}
                    }
                }
                TrackEventKind::Meta(MetaMessage::TrackName(b)) if name.is_empty() => name = text(b, pg).trim().into(),
                TrackEventKind::Meta(MetaMessage::Lyric(b)) => lyr.push((s, text(b, pg))),
                TrackEventKind::Meta(MetaMessage::Text(b)) => {
                    let x = text(b, pg);
                    match x.strip_prefix("@T") {
                        Some(r) if title.is_empty() => title = r.trim().into(),
                        Some(r) if artist.is_empty() => artist = r.trim().into(),
                        Some(_) => {}
                        None if x.starts_with('@') => {}
                        None => txt.push((s, x)),
                    }
                }
                _ => {}
            }
        }
        names.push(name);
        words.push(txt);
    }
    notes.iter_mut().for_each(|n| n.1.sort_by(|a, b| a.a.total_cmp(&b.a)));
    if notes.is_empty() {
        return Err("Il file MIDI non contiene note.".into());
    }
    // Controlli prima delle note, a parità di istante; e gli spegnimenti prima di tutto
    let rank = |c: u8| match c { 0x80 => 0, 0x90 => 2, _ => 1 };
    ev.sort_by(|a, b| a.t.total_cmp(&b.t).then(rank(a.cmd).cmp(&rank(b.cmd))));

    let best = words.into_iter().max_by_key(|w| w.iter().filter(|x| x.0 > 0.).count()).unwrap_or_default();
    let syl = if lyr.len() >= 8 || lyr.len() >= best.len() { lyr } else { best };
    let syl: Vec<(f64, String)> = if syl.len() >= 8 { syl } else { vec![] };
    let on: Vec<f64> = syl.iter().filter(|s| s.1.chars().any(|c| c.is_alphanumeric())).map(|s| s.0).collect();
    let guess = notes.iter().map(|(p, n)| (rate(*p, n, &names[p.track], &on), *p)).filter(|x| x.0 > 1.6).max_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1);
    let line = guess.and_then(|g| notes.iter().find(|n| n.0 == g)).map(|n| n.1.clone()).unwrap_or_default();
    let harmony = notes.iter().filter(|(p, _)| Some(*p) != guess).map(|(p, n)| {
        // Volume a zero: la traccia serve a un apparecchio, non all'orecchio
        let mut vol = ev.iter().filter(|e| e.part.ch == p.ch && e.cmd == 0xb0 && e.d1 == 7).peekable();
        let mute = vol.peek().is_some() && vol.all(|e| e.d2 == 0);
        (rate_harmony(*p, n, &names[p.track], &line, mute), *p)
    }).filter(|x| x.0 >= 1.).max_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1);
    let voices = notes
        .iter()
        .filter(|(p, _)| p.ch != 9)
        .map(|(p, n)| {
            let gm = GM[prog[p.ch as usize].unwrap_or(0) as usize / 8];
            let nm = names[p.track].as_str();
            // Se la traccia contiene più canali il suo nome non aiuta a distinguerli
            let shared = notes.iter().filter(|x| x.0.track == p.track).count() > 1;
            Voice { part: *p, name: if nm.is_empty() || nm.len() > 60 || shared { format!("{gm}, canale {}", p.ch + 1) } else { format!("{nm} ({}), canale {}", gm.to_lowercase(), p.ch + 1) }, notes: n.len() }
        })
        .collect();
    // Il tempo che dura di più
    let mut bpm: Vec<(f64, f64)> = (0..map.len()).map(|i| (map.get(i + 1).map_or(end, |m| m.1) - map[i].1, map[i].2)).collect();
    bpm.sort_by(|a, b| b.0.total_cmp(&a.0));
    let bpm = if fixed.is_some() { 120. } else { (60. / (bpm[0].1 * tpq)) as f32 };
    Ok(Song { title, artist, voices, guess, harmony, lyrics: lines(&syl, &line), bpm, dur: end, notes, ev })
}

const HARMONY: [&str; 7] = ["harmon", "armoniz", "vocod", "vocaliz", "controcant", "seconda voce", "2a voce"];

/// Quanto una parte sembra scritta per l'armonizzatore. Da 1 in su è convincente.
fn rate_harmony(p: Part, n: &[Note], name: &str, mel: &[Note], mute: bool) -> f32 {
    if p.ch == 9 || n.len() < 6 {
        return 0.;
    }
    let l = name.to_lowercase();
    let mut s = if HARMONY.iter().any(|k| l.contains(k)) { 2. } else { 0. };
    // Per tradizione sta sul canale 5, ma lì può esserci anche uno strumento qualsiasi: servono altri indizi
    if p.ch != 4 {
        return s;
    }
    s += 0.3;
    if mute {
        s += 1.;
    }
    let mut k: Vec<u8> = n.iter().map(|n| n.key).collect();
    k.sort_unstable();
    if mel.is_empty() || k[k.len() / 2] < 45 {
        return s;
    }
    // È una linea a sé: non deve somigliare alla melodia, ma sta dove si canta.
    // Uno strumento qualsiasi suona anche nell'introduzione e negli intermezzi
    let (mut with, mut all) = (0f64, 0f64);
    let mut phrases: Vec<(f64, f64)> = vec![];
    for m in mel {
        match phrases.last_mut() {
            Some(f) if m.a - f.1 < 4. => f.1 = f.1.max(m.b),
            _ => phrases.push((m.a, m.b)),
        }
    }
    for h in n {
        all += h.b - h.a;
        with += phrases.iter().map(|f| (h.b.min(f.1 + 2.) - h.a.max(f.0 - 1.)).max(0.)).sum::<f64>();
    }
    if with / all.max(0.01) > 0.9 { s + 1. } else { s }
}

/// Quanto una parte somiglia alla melodia cantata.
fn rate(p: Part, n: &[Note], name: &str, on: &[f64]) -> f32 {
    if p.ch == 9 || n.len() < 12 {
        return 0.;
    }
    let l = name.to_lowercase();
    let mut s = 0.;
    if ["melod", "vocal", "voce", "voice", "lead", "canto", "vox", "karaoke", "sing"].iter().any(|k| l.contains(k)) && !["back", "cori", "choir", "chorus", "words"].iter().chain(&HARMONY).any(|k| l.contains(k)) {
        s += 2.;
    }
    // Una voce sola: poche note sovrapposte
    let over = n.windows(2).filter(|w| w[1].a < w[0].b - 0.06).count() as f32 / n.len() as f32;
    s += 0.8 * (1. - 2. * over).max(-1.);
    let mut k: Vec<u8> = n.iter().map(|n| n.key).collect();
    k.sort_unstable();
    if (50..=82).contains(&k[k.len() / 2]) {
        s += 0.3;
    }
    if p.ch == 3 {
        s += 0.3; // per tradizione nei karaoke la melodia sta sul canale 4
    }
    if on.len() >= 8 {
        // Sillabe e note che cominciano insieme: l'indizio più forte
        let near = |t: f64, v: &dyn Fn(usize) -> f64, len: usize| {
            let (mut a, mut b) = (0, len);
            while a < b {
                let m = (a + b) / 2;
                if v(m) < t - 0.07 { a = m + 1 } else { b = m }
            }
            a < len && (v(a) - t).abs() <= 0.07
        };
        let hit = on.iter().filter(|t| near(**t, &|i| n[i].a, n.len())).count() as f32 / on.len() as f32;
        let back = n.iter().filter(|x| near(x.a, &|i| on[i], on.len())).count() as f32 / n.len() as f32;
        s += 4. * 2. * hit * back / (hit + back).max(0.01);
    }
    s
}

/// Dalle sillabe del file alle righe del leggio.
fn lines(syl: &[(f64, String)], mel: &[Note]) -> Vec<Line> {
    // Senza spazi nel testo ogni evento è una parola, salvo i trattini di fine sillaba
    let spaced = syl.iter().filter(|s| s.1.starts_with(' ') || s.1.ends_with(' ')).count() * 8 > syl.len();
    let mut rows: Vec<Vec<Word>> = vec![vec![]];
    let mut glue = false; // la prossima sillaba continua la parola
    let mut last = 0f64;
    for (t, raw) in syl {
        let brk = raw.starts_with(['/', '\\', '\r', '\n']);
        let tail = raw.ends_with(['\r', '\n', '/', '\\']);
        let s = raw.trim_matches(['/', '\\', '\r', '\n']);
        if (brk || t - last > 7.) && rows.last().is_some_and(|r| !r.is_empty()) {
            rows.push(vec![]);
            glue = false;
        }
        let dash = !spaced && s.trim_end().ends_with('-') && s.trim().len() > 1;
        for (i, w) in s.split_whitespace().enumerate() {
            let w = if dash { w.trim_end_matches('-') } else { w };
            let Some(r) = rows.last_mut() else { break };
            match r.last_mut() {
                Some(p) if i == 0 && glue && !s.starts_with(' ') => {
                    p.text.push_str(w);
                    p.end = *t;
                }
                _ => r.push(Word { start: *t, end: *t, text: w.into() }),
            }
        }
        if !s.trim().is_empty() {
            glue = if spaced { !s.ends_with(' ') } else { dash };
            last = *t;
        }
        if tail && rows.last().is_some_and(|r| !r.is_empty()) {
            rows.push(vec![]);
            glue = false;
        }
    }
    // Ogni parola finisce con la sua ultima nota, o quando comincia la successiva
    let starts: Vec<f64> = rows.iter().flatten().map(|w| w.start).collect();
    let mut i = 0;
    for w in rows.iter_mut().flatten() {
        i += 1;
        let next = starts.get(i).copied().unwrap_or(w.end + 2.);
        let sung = mel.iter().filter(|n| n.a >= w.end - 0.08 && n.a <= w.end + 0.08).map(|n| n.b).fold(w.end + 0.35, f64::max);
        w.end = sung.min(next).max(w.start + 0.05);
    }
    // Righe lunghe: si dividono a metà
    let mut out = vec![];
    for r in rows.into_iter().filter(|r| r.iter().any(|w| w.text.chars().any(|c| c.is_alphanumeric()))) {
        let len: usize = r.iter().map(|w| w.text.chars().count() + 1).sum();
        let n = len.div_ceil(48).max(1);
        let (mut cur, mut c) = (vec![], 0);
        for w in r {
            c += w.text.chars().count() + 1;
            cur.push(w);
            if c * n >= len && n > 1 {
                out.push(std::mem::take(&mut cur));
                c = 0;
            }
        }
        out.push(cur);
    }
    out.into_iter().filter(|r| !r.is_empty()).map(|r| Line { start: r[0].start, end: r[r.len() - 1].end, words: r, ..Default::default() }).collect()
}

static FONT: OnceLock<Res<Arc<SoundFont>>> = OnceLock::new();
fn font() -> Res<Arc<SoundFont>> {
    FONT.get_or_init(|| {
        let p = std::env::var_os("CSS_SUONI").map(std::path::PathBuf::from).or_else(|| std::env::current_exe().ok()?.parent().map(|d| d.join("suoni.sf2"))).ok_or("Mancano i suoni per i MIDI.")?;
        let mut f = std::io::BufReader::new(std::fs::File::open(&p).map_err(|_| "Mancano i suoni per i MIDI: ripeti l'installazione del programma.")?);
        SoundFont::new(&mut f).map(Arc::new).map_err(|e| format!("I suoni per i MIDI sono rovinati: {e:?}"))
    })
    .clone()
}

impl Song {
    /// Suona le parti scelte da `on`. `up`: semitoni, tranne la batteria.
    fn play(&self, on: &dyn Fn(Part) -> bool, up: i32, speed: f64, p: Prog, what: &str) -> Res<Stereo> {
        let mut set = SynthesizerSettings::new(SR as i32);
        set.maximum_polyphony = 160;
        let mut syn = Synthesizer::new(&font()?, &set).map_err(|e| format!("I suoni per i MIDI non partono: {e:?}"))?;
        let n = ((self.dur / speed + 2.5) * SR as f64) as usize;
        let mut o = Stereo::zeros(n);
        let mut at = 0;
        for (i, e) in self.ev.iter().enumerate() {
            if i % 512 == 0 {
                p(at as f32 / n as f32, what)?;
            }
            // Le note delle altre parti si saltano; programmi e controlli valgono per tutto il canale
            let note = e.cmd < 0xa0;
            if note && !on(e.part) {
                continue;
            }
            let to = ((e.t / speed * SR as f64) as usize).min(n);
            if to > at {
                syn.render(&mut o.l[at..to], &mut o.r[at..to]);
                at = to;
            }
            let key = if note && e.part.ch != 9 { (e.d1 as i32 + up).clamp(0, 127) } else { e.d1 as i32 };
            syn.process_midi_message(e.part.ch as i32, e.cmd as i32, key, e.d2 as i32);
        }
        syn.render(&mut o.l[at..], &mut o.r[at..]);
        Ok(o)
    }
    /// Base, melodia da ascoltare e melodia da seguire.
    pub fn render(&self, o: &Opts, up: i32, p: Prog) -> Res<(Stereo, Option<Stereo>, Curve)> {
        let sp = o.speed.clamp(0.4, 2.) as f64;
        let mel = o.melody.filter(|m| self.notes.iter().any(|n| n.0 == *m));
        let mut base = self.play(&|x| if Some(x) == mel { o.keep } else { o.keep_harmony || Some(x) != o.harmony }, up, sp, &super::part(p, 0., 0.75), "Suono la base")?;
        let mut guide = match mel {
            Some(m) => Some(self.play(&|x| x == m, up, sp, &super::part(p, 0.75, 1.), "Suono la melodia")?),
            None => None,
        };
        // Stesso volume percepito di una canzone normale
        let level = |x: &mut Stereo, want: f32| {
            let l = super::fx::loudness(x);
            if l > -70. {
                x.gain(super::dsp::undb(want - l));
                super::fx::limit(x, 0.89);
            }
        };
        level(&mut base, -16.);
        if let Some(x) = &mut guide {
            level(x, -18.);
        }
        Ok((base, guide, mel.map(|m| self.curve(m, up, sp)).unwrap_or_default()))
    }
    /// Le note che suonano, istante per istante, senza la batteria: da qui si leggono gli accordi.
    pub fn frames(&self, o: &Opts) -> Vec<super::chords::Frame> {
        use super::chords::{Frame, HOP};
        let sp = o.speed.clamp(0.4, 2.) as f64;
        let mut v = vec![Frame::default(); (self.dur / sp / HOP) as usize + 1];
        for (p, ns) in self.notes.iter().filter(|n| n.0.ch != 9) {
            // La melodia ha note di passaggio: conta poco
            let w = if Some(*p) == o.melody { 0.25 } else { 1. };
            for n in ns {
                let (a, b) = (n.a / sp / HOP + 0.5, n.b / sp / HOP + 0.5);
                for t in a as usize..=(b as usize).min(v.len() - 1) {
                    let k = ((t as f64 + 1.).min(b) - (t as f64).max(a)).max(0.) as f32 * w;
                    let pc = n.key as usize % 12;
                    v[t].all[pc] += k;
                    if n.key < 53 {
                        v[t].low[pc] += k;
                    }
                }
            }
        }
        // Un raddoppio in ottava non deve contare come due note
        v.iter_mut().for_each(|f| f.all.iter_mut().chain(&mut f.low).for_each(|x| *x = x.sqrt()));
        v
    }
    /// Il controcanto scritto nel file, una linea per voce dalla più acuta, al massimo tre.
    pub fn harmony(&self, o: &Opts, up: i32) -> Vec<Curve> {
        let Some(h) = o.harmony.filter(|h| Some(*h) != o.melody) else { return vec![] };
        let Some(ns) = self.notes.iter().find(|n| n.0 == h).map(|n| &n.1) else { return vec![] };
        let sp = o.speed.clamp(0.4, 2.) as f64;
        let len = ((self.dur / sp + 2.5) / STEP) as usize;
        let mut on: Vec<Vec<f32>> = vec![vec![]; len];
        for n in ns {
            let (a, b) = ((n.a / sp / STEP).round() as usize, ((n.b / sp / STEP).round() as usize).min(len));
            (a..b).for_each(|i| on[i].push((n.key as i32 + up) as f32));
        }
        let mel = o.melody.map(|m| self.curve(m, up, sp)).unwrap_or_default();
        let mut out = vec![vec![0f32; len]; 4];
        for (i, k) in on.iter_mut().enumerate() {
            k.sort_by(|a, b| b.total_cmp(a));
            k.dedup();
            k.iter().take(4).enumerate().for_each(|(v, x)| out[v][i] = *x);
        }
        // Se una voce ricalca la melodia per intero, la canta già la voce principale.
        // Un incrocio di passaggio invece resta: la linea non deve saltare
        out.retain(|v| {
            let both: Vec<bool> = v.iter().zip(&mel.midi).filter(|x| *x.0 > 0. && *x.1 > 0.).map(|x| (x.0 - x.1).abs() < 0.5).collect();
            both.is_empty() || both.iter().filter(|x| **x).count() * 10 < both.len() * 8
        });
        // Una voce che compare solo per un attimo non merita un canale
        let used = |v: &Vec<f32>| v.iter().filter(|x| **x > 0.).count();
        let min = (out.iter().map(used).max().unwrap_or(0) / 12).max(12);
        out.into_iter().filter(|v| used(v) >= min).take(3).map(|midi| Curve { midi }).collect()
    }
    fn curve(&self, m: Part, up: i32, speed: f64) -> Curve {
        let mut c = vec![0f32; ((self.dur / speed + 2.5) / STEP) as usize];
        let ns = self.notes.iter().find(|n| n.0 == m).map(|n| n.1.as_slice()).unwrap_or_default();
        for n in ns {
            let (a, b) = ((n.a / speed / STEP).round() as usize, ((n.b / speed / STEP).round() as usize).min(c.len()));
            // Se due note cominciano insieme vale la più acuta
            if ns.iter().any(|x| (x.a - n.a).abs() < 0.02 && x.key > n.key) || a >= b {
                continue;
            }
            // Un quadro di silenzio separa due note uguali di fila
            if a > 0 {
                c[a - 1] = 0.;
            }
            c[a..b].fill((n.key as i32 + up) as f32);
        }
        Curve { midi: c }
    }
}

/// Testo alla velocità scelta.
pub fn stretch(l: &mut [Line], k: f64) {
    for x in l {
        x.start *= k;
        x.end *= k;
        x.words.iter_mut().for_each(|w| { w.start *= k; w.end *= k; });
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    /// Un .kar minimo: parole, melodia sul canale 4, accompagnamento, batteria. 120 bpm.
    pub fn kar() -> Vec<u8> {
        fn track(ev: &[(u32, Vec<u8>)]) -> Vec<u8> {
            let mut b = vec![];
            let mut last = 0;
            for (t, e) in ev {
                let mut d = t - last;
                last = *t;
                let mut v = vec![(d & 127) as u8];
                while d > 127 {
                    d >>= 7;
                    v.push((d & 127) as u8 | 128);
                }
                v.reverse();
                b.extend(v);
                b.extend(e);
            }
            b.extend([0, 0xff, 0x2f, 0]);
            let mut o = b"MTrk".to_vec();
            o.extend((b.len() as u32).to_be_bytes());
            o.extend(b);
            o
        }
        let meta = |k: u8, s: &[u8]| { let mut v = vec![0xff, k, s.len() as u8]; v.extend(s); v };
        let mut w = vec![(0, meta(3, b"Words")), (0, meta(1, b"@TCanzone di prova")), (0, meta(1, b"@TNessuno"))];
        let syl: [&[u8]; 12] = [b"\\La ", b"lu", b"na ", b"sa", b"le", b"/per", b"ch\xe9 ", b"\xe8 ", b"not", b"te ", b"an", b"cora"];
        let keys = [60, 62, 64, 65, 67, 67, 65, 64, 62, 60, 62, 60];
        let (mut m, mut a, mut d) = (vec![(0, vec![0xc3, 73])], vec![(0, vec![0xc0, 0])], vec![]);
        for i in 0..12u32 {
            let t = 480 + i * 240;
            w.push((t, meta(1, syl[i as usize])));
            m.push((t, vec![0x93, keys[i as usize], 100]));
            m.push((t + 220, vec![0x83, keys[i as usize], 0]));
            d.push((t, vec![0x99, 36, 100]));
            d.push((t + 100, vec![0x89, 36, 0]));
            for k in [48, 52, 55] {
                a.push((t, vec![0x90, k, 60]));
            }
            for k in [48, 52, 55] {
                a.push((t + 230, vec![0x80, k, 0]));
            }
        }
        let mut o = b"MThd\0\0\0\x06\0\x01\0\x05\x01\xe0".to_vec();
        for t in [track(&[(0, vec![0xff, 0x51, 3, 7, 0xa1, 0x20])]), track(&w), track(&m), track(&a), track(&d)] {
            o.extend(t);
        }
        o
    }
    #[test]
    fn legge_un_karaoke() {
        let s = parse(&kar()).unwrap();
        assert_eq!((s.title.as_str(), s.artist.as_str(), s.bpm), ("Canzone di prova", "Nessuno", 120.));
        assert_eq!(s.guess, Some(Part { track: 2, ch: 3 }));
        assert_eq!(s.lyrics.iter().map(|l| l.text()).collect::<Vec<_>>(), ["La luna sale", "perché è notte ancora"]);
        assert!((s.lyrics[0].words[1].start - 0.75).abs() < 1e-6 && (s.lyrics[1].start - 1.75).abs() < 1e-6, "{:?}", s.lyrics);
        let c = s.curve(s.guess.unwrap(), 2, 1.);
        assert_eq!(c.at(0.6), 62.);
        assert_eq!(super::super::melody::notes(&c).len(), 12);
        assert!(parse(b"non sono un midi").is_err());
        assert!(parse(&kar()[..60]).is_err() || parse(&kar()[..60]).is_ok(), "non deve bloccarsi");
    }
    #[test]
    fn riconosce_il_controcanto() {
        let v = |x: &[(f64, f64, u8)]| x.iter().map(|n| Note { a: n.0, b: n.1, key: n.2 }).collect::<Vec<_>>();
        let mel: Vec<Note> = (0..40).map(|i| Note { a: 20. + i as f64 * 0.5, b: 20.4 + i as f64 * 0.5, key: 67 }).collect();
        let p = Part { track: 5, ch: 4 };
        // Ritmo tutto suo, anche nelle pause, ma dentro la strofa
        let own = v(&[(21.2, 23.1, 60), (23.3, 25.7, 62), (26.1, 28., 64), (29.2, 31.3, 60), (32.2, 34., 59), (39.6, 41., 60)]);
        assert!(rate_harmony(p, &own, "", &mel, false) >= 1.);
        // Un tappeto che comincia nell'introduzione è uno strumento
        let pad: Vec<Note> = (0..20).map(|i| Note { a: i as f64 * 3., b: i as f64 * 3. + 2.9, key: 60 }).collect();
        assert!(rate_harmony(p, &pad, "", &mel, false) < 1.);
        assert!(rate_harmony(p, &pad, "Vocoder", &mel, false) >= 1. && rate_harmony(p, &pad, "", &mel, true) >= 1.);
        assert!(rate_harmony(Part { ch: 6, ..p }, &own, "", &mel, true) < 1.);
    }
    #[test]
    fn accenti_dei_vecchi_file() {
        for (b, p) in [(&b"citt\xe0 perch\xe9 \xe8"[..], Page::Windows), (b"citt\x85 perch\x82 \x8a", Page::Dos), (b"citt\x88 perch\x8e \x8f", Page::Mac)] {
            assert_eq!(page([b].into_iter()), p);
            assert_eq!(text(b, p), "città perché è");
        }
        assert_eq!(text("già".as_bytes(), Page::Dos), "già");
        for (a, b) in [("CentocittÖ", "Centocittà"), ("Million Reasons (TonalitÖ Uomo)", "Million Reasons (Tonalità Uomo)"), ("Ligabue - Non ‘ Tempo Per Noi", "Ligabue - Non È Tempo Per Noi"), ("Perchä no pió", "Perchè no più")] {
            assert_eq!(mend(a), b);
        }
        // I nomi stranieri e le virgolette vere restano come sono
        for a in ["Motörhead", "Österreich", "Mötley Crüe", "Corazón partió", "Garçon", "Für Elise", "‘Heroes’", "Beyoncé - Déjà Vu", "Città vuota", "Rock 'n' Roll"] {
            assert_eq!(mend(a), a);
        }
    }
    #[test]
    fn altri_modi_di_scrivere_il_testo() {
        let v = |x: &[&str]| -> Vec<(f64, String)> { x.iter().enumerate().map(|(i, s)| (i as f64 * 0.3, s.to_string())).collect() };
        let t = |x: &[&str]| lines(&v(x), &[]).iter().map(|l| l.text()).collect::<Vec<_>>();
        assert_eq!(t(&["Can-", "to", "pia-", "no\r", "nel-", "la", "not-", "te"]), ["Canto piano", "nella notte"]);
        assert_eq!(t(&["Can", "to ", "pia", "no ", "\n", "nel", "la ", "sera"]), ["Canto piano", "nella sera"]);
    }
}
