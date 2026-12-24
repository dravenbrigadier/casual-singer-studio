//! Regia: canzoni, riprese, lavorazione e comandi dell'interfaccia.
use super::{
    audio::{self, Audio, Deck},
    cam, chords::{self, Chord},
    codec::{self, Tags},
    denoise,
    dsp::{peaks, undb, Stereo},
    echo,
    fx::{self, Look, Mix},
    link,
    lyrics::{self, Whisper},
    melody::{self, Key, Note},
    midi, models, onnx, part,
    pitch::{self, Curve},
    project::{self, Auto, Duet, Entry, Library, Party, Plan, Second, Shot, Song, Take, Timbre},
    score,
    separate::{self, Mdx},
    tune::{self, Choir, Tune},
    update, video, voice, Ctx, Prog, Res, Ui, SR, STOP,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard};

const HQ3: Mdx = Mdx { n_fft: 6144, dim_f: 3072, dim_t: 256, gain: 1.022 };
const VOC: Mdx = Mdx { n_fft: 7680, dim_f: 3072, dim_t: 256, gain: 1.021 };
const KARA: Mdx = Mdx { n_fft: 5120, dim_f: 2048, dim_t: 256, gain: 1.065 };

/// L'eco tolta, per riconoscere un lavoro già fatto: «w» distingue il metodo attuale da quello di prima.
fn how(m: &Mix) -> String {
    if m.dereverb > 0.01 { format!("w{}", m.dereverb) } else { "0".into() }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub out: String,
    pub mic: String,
    /// Ritardo misurato per ogni coppia cuffie/microfono, in millisecondi
    pub delay: HashMap<String, f32>,
    pub gpu: bool,
    pub library: String,
    pub count: u32,
    pub auto_update: bool,
    pub last_check: u64,
    pub last_version: String,
    /// Percorso audio: "auto", "esclusiva", "normale"
    pub path: String,
    /// Estensione comoda di chi canta: nota più bassa e più alta (MIDI)
    pub range: Option<[f32; 2]>,
    /// Lavorazione scelta per tutte le canzoni nuove
    pub plan: Option<Plan>,
    /// Il diario dei progressi comincia da qui
    pub progress_from: u64,
    /// Correzione tra le immagini della webcam e la voce, in millisecondi
    pub cam_ms: f32,
}
impl Default for Settings {
    fn default() -> Self {
        Settings { out: String::new(), mic: String::new(), delay: HashMap::new(), gpu: true, library: String::new(), count: 4, auto_update: true, last_check: 0, last_version: String::new(), path: "auto".into(), range: None, plan: None, progress_from: 0, cam_ms: 0. }
    }
}
impl Settings {
    /// Che strada usare quando si canta e quando si ascolta soltanto.
    fn speed(&self, mic: bool) -> audio::Speed {
        match (self.path.as_str(), mic) {
            ("normale", _) => audio::Speed::Plain,
            ("esclusiva", true) => audio::Speed::Alone,
            (_, true) => audio::Speed::Auto,
            _ => audio::Speed::Gentle,
        }
    }
    fn pair(&self) -> String {
        format!("{} | {}", self.out, self.mic)
    }
    fn lag(&self) -> f32 {
        self.delay.get(&self.pair()).copied().unwrap_or(0.)
    }
}

type Buf = Arc<Vec<f32>>;
/// Risultati intermedi, con la chiave delle regolazioni che li hanno prodotti.
#[derive(Default, Clone)]
struct Work {
    /// Tutto quello da cui dipende il risultato
    key: String,
    raw: (String, Buf),
    clean: (String, Buf),
    timbre: (String, Buf),
    curve: (String, Arc<Curve>),
    notes: Vec<Note>,
    tuned: (String, Buf),
    sung: Arc<Curve>,
    parts: HashMap<String, (String, Buf)>,
    /// Quello che si ascolta
    voice: Option<Arc<Stereo>>,
    choir: Option<Arc<Stereo>>,
    /// Quello che viene da questa sola ripresa
    solo: Option<Arc<Stereo>>,
    chorus: Option<Arc<Stereo>>,
    due: Due,
}
/// Il controcanto cantato: ripulito, seguito nelle note, da solo in cuffia.
#[derive(Default, Clone)]
struct Due {
    clean: (String, Buf),
    curve: Arc<Curve>,
    sung: Arc<Curve>,
    solo: Option<Arc<Stereo>>,
}
#[derive(Clone)]
struct Open {
    song: Song,
    base: Arc<Stereo>,
    guide: Option<Arc<Stereo>>,
    /// Melodia originale nella tonalità attuale della base
    melody: Arc<Curve>,
    /// Controcanto scritto nel MIDI, nella stessa tonalità
    lines: Vec<Curve>,
    /// Gli accordi, nella tonalità d'origine. Assenti finché non si cercano
    chords: Option<Arc<Vec<Chord>>>,
    /// La ripresa su cui si lavora. In un duetto `voice` e `choir` contengono tutti e due
    work: Work,
    /// L'altra voce del duetto
    other: Work,
    /// Le due voci da sole
    duo: [Option<Arc<Stereo>>; 2],
}

impl Open {
    /// Dove si canta la parte di qualcuno; `None` se non c'è da distinguere.
    fn turns(&self, part: Option<u8>) -> Option<Vec<(f64, f64)>> {
        self.song.duet.as_ref().filter(|_| !self.song.lyrics.is_empty())?;
        part.map(|p| self.song.turns(p))
    }
    /// Linea da seguire per il controcanto: quale, e le sue note (nessuna se è libero).
    fn second_line(&self) -> (String, Option<Curve>) {
        let s = &self.song;
        let mut kind = s.second_line.clone();
        let written = |k: &str| k.strip_prefix("midi").and_then(|v| v.parse::<usize>().ok()).and_then(|v| self.lines.get(v.wrapping_sub(1)));
        if kind.is_empty() || (kind.starts_with("midi") && written(&kind).is_none()) {
            kind = if self.lines.is_empty() { "terza+" } else { "midi1" }.into();
        }
        if let Some(l) = written(&kind) {
            return (kind, Some(l.clone()));
        }
        let k = match kind.as_str() {
            "terza+" => 2,
            "terza-" => -2,
            "sesta-" => -5,
            _ => return (kind, None),
        };
        // Senza la melodia originale si parte da quella che ho cantato io
        let notes: Vec<Note> = if s.guide { melody::notes(&self.melody) } else { self.work.notes.iter().map(|n| Note { midi: n.to, ..n.clone() }).collect() };
        let key = moved(s.key, s.transpose);
        let mut c = vec![0f32; (self.base.len() as f64 / SR as f64 / pitch::STEP).ceil() as usize + 1];
        for n in notes {
            let (a, b) = ((n.start / pitch::STEP).round() as usize, ((n.end / pitch::STEP).round() as usize).min(c.len()));
            if a < b {
                c[a..b].fill(key.degree(n.midi, k));
            }
        }
        (kind, Some(Curve { midi: c }))
    }
    /// La voce del cantante originale; nei MIDI non c'è, la melodia è suonata da uno strumento.
    fn sung(&self) -> Option<&Stereo> {
        self.guide.as_deref().filter(|_| self.song.midi.is_none())
    }
}

pub struct Studio {
    ui: Arc<dyn Ui>,
    conf: PathBuf,
    models: PathBuf,
    update_dir: PathBuf,
    set: Mutex<Settings>,
    lib: Mutex<PathBuf>,
    pub audio: Audio,
    voice: voice::Voice,
    /// Una lavorazione pesante è in corso
    heavy: AtomicBool,
    /// Presente mentre si canta la seconda voce: linea suonata, con la chiave di come è stata fatta
    due: Mutex<Option<(String, Option<Arc<Stereo>>)>>,
    link: link::Link,
    open: Mutex<Option<Open>>,
    busy: AtomicBool,
    stop: AtomicBool,
    rec: Mutex<Option<String>>,
    /// La webcam sta registrando
    tape: Mutex<Option<cam::Tape>>,
}

/// Scrive nel diario il voto di una ripresa, o aggiorna quello che c'era. Quelle composte da altre non contano.
fn note_down(d: &mut Vec<Entry>, s: &Song, id: u32) -> bool {
    let Some((t, v)) = s.takes.iter().find(|t| t.id == id).and_then(|t| t.score.as_ref().map(|v| (t, v))) else { return false };
    if !t.plain() || v.total == 0 {
        return false;
    }
    let mut score = v.clone();
    score.phrases.clear();
    let e = Entry { song: s.id.clone(), take: id, when: t.when, title: s.title.clone(), singer: s.who(t), score };
    match d.iter_mut().find(|x| x.when == e.when && x.take == e.take && x.song == e.song) {
        Some(x) => *x = e,
        None => d.push(e),
    }
    true
}

/// Lascia solo quello che cade nei tratti dati, con entrate e uscite morbide.
fn only(x: &[f32], spans: &[(f64, f64)]) -> Vec<f32> {
    let f = SR as f64 * 0.05;
    let mut o = vec![0f32; x.len()];
    for (a, b) in spans {
        let (a, b) = (a * SR as f64, b * SR as f64);
        for i in (a - f).max(0.) as usize..((b + f).max(0.) as usize).min(x.len()) {
            let g = ((i as f64 - a) / f + 1.).min((b - i as f64) / f + 1.).clamp(0., 1.) as f32;
            o[i] = if g > 0.999 { x[i] } else { let v = x[i] * g; if v.abs() > o[i].abs() { v } else { o[i] } };
        }
    }
    o
}
/// La parte di melodia che cade nei tratti dati.
fn sieve(c: &Curve, spans: &Option<Vec<(f64, f64)>>) -> Curve {
    let Some(s) = spans else { return c.clone() };
    Curve { midi: c.midi.iter().enumerate().map(|(i, m)| { let t = i as f64 * pitch::STEP; if s.iter().any(|s| t >= s.0 && t < s.1) { *m } else { 0. } }).collect() }
}

fn arg<T: DeserializeOwned>(a: &Value, k: &str) -> Res<T> {
    serde_json::from_value(a[k].clone()).map_err(|e| format!("Dato non valido ({k}): {e}"))
}
fn opt<T: DeserializeOwned>(a: &Value, k: &str) -> Option<T> {
    serde_json::from_value(a[k].clone()).ok()
}
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // Un lavoro interrotto da un errore interno non deve bloccare il programma
    m.lock().unwrap_or_else(|e| e.into_inner())
}
fn round(c: &Curve) -> Vec<f32> {
    c.midi.iter().map(|m| (m * 100.).round() / 100.).collect()
}
fn lifted(c: &Curve, n: i32) -> Curve {
    Curve { midi: c.midi.iter().map(|m| if *m > 0. { m + n as f32 } else { 0. }).collect() }
}
fn moved(k: Key, n: i32) -> Key {
    Key { tonic: (k.tonic as i32 + n).rem_euclid(12) as u8, ..k }
}

/// Una linea suonata con un timbro morbido, per seguirla mentre si canta.
fn whistle(c: &Curve, base: &Stereo) -> Stereo {
    let hop = pitch::STEP * SR as f64;
    let (mut ph, mut a, mut m) = (0f64, 0f32, 60f32);
    let x: Vec<f32> = (0..base.len()).map(|i| {
        let v = c.midi.get((i as f64 / hop) as usize).copied().unwrap_or(0.);
        if v > 0. {
            m = if a < 0.02 { v } else { m + (v - m) * 0.004 };
        }
        a += (if v > 0. { 1. } else { 0. } - a) * 0.0012;
        ph = (ph + super::dsp::midi_hz(m) as f64 / SR as f64).fract();
        let p = ph as f32 * std::f32::consts::TAU;
        a * (p.sin() + 0.35 * (2. * p).sin() + 0.12 * (3. * p).sin())
    }).collect();
    let mut s = Stereo::from_mono(&x);
    let (l, b) = (fx::loudness(&s), fx::loudness(base).max(-30.));
    s.gain(if l > -70. { undb(b - 1. - l) } else { 0. });
    s
}
/// Mette `x` nel brano a partire dal secondo `at`.
fn placed(x: &[f32], at: f64, n: usize) -> Vec<f32> {
    let s = (at * SR as f64).round() as i64;
    (0..n as i64).map(|i| usize::try_from(i - s).ok().and_then(|k| x.get(k)).copied().unwrap_or(0.)).collect()
}
/// Solo quello che cade tra due istanti.
fn within(c: &Curve, from: f64, to: f64) -> Curve {
    Curve { midi: c.midi.iter().enumerate().map(|(i, m)| { let t = i as f64 * pitch::STEP; if t >= from && t < to { *m } else { 0. } }).collect() }
}
/// Sostituisce in `x` i campioni da `a` a `z` con quelli di `y`, senza scatti.
fn graft(x: &mut [f32], y: &[f32], a: usize, z: usize, g: f32) {
    let (n, f) = (x.len(), (SR / 60) as i64);
    for i in (a as i64 - f).max(0)..(z as i64 + f).min(n as i64) {
        let up = if a == 0 { 1. } else { ((i - a as i64 + f) as f32 / (2 * f) as f32).clamp(0., 1.) };
        let dn = if z == n { 1. } else { ((z as i64 + f - i) as f32 / (2 * f) as f32).clamp(0., 1.) };
        let (i, h) = (i as usize, up * dn);
        x[i] = x[i] * (1. - h) + y[i] * g * h;
    }
}

/// Cambia la durata senza cambiare la tonalità.
fn stretched(s: &Stereo, len: usize) -> Stereo {
    let mut st = signalsmith_stretch::Stretch::preset_default(2, SR as u32);
    let x: Vec<f32> = s.l.iter().zip(&s.r).flat_map(|(a, b)| [*a, *b]).collect();
    let mut y = vec![0f32; len * 2];
    if !st.exact(&x, &mut y) {
        return s.clone();
    }
    let (l, r) = y.chunks_exact(2).map(|c| (c[0], c[1])).unzip();
    Stereo::new(l, r)
}

/// Alza o abbassa la base di `n` semitoni senza cambiarne la durata.
pub fn transpose(s: &Stereo, n: i32) -> Stereo {
    if n == 0 || s.is_empty() {
        return s.clone();
    }
    let mut st = signalsmith_stretch::Stretch::preset_default(2, SR as u32);
    st.set_transpose_factor_semitones(n as f32, Some(8000. / SR as f32));
    let x: Vec<f32> = s.l.iter().zip(&s.r).flat_map(|(a, b)| [*a, *b]).collect();
    let mut y = vec![0f32; x.len()];
    if !st.exact(&x, &mut y) {
        return s.clone();
    }
    let (l, r) = y.chunks_exact(2).map(|c| (c[0], c[1])).unzip();
    Stereo::new(l, r)
}

impl Studio {
    /// `conf`: impostazioni; `local`: modelli e componenti; `music`: cartella predefinita delle canzoni.
    pub fn new(ui: Arc<dyn Ui>, conf: PathBuf, local: PathBuf, music: PathBuf) -> Arc<Studio> {
        let _ = std::fs::create_dir_all(&conf);
        let _ = std::fs::create_dir_all(&local);
        let set: Settings = std::fs::read(conf.join("impostazioni.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        // Un processore resta sempre libero per l'audio, e chi lavora ha meno precedenza
        let _ = rayon::ThreadPoolBuilder::new().num_threads(std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(1).max(1))).start_handler(|_| audio::humble()).build_global();
        onnx::setup(local.join("scheda-video.json"), set.gpu);
        let lib = if set.library.is_empty() { music } else { set.library.clone().into() };
        update::clean(&local.join("aggiornamento"));
        // Il modello che toglieva l'eco fino alla 0.9.0 non serve più
        let _ = std::fs::remove_file(local.join("modelli").join("Reverb_HQ_By_FoxJoy.onnx"));
        Arc::new(Studio {
            audio: Audio::new(ui.clone()),
            ui,
            models: local.join("modelli"),
            update_dir: local.join("aggiornamento"),
            voice: voice::Voice { dir: local.join("voce") },
            due: Mutex::new(None),
            heavy: AtomicBool::new(false),
            link: link::Link { dir: local.join("link") },
            conf,
            set: Mutex::new(set),
            lib: Mutex::new(lib),
            open: Mutex::new(None),
            busy: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            rec: Mutex::new(None),
            tape: Mutex::new(None),
        })
    }
    fn lib(&self) -> Library {
        Library { root: lock(&self.lib).clone() }
    }
    fn save_set(&self, f: impl FnOnce(&mut Settings)) -> Res<()> {
        let mut s = lock(&self.set);
        f(&mut s);
        let b = serde_json::to_vec_pretty(&*s).ctx("Impostazioni")?;
        codec::write_atomic(&self.conf.join("impostazioni.json"), |w| std::io::Write::write_all(w, &b))
    }
    /// Legge il diario dei progressi, lo cambia e lo riscrive.
    fn diary<T>(&self, f: impl FnOnce(&mut Vec<Entry>) -> T) -> Res<T> {
        static ONE: Mutex<()> = Mutex::new(());
        let _g = lock(&ONE);
        let p = self.conf.join("progressi.json");
        let mut d: Vec<Entry> = std::fs::read(&p).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let r = f(&mut d);
        d.sort_by_key(|e| e.when);
        let b = serde_json::to_vec(&d).ctx("Progressi")?;
        codec::write_atomic(&p, |w| std::io::Write::write_all(w, &b))?;
        Ok(r)
    }
    /// Riascolta le riprese di prima che esistesse il diario, per sapere come è venuta ogni nota.
    fn learn(&self, p: Prog) -> Res<Value> {
        let lib = self.lib();
        let old: Vec<(Song, Vec<Take>)> = lib.list().into_iter().filter(|s| s.guide).map(|s| { let t = s.takes.iter().filter(|t| t.plain() && t.score.as_ref().is_some_and(|v| v.total > 0 && v.notes.is_empty())).cloned().collect(); (s, t) }).filter(|x: &(Song, Vec<Take>)| !x.1.is_empty()).collect();
        let tot = old.iter().map(|x| x.1.len()).sum::<usize>().max(1);
        let mut i = 0;
        for (s, ts) in old {
            let c: Vec<f32> = std::fs::read(lib.dir(&s.id)?.join("melodia.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            let c = Curve { midi: c };
            let mut new = vec![];
            for t in ts {
                p(i as f32 / tot as f32, "Riascolto le tue riprese")?;
                i += 1;
                let Ok(x) = self.aligned(&s, &t, (s.dur * SR as f64) as usize) else { continue };
                let from = t.at - t.nudge as f64 / 1000.;
                let turns = s.duet.as_ref().filter(|_| !s.lyrics.is_empty()).and(t.part).map(|p| s.turns(p));
                new.push((t.id, score::score(&pitch::detect(&x)?, &sieve(&lifted(&c, t.transpose), &turns), (from, from + t.len))));
            }
            let put = |s: &mut Song| for (id, v) in &new {
                if let Some(t) = s.takes.iter_mut().find(|t| t.id == *id) {
                    t.score = Some(v.clone());
                }
            };
            let mut fresh = lib.open(&s.id)?;
            if lock(&self.open).as_ref().is_some_and(|o| o.song.id == s.id) {
                self.edit(|o| { put(&mut o.song); fresh = o.song.clone(); Ok(()) })?;
            } else {
                put(&mut fresh);
                lib.save(&fresh)?;
            }
            self.diary(|d| for (id, _) in &new { note_down(d, &fresh, *id); })?;
        }
        self.progress()
    }
    fn progress(&self) -> Res<Value> {
        let songs = self.lib().list();
        let from = lock(&self.set).progress_from;
        let list = self.diary(|d| {
            for s in &songs {
                for t in s.takes.iter().filter(|t| t.when > from) {
                    note_down(d, s, t.id);
                }
            }
            d.clone()
        })?;
        // Quante si possono ancora riascoltare
        let old = songs.iter().filter(|s| s.guide).flat_map(|s| &s.takes).filter(|t| t.when > from && t.plain() && t.score.as_ref().is_some_and(|v| v.total > 0 && v.notes.is_empty())).count();
        Ok(json!({ "list": list, "old": old }))
    }
    fn snapshot(&self) -> Res<Open> {
        lock(&self.open).clone().ok_or_else(|| "Apri prima una canzone.".into())
    }
    /// Modifica la canzone aperta e la salva.
    fn edit<T>(&self, f: impl FnOnce(&mut Open) -> Res<T>) -> Res<T> {
        let mut g = lock(&self.open);
        let o = g.as_mut().ok_or("Apri prima una canzone.")?;
        let r = f(o)?;
        self.lib().save(&o.song)?;
        Ok(r)
    }

    /// Avvia un lavoro lungo; uno alla volta.
    fn job(self: &Arc<Self>, kind: &str, f: impl FnOnce(&Arc<Studio>, Prog) -> Res<Value> + Send + 'static) -> Res<Value> {
        if self.busy.swap(true, Relaxed) {
            return Err("C'è già un lavoro in corso: aspetta che finisca, oppure annullalo.".into());
        }
        self.stop.store(false, Relaxed);
        let (me, kind) = (self.clone(), kind.to_string());
        std::thread::spawn(move || {
            audio::humble();
            // I ritocchi di un attimo non cambiano strada alla cuffia
            let hard = kind != "lavora";
            if hard {
                me.strain(true);
            }
            let last = Mutex::new((std::time::Instant::now(), String::new()));
            let (m, k) = (me.clone(), kind.clone());
            let p = move |f: f32, s: &str| -> Res<()> {
                if m.stop.load(Relaxed) {
                    return Err(STOP.into());
                }
                let mut l = lock(&last);
                if l.0.elapsed().as_millis() > 90 || l.1 != s {
                    *l = (std::time::Instant::now(), s.to_string());
                    m.ui.emit("job", json!({ "kind": k, "f": f, "text": s }));
                }
                Ok(())
            };
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&me, &p))).unwrap_or_else(|_| Err("Errore interno: il lavoro si è fermato. Le riprese sono al sicuro.".into()));
            if hard {
                me.strain(false);
            }
            me.busy.store(false, Relaxed);
            me.ui.emit("job-end", match r {
                Ok(v) => json!({ "kind": kind, "ok": true, "data": v }),
                Err(e) => json!({ "kind": kind, "ok": false, "stopped": e == STOP, "error": e }),
            });
        });
        Ok(json!(true))
    }

    // ───────────────────────────── canzoni ─────────────────────────────

    fn import(&self, path: &str, a: &Value, p: Prog) -> Res<Value> {
        if path.starts_with("https://") || path.starts_with("http://") {
            let (f, t, r) = self.link.fetch(path, &part(p, 0., 0.2))?;
            let out = self.import_file(&f, Some(Tags { title: t, artist: r }), a, &part(p, 0.2, 1.));
            self.link.done();
            return out;
        }
        let f = Path::new(path);
        if midi::is_midi(f) { self.import_midi(f, a, p) } else { self.import_file(f, None, a, p) }
    }
    fn import_midi(&self, path: &Path, a: &Value, p: Prog) -> Res<Value> {
        p(0., "Leggo il MIDI")?;
        let data = std::fs::read(path).ctx("Il file non si apre")?;
        let m = midi::parse(&data)?;
        if m.dur > 1200. {
            return Err("Il file dura più di 20 minuti: serve una singola canzone.".into());
        }
        let o: midi::Opts = opt(a, "midi").unwrap_or(midi::Opts { melody: m.guess, harmony: m.harmony, ..Default::default() });
        let (base, guide, curve) = m.render(&o, 0, &part(p, 0.02, 0.85))?;
        let name = midi::mend(&path.file_stem().map(|s| s.to_string_lossy().replace('_', " ")).unwrap_or_default());
        let (mut title, mut artist) = (m.title.clone(), m.artist.clone());
        // Nei .kar il secondo titolo è spesso un indirizzo o la firma di chi ha scritto il file
        if artist.contains("www") || artist.contains('@') || artist.to_lowercase().contains("sequenc") {
            artist.clear();
        }
        if title.is_empty() {
            match name.split_once(" - ") {
                Some((b, t)) => (artist, title) = (b.trim().into(), t.trim().into()),
                None => title = name.trim().into(),
            }
        }
        let sp = o.speed.clamp(0.4, 2.);
        let mut lyrics = m.lyrics.clone();
        midi::stretch(&mut lyrics, 1. / sp as f64);
        p(0.88, "Cerco la tonalità")?;
        let key = Key { cents: 0., ..melody::key(&base.mono(), guide.is_some().then_some(&curve)) };
        let note = if lyrics.is_empty() { "Nel file MIDI non c'è il testo: puoi incollarlo tu." } else { "" };
        let mut choirs = tune::choirs();
        tune::set_written(&mut choirs, m.harmony(&o, 0).len());
        let song = Song { title, artist, when: project::now(), dur: base.len() as f64 / SR as f64, key, bpm: (m.bpm * sp * 10.).round() / 10., guide: guide.is_some(), midi: Some(o), lyrics, choirs, timbre: Timbre { model: String::new(), amount: 0.7 }, ..Default::default() };
        p(0.93, "Salvo la canzone")?;
        let ch = chords::find(&m.frames(song.midi.as_ref().unwrap_or(&Default::default())), &song.key);
        let id = self.store(song, &base, guide.as_ref(), &curve, Some(&data))?;
        self.keep_chords(&id, &ch)?;
        Ok(json!({ "id": id, "note": note }))
    }
    /// Scrive una canzone nuova; se qualcosa va storto non lascia resti.
    fn store(&self, mut song: Song, base: &Stereo, guide: Option<&Stereo>, curve: &Curve, midi: Option<&[u8]>) -> Res<String> {
        if let Some(p) = &lock(&self.set).plan {
            p.put(&mut song);
        }
        let lib = self.lib();
        let (id, dir) = lib.create(&song.title, &song.artist)?;
        song.id = id.clone();
        let r = self.put_tracks(&dir, base, guide, curve).and_then(|_| match midi {
            Some(b) => codec::write_atomic(&dir.join("brano.mid"), |w| std::io::Write::write_all(w, b)),
            None => Ok(()),
        });
        if let Err(e) = r.and_then(|_| lib.save(&song)) {
            let _ = lib.save(&song);
            let _ = lib.delete(&id);
            return Err(e);
        }
        Ok(id)
    }
    fn put_tracks(&self, dir: &Path, base: &Stereo, guide: Option<&Stereo>, curve: &Curve) -> Res<()> {
        codec::keep(&dir.join("base.flac"), base)?;
        if let Some(g) = guide {
            codec::keep(&dir.join("guida.flac"), g)?;
            let j = serde_json::to_vec(&round(curve)).ctx("Melodia")?;
            codec::write_atomic(&dir.join("melodia.json"), |w| std::io::Write::write_all(w, &j))?;
        }
        Ok(())
    }
    fn keep_chords(&self, id: &str, c: &[Chord]) -> Res<()> {
        let j = serde_json::to_vec(c).ctx("Accordi")?;
        codec::write_atomic(&self.lib().dir(id)?.join("accordi.json"), |w| std::io::Write::write_all(w, &j))
    }
    /// Gli accordi di una canzone aggiunta prima che il programma li sapesse trovare.
    fn find_chords(&self, p: Prog) -> Res<Value> {
        let o = self.snapshot()?;
        let s = &o.song;
        p(0.05, "Cerco gli accordi")?;
        let d = self.lib().dir(&s.id)?;
        let f = match &s.midi {
            Some(m) => midi::parse(&std::fs::read(d.join("brano.mid")).ctx("Manca il file MIDI della canzone")?)?.frames(m),
            None => chords::listen(&project::read(&d.join("base.flac"))?.mono(), s.key.cents),
        };
        p(0.8, "Cerco gli accordi")?;
        let c = chords::find(&f, &s.key);
        self.keep_chords(&s.id, &c)?;
        self.edit(|q| { if q.song.id == s.id { q.chords = Some(Arc::new(c)); } Ok(()) })?;
        Ok(json!({}))
    }
    /// Cambia melodia o velocità di una canzone MIDI.
    fn remidi(&self, o: midi::Opts, p: Prog) -> Res<Value> {
        self.audio.pause();
        let old = self.snapshot()?;
        let was = old.song.midi.clone().ok_or("Questa canzone non è un MIDI.")?;
        if was.speed != o.speed && !old.song.takes.is_empty() {
            return Err("La velocità si cambia prima di registrare: le riprese fatte andrebbero fuori tempo.".into());
        }
        let dir = self.lib().dir(&old.song.id)?;
        let m = midi::parse(&std::fs::read(dir.join("brano.mid")).ctx("Manca il file MIDI della canzone")?)?;
        let (base, guide, curve) = m.render(&o, 0, &part(p, 0., 0.7))?;
        p(0.75, "Salvo la canzone")?;
        // Le versioni in altre tonalità vanno rifatte
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if (n.starts_with("base ") || n.starts_with("guida ")) && n.ends_with(".flac") {
                let _ = std::fs::remove_file(e.path());
            }
        }
        self.put_tracks(&dir, &base, guide.as_ref(), &curve)?;
        let mut s = old.song.clone();
        midi::stretch(&mut s.lyrics, (was.speed / o.speed) as f64);
        s.bpm = (s.bpm * o.speed / was.speed * 10.).round() / 10.;
        s.guide = guide.is_some();
        s.dur = base.len() as f64 / SR as f64;
        tune::set_written(&mut s.choirs, m.harmony(&o, 0).len());
        self.keep_chords(&s.id, &chords::find(&m.frames(&o), &s.key))?;
        s.midi = Some(o);
        self.lib().save(&s)?;
        let id = s.id.clone();
        self.open_song(&id)?;
        if !s.takes.is_empty() { self.finish(false, &part(p, 0.8, 1.))?; }
        Ok(json!({}))
    }

    fn import_file(&self, path: &Path, known: Option<Tags>, a: &Value, p: Prog) -> Res<Value> {
        p(0., "Leggo la canzone")?;
        let (x, tags) = codec::decode(path)?;
        let tags = known.unwrap_or(tags);
        if x.len() > SR * 60 * 20 {
            return Err("Il file dura più di 20 minuti: serve una singola canzone.".into());
        }
        let name = midi::mend(&path.file_stem().map(|s| s.to_string_lossy().replace('_', " ")).unwrap_or_default());
        let ready = opt::<String>(a, "mode").as_deref() == Some("base");
        let (mut title, mut artist) = (tags.title.trim().to_string(), tags.artist.trim().to_string());
        if title.is_empty() {
            match name.split_once(" - ") {
                Some((b, t)) => (artist, title) = (b.trim().into(), t.trim().into()),
                None => title = name.trim().into(),
            }
        }
        let high = opt(a, "high").unwrap_or(true);
        let choirs = opt(a, "choirs").unwrap_or(false);
        let (base, guide) = if ready {
            (x, None)
        } else {
            let q = part(p, 0.02, 0.72);
            let base = if choirs {
                let net = onnx::Net::load(&models::want(&self.models, "cori")?)?;
                separate::run(&net, KARA, &x, high, &q, "Tolgo la voce principale")?
            } else {
                let net = onnx::Net::load(&models::want(&self.models, "base")?)?;
                let b = separate::run(&net, HQ3, &x, false, &part(&q, 0., if high { 0.5 } else { 1. }), "Tolgo la voce")?;
                if high {
                    let net = onnx::Net::load(&models::want(&self.models, "voce")?)?;
                    let v = separate::run(&net, VOC, &x, false, &part(&q, 0.5, 1.), "Isolo la voce originale")?;
                    let mut m = separate::minus(&x, &v);
                    m.add(&b, 1.);
                    m.gain(0.5);
                    m
                } else {
                    b
                }
            };
            let g = separate::minus(&x, &base);
            (base, Some(g))
        };
        p(0.73, "Ascolto la melodia")?;
        let gm = guide.as_ref().map(|g| g.mono());
        let curve = match &gm {
            Some(g) => pitch::detect(g)?,
            None => Curve::default(),
        };
        let bm = base.mono();
        p(0.77, "Cerco tonalità e tempo")?;
        let key = melody::key(&bm, gm.is_some().then_some(&curve));
        let bpm = melody::tempo(&bm);
        let mut song = Song { title, artist, when: project::now(), dur: base.len() as f64 / SR as f64, key, bpm: (bpm * 10.).round() / 10., guide: guide.is_some(), choirs: tune::choirs(), timbre: Timbre { model: String::new(), amount: 0.7 }, ..Default::default() };
        // Se manca il modello, o non riesce, la canzone si importa lo stesso
        let mut note = String::new();
        if let (Some(g), true) = (&gm, opt(a, "lyrics").unwrap_or(true)) {
            if let Some(d) = models::path(&self.models, "testo") {
                let r = Whisper::load(&d).and_then(|mut w| w.song(g, &curve, opt::<String>(a, "lang").as_deref(), &part(p, 0.79, 0.95)));
                match r {
                    Ok((l, t)) => (song.lang, song.lyrics) = (l, t),
                    Err(e) if e == STOP => return Err(e),
                    Err(e) => note = e,
                }
            }
        }
        p(0.95, "Salvo la canzone")?;
        p(0.96, "Cerco gli accordi")?;
        let ch = chords::find(&chords::listen(&bm, song.key.cents), &song.key);
        let id = self.store(song, &base, guide.as_ref(), &curve, None)?;
        self.keep_chords(&id, &ch)?;
        Ok(json!({ "id": id, "note": note }))
    }

    /// Base e voce originale nella tonalità scelta.
    fn tracks(&self, s: &Song) -> Res<(Arc<Stereo>, Option<Arc<Stereo>>, Arc<Curve>, Vec<Curve>)> {
        let d = self.lib().dir(&s.id)?;
        let get = |n: &str| -> Res<Stereo> {
            if s.transpose == 0 {
                return project::read(&d.join(format!("{n}.flac")));
            }
            let f = d.join(format!("{n} {:+}.flac", s.transpose));
            if f.is_file() {
                return project::read(&f);
            }
            if let Some(o) = &s.midi {
                // Un MIDI si suona direttamente nella nuova tonalità, senza perdere qualità
                let (b, g, _) = midi::parse(&std::fs::read(d.join("brano.mid")).ctx("Manca il file MIDI della canzone")?)?.render(o, s.transpose, &|_, _| Ok(()))?;
                let g = g.unwrap_or_default();
                codec::keep(&d.join(format!("base {:+}.flac", s.transpose)), &b)?;
                if s.guide {
                    codec::keep(&d.join(format!("guida {:+}.flac", s.transpose)), &g)?;
                }
                return Ok(if n == "base" { b } else { g });
            }
            let y = transpose(&project::read(&d.join(format!("{n}.flac")))?, s.transpose);
            codec::keep(&f, &y)?;
            Ok(y)
        };
        let base = get("base")?;
        let guide = if s.guide { Some(Arc::new(get("guida")?)) } else { None };
        let c: Vec<f32> = std::fs::read(d.join("melodia.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let lines = match &s.midi {
            Some(o) if o.harmony.is_some() => midi::parse(&std::fs::read(d.join("brano.mid")).ctx("Manca il file MIDI della canzone")?)?.harmony(o, s.transpose),
            _ => vec![],
        };
        Ok((Arc::new(base), guide, Arc::new(lifted(&Curve { midi: c }, s.transpose)), lines))
    }
    fn open_song(&self, id: &str) -> Res<Value> {
        if self.audio.recording() {
            return Err("Ferma prima la registrazione.".into());
        }
        let song = self.lib().open(id)?;
        self.audio.pause();
        *lock(&self.due) = None;
        let (base, guide, melody, lines) = self.tracks(&song)?;
        let chords = std::fs::read(self.lib().dir(id)?.join("accordi.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).map(Arc::new);
        *lock(&self.open) = Some(Open { song, base, guide, melody, lines, chords, work: Work::default(), other: Work::default(), duo: [None, None] });
        self.load_deck();
        self.audio.seek(0.);
        self.view()
    }
    fn load_deck(&self) {
        if let Some(o) = lock(&self.open).as_ref() {
            let mut t = [Some(o.base.clone()), o.guide.clone(), o.work.voice.clone(), o.work.choir.clone()];
            if let Some(d) = lock(&self.due).as_mut() {
                // Mentre si canta la seconda voce: la linea al posto dell'originale, e quello che c'è già
                let (kind, line) = o.second_line();
                let k = format!("{}|{}|{kind}|{}", o.song.id, o.song.transpose, if o.song.guide { "" } else { &o.work.tuned.0 });
                if d.0 != k {
                    *d = (k, line.map(|l| Arc::new(whistle(&l, &o.base))));
                }
                t[1] = d.1.clone();
                t[3] = o.work.due.solo.clone();
            }
            self.audio.load(Deck { t, ..Default::default() });
            let m = &o.song.mix;
            for (i, g) in [(0, m.base_db), (2, m.voice_db), (3, m.choir_db)] {
                self.audio.gain(i, if g <= -40. { 0. } else { undb(g) });
            }
        }
    }
    /// Tutto quello che serve all'interfaccia per disegnare la canzone.
    pub fn view(&self) -> Res<Value> {
        let o = self.snapshot()?;
        let s = &o.song;
        let k = moved(s.key, s.transpose);
        let cols = 1600;
        let w = &o.work;
        // In un duetto può esserci già l'altra voce, ma non quella di chi sta per cantare
        let ready = !w.tuned.0.is_empty();
        let fit = lock(&self.set).range.filter(|_| s.guide).and_then(|r| melody::fit(&melody::notes(&lifted(&o.melody, -s.transpose)), r));
        Ok(json!({
            "fit": fit,
            "song": s, "keyName": k.name(), "origKey": s.key.name(),
            "melody": round(&o.melody), "guideNotes": melody::notes(&o.melody), "lines": o.lines.iter().map(melody::notes).collect::<Vec<_>>(), "phrases": melody::phrases(&o.melody, 0.35),
            "chords": o.chords.as_ref().map(|c| chords::moved(c, s.transpose)),
            "refrain": lyrics::refrains(&s.lyrics),
            "duo": s.duet.as_ref().map(|_| json!({ "sung": round(&sieve(&o.other.sung, &o.turns(s.duet.as_ref().map(|d| 1 - d.now.min(1))))), "has": [o.duo[0].is_some(), o.duo[1].is_some()] })),
            "peaks": peaks(&o.base.mono(), cols),
            // Solo mentre si canta la seconda voce: la linea da seguire e quello che c'è già
            "second": lock(&self.due).is_some().then(|| {
                let (kind, line) = o.second_line();
                json!({ "kind": kind, "notes": line.as_ref().map(melody::notes).unwrap_or_default(), "curve": line.as_ref().map(round).unwrap_or_default(), "sung": w.due.solo.is_some().then(|| round(&w.due.sung)) })
            }),
            "guidePeaks": o.guide.as_ref().map(|g| peaks(&g.mono(), cols)),
            "voice": ready.then(|| json!({ "peaks": peaks(&w.tuned.1, cols), "curve": round(&w.curve.1), "sung": round(&w.sung), "notes": w.notes })),
        }))
    }

    // ───────────────────────────── registrazione ─────────────────────────────

    /// Prepara cuffia e, se serve, microfono. `live`: si sta per registrare.
    fn wake(&self, mic: bool, live: bool) -> Res<()> {
        if mic {
            let s = lock(&self.set).clone();
            self.audio.input(Some(&s.mic), s.speed(true))?;
        }
        self.route(live)
    }
    /// La strada veloce ha una scorta di pochi millesimi: si usa solo quando chi canta si sta ascoltando.
    /// In tutti gli altri casi la scorta è abbondante, così una lavorazione non fa gracchiare la cuffia.
    fn route(&self, live: bool) -> Res<()> {
        if self.audio.recording() && !live {
            return Ok(());
        }
        let s = lock(&self.set).clone();
        self.audio.output(&s.out, s.speed(live || (self.audio.returning() && !self.heavy.load(Relaxed))))?;
        Ok(())
    }
    /// Un passaggio che impegna a fondo la scheda video, dentro un ritocco che per il resto è leggero.
    fn hard<T>(&self, f: impl FnOnce() -> T) -> T {
        if self.heavy.load(Relaxed) {
            return f();
        }
        self.strain(true);
        let r = f();
        self.strain(false);
        r
    }
    /// All'inizio e alla fine di una lavorazione pesante.
    fn strain(&self, on: bool) {
        self.heavy.store(on, Relaxed);
        self.audio.quiet(on);
        if !self.audio.ways()[0].is_empty() {
            let _ = self.route(false);
        }
    }
    fn rec_stop(self: &Arc<Self>) -> Res<Value> {
        let mode = lock(&self.rec).take().ok_or("Nessuna registrazione in corso.")?;
        let t = self.audio.stop_record();
        let film = lock(&self.tape).take().and_then(|t| { let p = t.path.clone(); t.end().unwrap_or(false).then_some(p) });
        self.load_deck();
        let t = t?;
        if let Some(name) = mode.strip_prefix("voce:") {
            let secs = self.voice.add(name, &t.voice)?;
            return Ok(json!({ "secs": secs }));
        }
        let lag = lock(&self.set).lag() as f64 / 1000.;
        if let Some(x) = mode.strip_prefix("frase:") {
            let v: Vec<f64> = x.split(':').filter_map(|x| x.parse().ok()).collect();
            let [id, from, to] = v[..] else { return Err("Registrazione persa.".into()) };
            return self.job("ritocco", move |me, p| me.patch(id as u32, from, to, t, film, lag, p));
        }
        if let Some(from) = mode.strip_prefix("seconda:").and_then(|x| x.parse().ok()) {
            return self.job("seconda", move |me, p| me.second_add(from, t, lag, p));
        }
        let o = self.snapshot()?;
        let id = o.song.takes.iter().map(|t| t.id).max().unwrap_or(0) + 1;
        let at = t.at - lag;
        // Volume pieno: 16 bit bastano anche se il microfono era basso
        let mut x = t.voice;
        let pk = x.iter().fold(0f32, |m, v| m.max(v.abs()));
        x.iter_mut().for_each(|v| *v *= 0.9 / pk.max(1e-4));
        let len = x.len() as f64 / SR as f64;
        // La ripresa si salva subito, prima di qualsiasi elaborazione
        codec::keep(&self.lib().take_path(&o.song.id, id)?, &Stereo::from_mono(&x))?;
        let shots = self.develop(&o.song, film, id, (at.max(0.), at + len));
        self.edit(|o| {
            let part = o.song.duet.as_ref().map(|d| d.now);
            o.song.takes.push(Take { id, name: format!("Ripresa {id}"), singer: mode.strip_prefix("canzone:").unwrap_or_default().chars().take(40).collect(), when: project::now(), at, len, transpose: o.song.transpose, clipped: t.clipped, part, shots, ..Default::default() });
            o.song.choose(id);
            Ok(())
        })?;
        let glitch = t.glitch;
        self.job("ripresa", move |me, p| me.finish(true, p).map(|mut v| { v["glitch"] = json!(glitch); v }))
    }
    /// Mette al suo posto il filmato appena girato. Senza immagini la ripresa vale lo stesso.
    fn develop(&self, s: &Song, film: Option<PathBuf>, id: u32, (from, to): (f64, f64)) -> Vec<Shot> {
        let Some(f) = film else { return vec![] };
        let ok = self.lib().cam_path(&s.id, id).is_ok_and(|p| std::fs::rename(&f, p).is_ok());
        if ok { vec![Shot { file: id, from, to }] } else { vec![] }
    }
    /// Mette la frase ricantata al posto della vecchia. La ripresa di partenza resta com'era.
    #[allow(clippy::too_many_arguments)]
    fn patch(&self, id: u32, from: f64, to: f64, new: audio::Take, film: Option<PathBuf>, lag: f64, p: Prog) -> Res<Value> {
        let o = self.snapshot()?;
        let old = o.song.takes.iter().find(|t| t.id == id).cloned().ok_or("Ripresa non trovata.")?;
        p(0.01, "Metto la frase al suo posto")?;
        let n = o.base.len();
        let put = |at: f64| placed(&new.voice, at, n);
        let (a, z) = ((from.max(0.) * SR as f64) as usize, ((to * SR as f64) as usize).min(n));
        let only = |c: &Curve| within(c, from, to);
        let mut at = new.at - lag - if o.song.guide { 0. } else { old.nudge as f64 / 1000. };
        let mut y = put(at);
        let c = only(&pitch::detect(&y)?);
        if c.midi.iter().filter(|m| **m > 0.).count() < 8 {
            return Err("Nella frase non sento una voce: la ripresa è rimasta com'era. Riprova.".into());
        }
        if o.song.guide {
            let d = score::delay(&c, &only(&o.melody));
            if (0.02..=0.25).contains(&d.abs()) {
                at -= d;
                y = put(at);
            }
        }
        let mut x = self.aligned(&o.song, &old, n)?;
        // Il volume del microfono può essere cambiato: la frase si porta al livello di quella che sostituisce,
        // o della ripresa intera se lì non si era cantato
        let loud = |x: &[f32]| fx::loudness(&Stereo::from_mono(x));
        let (all, was, l1) = (loud(&x), loud(&x[a..z]), loud(&y[a..z]));
        let l0 = if was > all - 9. { was } else { all };
        let g = undb((l0 - l1).clamp(-18., 18.));
        graft(&mut x, &y, a, z, g);
        let pk = x.iter().fold(0f32, |m, v| m.max(v.abs()));
        if pk > 0.98 {
            x.iter_mut().for_each(|v| *v *= 0.98 / pk);
        }
        // Una ripresa può coprire solo una parte del brano: fuori da lì non si giudica
        let s0 = old.at - old.nudge as f64 / 1000.;
        let (i, j) = ((s0.min(from).max(0.) * SR as f64) as usize, (((s0 + old.len).max(to) * SR as f64) as usize).min(n));
        let id = o.song.takes.iter().map(|t| t.id).max().unwrap_or(0) + 1;
        codec::keep(&self.lib().take_path(&o.song.id, id)?, &Stereo::from_mono(&x[i..j]))?;
        let again = old.name.ends_with(project::PATCHED);
        let name = if again { old.name.clone() } else { format!("{}{}", old.name, project::PATCHED) };
        // Il labiale della frase nuova prende il posto di quello vecchio
        let mut shots = old.shots.clone();
        let mine = self.develop(&o.song, film, id, (from, to));
        if !mine.is_empty() {
            shots = project::cut(&shots, from, to);
            shots.extend(mine);
        }
        self.edit(|o| {
            let notes = old.notes.iter().filter(|e| { let m = 0.5 * (e.start + e.end); m < from || m >= to }).cloned().collect();
            o.song.takes.push(Take { id, name, when: project::now(), at: i as f64 / SR as f64, len: (j - i) as f64 / SR as f64, transpose: o.song.transpose, clipped: old.clipped || new.clipped, notes, singer: old.singer.clone(), part: old.part, shots, ..Default::default() });
            o.song.choose(id);
            Ok(())
        })?;
        self.finish(false, &part(p, 0.1, 1.))?;
        // Il voto della frase prima e dopo: pesa ogni pezzo di melodia per quanto ne cade nel tratto
        let vote = |s: &Option<score::Score>| {
            let (mut v, mut d) = (0., 0.);
            for p in s.iter().flat_map(|s| &s.phrases) {
                let l = (p.end.min(to) - p.start.max(from)).max(0.);
                v += l * p.score as f64;
                d += l;
            }
            (d > 0.3).then(|| (v / d).round())
        };
        let now = self.snapshot()?.song.takes.iter().find(|t| t.id == id).and_then(|t| t.score.clone());
        Ok(json!({ "take": id, "prev": old.id, "again": again, "from": from, "to": to, "before": vote(&old.score), "after": vote(&now) }))
    }

    // ───────────────────────────── controcanto cantato ─────────────────────────────

    /// Aggiunge al controcanto quello che si è appena cantato. Fuori da quel tratto resta com'era.
    fn second_add(&self, from: f64, new: audio::Take, lag: f64, p: Prog) -> Res<Value> {
        let o = self.snapshot()?;
        let s = &o.song;
        p(0.01, "Ascolto il controcanto")?;
        let n = o.base.len();
        let mut at = new.at - lag;
        let from = from.max(at).max(0.);
        let to = (at + new.voice.len() as f64 / SR as f64).min(n as f64 / SR as f64);
        let mut y = placed(&new.voice, at, n);
        let mut c = within(&pitch::detect(&y)?, from, to);
        if c.midi.iter().filter(|m| **m > 0.).count() < 8 {
            return Err("Non ho sentito una voce: il controcanto è rimasto com'era. Controlla il microfono e riprova.".into());
        }
        let (kind, line) = o.second_line();
        let line = line.map(|l| within(&l, from, to));
        if let Some(l) = &line {
            let d = score::delay(&c, l);
            if (0.02..=0.25).contains(&d.abs()) {
                at -= d;
                y = placed(&new.voice, at, n);
                let k = (d / pitch::STEP).round() as i64;
                c = Curve { midi: (0..c.midi.len() as i64).map(|i| usize::try_from(i + k).ok().and_then(|i| c.midi.get(i)).copied().unwrap_or(0.)).collect() };
            }
        }
        let (a, z) = ((from * SR as f64) as usize, ((to * SR as f64) as usize).min(n));
        let f = self.lib().second_path(&s.id)?;
        let mut x = vec![0f32; n];
        let loud = |x: &[f32]| fx::loudness(&Stereo::from_mono(x));
        let pk = y[a..z].iter().fold(0f32, |m, v| m.max(v.abs())).max(1e-4);
        let mut g = 0.7 / pk;
        if s.second.is_some() {
            x = project::read(&f)?.l;
            x.resize(n, 0.);
            // Stesso volume di quello che c'è già, anche se il microfono è cambiato
            let (l0, l1) = (loud(&x), loud(&y[a..z]));
            if l0 > -60. && l1 > -60. {
                g = undb((l0 - l1).clamp(-18., 18.)).min(0.98 / pk);
            }
        }
        graft(&mut x, &y, a, z, g);
        let prev = f.with_extension("prima.flac");
        if s.second.is_some() {
            std::fs::rename(&f, &prev).ctx("Il controcanto non si salva")?;
        }
        if let Err(e) = codec::keep(&f, &Stereo::from_mono(&x)) {
            let _ = std::fs::rename(&prev, &f);
            return Err(e);
        }
        let old = s.second.clone();
        let mut spans: Vec<[f64; 2]> = old.iter().flat_map(|k| &k.spans).flat_map(|k| [[k[0], k[1].min(from)], [k[0].max(to), k[1]]]).filter(|k| k[1] - k[0] > 0.1).chain([[from, to]]).collect();
        spans.sort_by(|a, b| a[0].total_cmp(&b[0]));
        spans.dedup_by(|b, a| b[0] - a[1] < 0.15 && { a[1] = a[1].max(b[1]); true });
        self.edit(|o| {
            let rev = old.as_ref().map_or(0, |k| k.rev).max(project::now()) + 1;
            o.song.second = Some(Second { rev, spans, transpose: o.song.transpose, amount: old.as_ref().map_or(0.7, |k| k.amount) });
            o.song.second_prev = old;
            o.song.second_undo = true;
            if !o.song.choirs.iter().any(|c| c.kind == "tua") {
                // La stessa linea fatta dal programma adesso è di troppo
                o.song.choirs.iter_mut().filter(|c| c.kind == kind).for_each(|c| c.on = false);
                o.song.choirs.push(Choir { kind: "tua".into(), on: true, gain: 0.6, pan: -0.3 });
            }
            Ok(())
        })?;
        self.render(&part(p, 0.3, 1.))?;
        let vote = line.map(|l| score::score(&c, &l, (from, to))).filter(|v| v.phrases.iter().any(|p| p.score > 0)).map(|v| v.total);
        Ok(json!({ "score": vote, "from": from, "to": to, "clipped": new.clipped }))
    }
    /// Annulla l'ultima registrazione del controcanto, o lo cancella tutto.
    fn second_drop(&self, all: bool, p: Prog) -> Res<Value> {
        let o = self.snapshot()?;
        let f = self.lib().second_path(&o.song.id)?;
        let prev = f.with_extension("prima.flac");
        self.audio.pause();
        if !all && !o.song.second_undo {
            return Err("Non c'è niente da annullare.".into());
        }
        let back = if all { None } else { o.song.second_prev.clone() };
        let kind = o.second_line().0;
        if back.is_some() {
            std::fs::rename(&prev, &f).ctx("La versione di prima non c'è più")?;
        }
        self.edit(|o| {
            if back.is_none() {
                // Torna la linea fatta dal programma, che il mio controcanto aveva sostituito
                o.song.choirs.retain(|c| c.kind != "tua");
                o.song.choirs.iter_mut().filter(|c| c.kind == kind && kind.starts_with("midi")).for_each(|c| c.on = true);
            }
            (o.song.second, o.song.second_prev, o.song.second_undo) = (back.clone(), None, false);
            Ok(())
        })?;
        if back.is_none() {
            for f in [f.clone(), prev, f.with_extension("lavorata.flac"), f.with_extension("lavorata.txt")] {
                let _ = std::fs::remove_file(f);
            }
        }
        self.render(p)?;
        Ok(json!({}))
    }
    /// Pulisce e intona il controcanto. Restituisce la voce pronta per i cori.
    fn second_work(&self, o: &Open, d: &mut Due, p: Prog) -> Res<Buf> {
        let s = &o.song;
        let e = s.second.as_ref().ok_or("Non c'è il controcanto.")?;
        let (m, n) = (&s.mix, o.base.len());
        let f = self.lib().second_path(&s.id)?;
        let file = f.with_extension("lavorata.flac");
        let k = format!("{}|{}|{}|{}|{}|{}", s.id, e.rev, m.denoise, how(m), s.timbre.model, if s.timbre.model.is_empty() { 0. } else { s.timbre.amount });
        if d.clean.0 != k {
            p(0., "Preparo il controcanto")?;
            let kept = std::fs::read_to_string(file.with_extension("txt")).is_ok_and(|x| x == k).then(|| project::read(&file).ok()).flatten();
            let y = match kept {
                Some(mut y) => { y.resize(n); y.l }
                None => {
                    let mut x = project::read(&f)?.l;
                    x.resize(n, 0.);
                    let mut y = self.clean(x, m, &part(p, 0., 0.6))?;
                    if !s.timbre.model.is_empty() {
                        y = self.hard(|| self.voice.convert(&s.timbre.model, &y, s.timbre.amount, &part(p, 0.6, 0.9)))?;
                    }
                    let _ = std::fs::remove_file(file.with_extension("txt"));
                    if codec::keep(&file, &Stereo::from_mono(&y)).is_ok() {
                        let _ = std::fs::write(file.with_extension("txt"), &k);
                    }
                    y
                }
            };
            d.curve = Arc::new(pitch::detect(&y)?);
            d.clean = (k, Arc::new(y));
        }
        let c = &d.curve;
        let (_, line) = o.second_line();
        let up = (s.transpose - e.transpose) as f32;
        let mut notes: Vec<Note> = melody::notes(c).into_iter().map(|n| Note { midi: n.midi + up, ..n }).collect();
        tune::targets(&mut notes, line.as_ref(), &moved(s.key, s.transpose), if line.is_some() { tune::Follow::Melodia } else { tune::Follow::Scala });
        notes.iter_mut().for_each(|n| n.midi -= up);
        let t = Tune { on: e.amount > 0.01, amount: e.amount, ..s.tune.clone() };
        let sh = if t.on { tune::shifts(c, &notes, &t) } else { vec![up; c.midi.len()] };
        d.sung = Arc::new(Curve { midi: c.midi.iter().zip(&sh).map(|(m, d)| if *m > 0. { m + d } else { 0. }).collect() });
        let mut y = if t.on || up != 0. { tune::shift(&d.clean.1, c, &sh, 1.) } else { d.clean.1.to_vec() };
        // Tra una frase e l'altra silenzio: due microfoni aperti insieme raddoppiano il fruscio
        let near = (0.3 / pitch::STEP) as usize;
        let mut open = vec![false; c.midi.len() + 1];
        for i in (0..c.midi.len()).filter(|i| c.midi[*i] > 0.) {
            let b = (i + near).min(open.len());
            open[i.saturating_sub(near)..b].fill(true);
        }
        let (hop, mut g) = (pitch::STEP * SR as f64, 0f32);
        for (i, v) in y.iter_mut().enumerate() {
            let on = open.get((i as f64 / hop) as usize).copied().unwrap_or(false);
            g += (if on { 1. } else { 0. } - g) * 0.0015;
            *v *= g;
        }
        Ok(Arc::new(y))
    }
    /// Toglie eco della stanza e fruscio.
    fn clean(&self, mut x: Vec<f32>, m: &Mix, p: Prog) -> Res<Vec<f32>> {
        if m.dereverb > 0.01 {
            x = echo::dry(&x, m.dereverb, &part(p, 0., 0.3))?;
        }
        if m.denoise > 0.01 {
            x = denoise::clean(&x, 4. + 30. * m.denoise, &part(p, 0.3, 1.))?;
        }
        Ok(x)
    }
    /// Cancella dal disco una ripresa che non è quella attiva.
    fn forget(&self, id: u32) -> Res<()> {
        let o = self.snapshot()?;
        if o.song.active == id || !o.song.takes.iter().any(|t| t.id == id) {
            return Ok(());
        }
        let f = self.lib().take_path(&o.song.id, id)?;
        self.edit(|o| { o.song.drop_take(id); Ok(()) })?;
        self.lib().sweep(&self.snapshot()?.song);
        for f in [f.clone(), f.with_extension("lavorata.flac"), f.with_extension("lavorata.txt")] {
            let _ = std::fs::remove_file(f);
        }
        Ok(())
    }
    /// Voce della ripresa, lunga quanto il brano e in sincrono con la base.
    fn aligned(&self, song: &Song, t: &Take, n: usize) -> Res<Vec<f32>> {
        let x = project::read(&self.lib().take_path(&song.id, t.id)?)?.l;
        let at = ((t.at - t.nudge as f64 / 1000.) * SR as f64).round() as i64;
        Ok((0..n as i64).map(|i| usize::try_from(i - at).ok().and_then(|k| x.get(k)).copied().unwrap_or(0.)).collect())
    }
    /// Analizza la ripresa attiva, la valuta e la lavora. `auto`: sceglie anche le regolazioni.
    fn finish(&self, auto: bool, p: Prog) -> Res<Value> {
        let o = self.snapshot()?;
        let id = o.song.active;
        let mut t = o.song.takes.iter().find(|t| t.id == id).cloned().ok_or("Nessuna ripresa da lavorare.")?;
        p(0.01, "Ascolto la ripresa")?;
        let mut x = self.aligned(&o.song, &t, o.base.len())?;
        let mut c = pitch::detect(&x)?;
        if !c.midi.iter().any(|m| *m > 0.) {
            return Err("Nella ripresa non sento una voce: controlla il microfono e riprova.".into());
        }
        // La melodia di riferimento è quella nella tonalità in cui si è cantato, e in un duetto solo la propria parte
        let g = sieve(&lifted(&o.melody, t.transpose - o.song.transpose), &o.turns(t.part));
        let mut nudged = 0.;
        if o.song.guide {
            if auto {
                let d = score::delay(&c, &g);
                if (0.02..=0.25).contains(&d.abs()) {
                    // Si sposta solo se così la voce segue davvero meglio la melodia
                    let vote = |c: &Curve, nudge: f32| { let a = t.at - nudge as f64 / 1000.; score::score(c, &g, (a, a + t.len)).total };
                    let (old, was) = (t.nudge, vote(&c, t.nudge));
                    let new = old + (d * 1000.).round() as f32;
                    t.nudge = new;
                    let y = self.aligned(&o.song, &t, o.base.len())?;
                    let k = pitch::detect(&y)?;
                    if vote(&k, new) > was {
                        nudged = new - old;
                        (x, c) = (y, k);
                    } else {
                        t.nudge = old;
                    }
                }
            }
            let from = t.at - t.nudge as f64 / 1000.;
            t.score = Some(score::score(&c, &g, (from, from + t.len)));
        }
        let a = &o.song.auto;
        let mix = (auto && (a.denoise || a.dereverb || a.shape)).then(|| {
            let mut m = o.song.mix.clone();
            let g = o.sung().map(|g| g.mono());
            // Si tocca solo quello che è stato lasciato all'IA: il resto l'ha deciso chi canta
            let n = fx::auto(&x, g.as_deref());
            if a.denoise {
                m.denoise = n.denoise;
            }
            if a.dereverb {
                m.dereverb = n.dereverb;
            }
            if a.shape {
                (m.tone, m.level, m.comp, m.deess, m.air) = (n.tone, n.level, n.comp, n.deess, n.air);
            }
            m
        });
        self.edit(|o| {
            if let Some(k) = o.song.takes.iter_mut().find(|k| k.id == id) {
                k.nudge = t.nudge;
                k.score = t.score.clone();
            }
            if let Some(m) = mix {
                o.song.mix = m;
            }
            Ok(())
        })?;
        if t.score.is_some() {
            let s = self.snapshot()?.song;
            self.diary(|d| note_down(d, &s, id))?;
        }
        self.render(&part(p, 0.08, 1.))?;
        Ok(json!({ "nudged": nudged, "take": id }))
    }

    /// Lavora la ripresa attiva, e in un duetto anche quella dell'altro; poi le mette insieme.
    pub fn render(&self, p: Prog) -> Res<()> {
        let o = self.snapshot()?;
        let s = &o.song;
        let (mut mine, mut other) = (o.work.clone(), o.other.clone());
        // Quando il turno passa all'altro i due lavori si scambiano, e non c'è niente da rifare
        if s.active != 0 && other.raw.0.starts_with(&format!("{}|{}|", s.id, s.active)) {
            std::mem::swap(&mut mine, &mut other);
        }
        let Some(d) = &s.duet else {
            mine = self.craft(&o, mine, p)?;
            return self.put_work(s, |q| (q.work, q.other, q.duo) = (mine, Work::default(), [None, None]));
        };
        let me = d.now as usize % 2;
        mine = self.craft(&o, mine, &part(p, 0., 0.55))?;
        let q = Open { song: Song { active: d.takes[1 - me], ..s.clone() }, ..o.clone() };
        other = self.craft(&q, other, &part(p, 0.55, 0.98))?;
        let mut duo = [None, None];
        let (mut voice, mut choir) = (Stereo::zeros(o.base.len()), Stereo::zeros(o.base.len()));
        let mut some = false;
        for (i, w) in [(me, &mine), (1 - me, &other)] {
            let Some(v) = &w.solo else { continue };
            // Ognuno al suo posto sul palco
            let a = (d.pan[i].clamp(-1., 1.) + 1.) * std::f32::consts::FRAC_PI_4;
            let g = if d.db[i] <= -40. { 0. } else { undb(d.db[i]) };
            let y = Stereo::new(v.l.iter().map(|x| x * g * a.cos() * 1.414).collect(), v.r.iter().map(|x| x * g * a.sin() * 1.414).collect());
            voice.add(&y, 1.);
            duo[i] = Some(Arc::new(y));
            if let Some(c) = &w.chorus {
                choir.add(c, g);
                some = true;
            }
        }
        if duo.iter().any(|d| d.is_some()) {
            mine.voice = Some(Arc::new(voice));
            mine.choir = some.then(|| Arc::new(choir));
        }
        self.put_work(s, |q| (q.work, q.other, q.duo) = (mine, other, duo))?;
        p(1., "Pronto")
    }
    fn put_work(&self, s: &Song, f: impl FnOnce(&mut Open)) -> Res<()> {
        {
            let mut l = lock(&self.open);
            match l.as_mut() {
                Some(q) if q.song.id == s.id && q.song.active == s.active => f(q),
                _ => return Err(STOP.into()),
            }
        }
        self.load_deck();
        Ok(())
    }
    /// Lavora la ripresa `o.song.active`, ripetendo solo i passaggi le cui regolazioni sono cambiate.
    fn craft(&self, o: &Open, mut w: Work, p: Prog) -> Res<Work> {
        let mut s = o.song.clone();
        let Some(t) = s.takes.iter().find(|t| t.id == s.active).cloned() else { return Ok(Work::default()) };
        let t = &t;
        if let (Some(d), Some(part)) = (&s.duet, t.part) {
            // Il modello della voce è di uno solo, e il controcanto cantato lo segue il primo
            if d.model != part {
                s.timbre.model.clear();
            }
            if part != 0 {
                s.second = None;
            }
        }
        let s = &s;
        let turns = o.turns(t.part);
        let id = {
            // I volumi si regolano ascoltando: non cambiano il lavoro
            let m = Mix { voice_db: 0., base_db: 0., choir_db: 0., loud: 0., ..s.mix.clone() };
            let mut k = Take { score: None, name: String::new(), ..t.clone() };
            k.shots.clear();
            json!([s.id, k, m, s.tune, s.choirs, s.timbre, s.second, s.second_line, s.refrain, s.refrain.is_some().then(|| lyrics::spans(&s.lyrics, &lyrics::refrains(&s.lyrics))), turns, s.key, s.transpose, s.bpm]).to_string()
        };
        if w.key == id && w.solo.is_some() {
            (w.voice, w.choir) = (w.solo.clone(), w.chorus.clone());
            return Ok(w);
        }
        let n = o.base.len();
        let m = &s.mix;
        let k = format!("{}|{}|{}|{}", s.id, t.id, t.at, t.nudge);
        if w.raw.0 != k {
            w = Work { raw: (k.clone(), Arc::new(self.aligned(s, t, n)?)), due: w.due, ..Default::default() };
        }
        let k = format!("{k}|{}|{}", m.denoise, how(m));
        let kt = if s.timbre.model.is_empty() { k.clone() } else { format!("{k}|{}|{}", s.timbre.model, s.timbre.amount) };
        // Pulizia e timbro sono i passaggi lenti: il loro risultato resta su disco tra un avvio e l'altro
        let file = self.lib().take_path(&s.id, t.id)?.with_extension("lavorata.flac");
        if w.timbre.0 != kt && std::fs::read_to_string(file.with_extension("txt")).is_ok_and(|x| x == kt) {
            if let Ok(mut y) = project::read(&file) {
                y.resize(n);
                w.timbre = (kt.clone(), Arc::new(y.l));
            }
        }
        if w.timbre.0 != kt {
            if w.clean.0 != k {
                w.clean = (k.clone(), Arc::new(self.clean(w.raw.1.to_vec(), m, &part(p, 0., 0.45))?));
            }
            let y = if s.timbre.model.is_empty() { w.clean.1.clone() } else { Arc::new(self.hard(|| self.voice.convert(&s.timbre.model, &w.clean.1, s.timbre.amount, &part(p, 0.45, 0.8)))?) };
            let _ = std::fs::remove_file(file.with_extension("txt"));
            if codec::keep(&file, &Stereo::from_mono(&y)).is_ok() {
                let _ = std::fs::write(file.with_extension("txt"), &kt);
            }
            w.timbre = (kt.clone(), y);
        }
        let k = kt;
        let x = w.timbre.1.clone();
        if w.curve.0 != k {
            p(0.8, "Cerco le note")?;
            w.curve = (k.clone(), Arc::new(pitch::detect(&x)?));
        }
        let c = w.curve.1.clone();
        // Note, con le modifiche fatte a mano. Una ripresa in un'altra tonalità segue la base attuale
        let key = moved(s.key, s.transpose);
        let mut notes = melody::notes(&c);
        for e in &t.notes {
            let mid = 0.5 * (e.start + e.end);
            if let Some(n) = notes.iter_mut().find(|n| n.start <= mid && mid < n.end) {
                n.to = e.to;
                n.edited = true;
            }
        }
        let mut f = s.tune.follow;
        if !s.guide && f == tune::Follow::Melodia {
            f = tune::Follow::Scala;
        }
        let up = (s.transpose - t.transpose) as f32;
        if up != 0. {
            // Prima si sposta tutto nella nuova tonalità, poi si corregge
            let mut q: Vec<Note> = notes.iter().map(|n| Note { midi: n.midi + up, ..n.clone() }).collect();
            tune::targets(&mut q, s.guide.then_some(&*o.melody), &key, f);
            notes.iter_mut().zip(q).filter(|(n, _)| !n.edited).for_each(|(n, q)| n.to = q.to);
        } else {
            tune::targets(&mut notes, s.guide.then_some(&*o.melody), &key, f);
        }
        let k = format!("{k}|{}|{:?}|{up}|{}", serde_json::to_string(&s.tune).unwrap_or_default(), key, notes.iter().map(|n| format!("{:.2}", n.to)).collect::<String>());
        if w.tuned.0 != k {
            p(0.83, "Metto a posto l'intonazione")?;
            let sh = if s.tune.on { tune::shifts(&c, &notes, &s.tune) } else { vec![up; c.midi.len()] };
            w.sung = Arc::new(Curve { midi: c.midi.iter().zip(&sh).map(|(m, d)| if *m > 0. { m + d } else { 0. }).collect() });
            w.tuned = (k.clone(), if s.tune.on || up != 0. { Arc::new(tune::shift(&x, &c, &sh, 1.)) } else { x });
        }
        w.notes = notes;
        w.parts.remove("tua");
        w.due.solo = None;
        if s.second.is_some() {
            // La linea può venire dalle note appena corrette
            let q = Open { song: s.clone(), work: Work { notes: w.notes.clone(), ..Default::default() }, ..o.clone() };
            let y = self.second_work(&q, &mut w.due, &part(p, 0.84, 0.86))?;
            w.parts.insert("tua".into(), (k.clone(), y));
        }
        // In un duetto da qui in poi si sente solo la propria parte
        let lead = turns.as_ref().map_or_else(|| w.tuned.1.clone(), |t| Arc::new(only(&w.tuned.1, t)));
        let on: Vec<&Choir> = s.choirs.iter().filter(|c| c.on).collect();
        let sung: Vec<Note> = w.notes.iter().map(|n| Note { midi: n.to, ..n.clone() }).collect();
        for (i, ch) in on.iter().enumerate() {
            p(0.86 + 0.06 * i as f32 / on.len() as f32, "Aggiungo i cori")?;
            if ch.kind != "tua" && w.parts.get(&ch.kind).is_none_or(|x| x.0 != k) {
                let y = match ch.kind.strip_prefix("midi").and_then(|v| v.parse::<usize>().ok()) {
                    Some(v) => match o.lines.get(v.wrapping_sub(1)) {
                        Some(l) => tune::written(&w.tuned.1, &w.sung, &sung, l, tune::octave(&sung, if s.guide { &o.melody } else { l }), &ch.kind),
                        None => continue,
                    },
                    None => tune::harmony(&w.tuned.1, &w.sung, &sung, &key, &ch.kind),
                };
                w.parts.insert(ch.kind.clone(), (k.clone(), Arc::new(y)));
            }
        }
        p(0.93, "Rifinisco il suono")?;
        let gm = o.sung().map(|g| g.mono());
        let spans = lyrics::spans(&s.lyrics, &lyrics::refrains(&s.lyrics));
        let mut v = fx::voice(&lead, m, s.refrain.as_ref().map(|l| (l, spans.as_slice())), gm.as_deref(), s.bpm);
        let g = fx::voice_gain(&o.base, o.sung(), &v);
        v.gain(g);
        p(0.97, "Rifinisco il suono")?;
        let v = Arc::new(v);
        (w.voice, w.solo) = (Some(v.clone()), Some(v));
        w.due.solo = w.parts.get("tua").map(|x| {
            let (gain, pan) = s.choirs.iter().find(|c| c.kind == "tua").map_or((0.6, 0.), |c| (c.gain, c.pan));
            let mut y = fx::choir(&[(x.1.to_vec(), gain, pan)], n);
            y.gain(g);
            Arc::new(y)
        });
        w.choir = (!on.is_empty()).then(|| {
            let parts: Vec<(Vec<f32>, f32, f32)> = on.iter().filter_map(|c| w.parts.get(&c.kind).map(|x| (turns.as_ref().filter(|_| c.kind != "tua").map_or_else(|| x.1.to_vec(), |t| only(&x.1, t)), c.gain, c.pan))).collect();
            let mut y = fx::choir(&parts, n);
            y.gain(g);
            Arc::new(y)
        });
        w.chorus = w.choir.clone();
        w.key = id;
        p(1., "Pronto")?;
        Ok(w)
    }

    /// Unisce le frasi migliori di tutte le riprese.
    fn comp(&self, p: Prog) -> Res<Value> {
        let o = self.snapshot()?;
        let ts: Vec<Take> = o.song.takes.iter().filter(|t| t.score.is_some() && t.transpose == o.song.transpose && t.name != project::BEST && o.song.duet.as_ref().is_none_or(|d| t.part == Some(d.now))).cloned().collect();
        if ts.len() < 2 {
            return Err("Servono almeno due riprese della stessa canzone, con la voce originale e nella stessa tonalità.".into());
        }
        let sc: Vec<_> = ts.iter().filter_map(|t| t.score.clone()).collect();
        let b = score::best(&sc);
        let n = o.base.len();
        let mut y = vec![0f32; n];
        let used: std::collections::BTreeSet<usize> = b.iter().map(|x| x.2).collect();
        // Il volume delle riprese può essere diverso: si allinea al primo
        let mut level = None;
        for (i, k) in used.iter().enumerate() {
            p(0.2 * i as f32 / used.len() as f32, "Scelgo le frasi migliori")?;
            let x = self.aligned(&o.song, &ts[*k], n)?;
            let l = fx::loudness(&Stereo::from_mono(&x));
            let g = undb((*level.get_or_insert(l) - l).clamp(-9., 9.));
            for (q, (s, e, _)) in b.iter().enumerate().filter(|x| x.1 .2 == *k) {
                // I tagli cadono a metà delle pause
                let from = if q == 0 { 0. } else { 0.5 * (b[q - 1].1 + s) };
                let to = if q + 1 == b.len() { n as f64 / SR as f64 } else { 0.5 * (e + b[q + 1].0) };
                let (a, z, f) = ((from * SR as f64) as i64, (to * SR as f64) as i64, SR as i64 / 60);
                for j in (a - f).max(0)..(z + f).min(n as i64) {
                    let up = ((j - a + f) as f32 / (2 * f) as f32).clamp(0., 1.);
                    let dn = ((z + f - j) as f32 / (2 * f) as f32).clamp(0., 1.);
                    let h = if q == 0 { 1. } else { up } * if q + 1 == b.len() { 1. } else { dn };
                    y[j as usize] += x[j as usize] * g * h;
                }
            }
        }
        let id = o.song.takes.iter().map(|t| t.id).max().unwrap_or(0) + 1;
        let pk = y.iter().fold(0f32, |m, v| m.max(v.abs()));
        y.iter_mut().for_each(|v| *v *= 0.9 / pk.max(1e-4));
        codec::keep(&self.lib().take_path(&o.song.id, id)?, &Stereo::from_mono(&y))?;
        let from: Vec<String> = b.iter().map(|x| ts[x.2].name.clone()).collect();
        // Anche le immagini seguono le frasi scelte
        let shots: Vec<Shot> = b.iter().enumerate().flat_map(|(q, (s, e, k))| {
            let a = if q == 0 { 0. } else { 0.5 * (b[q - 1].1 + s) };
            let z = if q + 1 == b.len() { n as f64 / SR as f64 } else { 0.5 * (e + b[q + 1].0) };
            ts[*k].shots.iter().map(move |x| Shot { from: x.from.max(a), to: x.to.min(z), ..x.clone() }).filter(|x| x.to > x.from).collect::<Vec<_>>()
        }).collect();
        self.edit(|o| {
            o.song.takes.push(Take { id, name: project::BEST.into(), when: project::now(), len: n as f64 / SR as f64, transpose: o.song.transpose, part: o.song.duet.as_ref().map(|d| d.now), shots, ..Default::default() });
            o.song.choose(id);
            Ok(())
        })?;
        self.finish(false, &part(p, 0.2, 1.))?;
        Ok(json!({ "from": from }))
    }

    fn transcribe(&self, lang: Option<String>, p: Prog) -> Res<Value> {
        let o = self.snapshot()?;
        let g = o.sung().ok_or("Questa è una base senza voce: il testo si può incollare o importare da un file LRC.")?.mono();
        p(0., "Carico il modello del testo")?;
        let mut w = Whisper::load(&models::want(&self.models, "testo")?)?;
        let (l, t) = w.song(&g, &o.melody, lang.as_deref(), p)?;
        if t.is_empty() {
            return Err("Non ho riconosciuto parole in questa canzone. Puoi incollare il testo a mano.".into());
        }
        self.edit(|o| {
            o.song.lang = l;
            o.song.lyrics = t;
            Ok(())
        })?;
        Ok(json!({}))
    }

    /// Video karaoke. `what`: "mix" con la mia voce, "base" per farlo cantare ad altri.
    fn video(&self, path: &Path, what: &str, vote: bool, singer: &str, face: bool, p: Prog) -> Res<Value> {
        let o = self.snapshot()?;
        p(0.01, "Preparo l'audio del video")?;
        let y = Self::sound(&o, what)?;
        let s = &o.song;
        let mine = what != "base";
        let t = s.takes.iter().find(|t| t.id == s.active);
        let duet = s.duet.as_ref().filter(|_| mine).map(|d| [0, 1].map(|i| (d.names[i].clone(), s.takes.iter().find(|t| t.id == d.takes[i]).filter(|_| vote).and_then(|t| t.score.as_ref()).map(|v| v.total))));
        // Le immagini: di tutti e due, o di chi canta
        let ids = s.duet.as_ref().map_or(vec![s.active], |d| d.takes.to_vec());
        let late = lock(&self.set).cam_ms as f64 / 1000.;
        let films: Vec<video::Film> = ids.iter().enumerate().filter(|_| face && mine).filter_map(|(i, id)| {
            let shots = s.takes.iter().find(|t| t.id == *id)?.shots.clone();
            let reels: HashMap<u32, cam::Reel> = shots.iter().filter_map(|x| Some((x.file, cam::Reel::open(&self.lib().cam_path(&s.id, x.file).ok()?).ok()?))).collect();
            (!reels.is_empty()).then_some(video::Film { part: i as u8, reels, shots, late })
        }).collect();
        // Le due voci hanno ognuna il suo colore
        let two = |w: &Work| (!w.sung.midi.is_empty()).then(|| (*w.sung).clone());
        let (sung, sung2) = match &s.duet {
            Some(d) if mine => {
                let cut = |c: Option<Curve>, p: u8| c.map(|c| sieve(&c, &o.turns(Some(p))));
                let (a, b) = if d.now == 0 { (two(&o.work), two(&o.other)) } else { (two(&o.other), two(&o.work)) };
                (cut(a, 0), cut(b, 1))
            }
            _ => (mine.then(|| (*o.work.sung).clone()), None),
        };
        video::export(path, &mut video::Scene { sung2, duet, films,
            title: s.title.clone(), artist: s.artist.clone(), singer: singer.trim().into(), lines: s.lyrics.clone(),
            guide: if s.guide { melody::notes(&o.melody) } else { vec![] }, harmony: o.lines.iter().flat_map(melody::notes).collect(),
            sung, score: t.filter(|_| vote && mine).and_then(|t| t.score.as_ref()).map(|v| v.total), dur: o.base.len() as f64 / SR as f64,
        }, &y, &part(p, 0.05, 1.))?;
        Ok(json!({ "path": path, "video": true }))
    }
    /// Il suono da esportare: canzone finita, solo base o solo voce.
    fn sound(o: &Open, what: &str) -> Res<Stereo> {
        Ok(match what {
            "base" => {
                let mut b = (*o.base).clone();
                if b.peak() > 0.99 {
                    fx::limit(&mut b, 0.98);
                }
                b
            }
            "voce" => {
                let mut v = (**o.work.voice.as_ref().ok_or("Non c'è ancora una voce lavorata da esportare.")?).clone();
                if let Some(c) = &o.work.choir {
                    v.add(c, undb(o.song.mix.choir_db));
                }
                if v.peak() > 0.95 {
                    fx::limit(&mut v, 0.95);
                }
                v
            }
            _ => fx::mixdown(&o.base, Some(o.work.voice.as_ref().ok_or("Registra prima la tua voce.")?), o.work.choir.as_deref(), &o.song.mix),
        })
    }
    fn export(&self, path: &Path, what: &str, p: Prog) -> Res<Value> {
        let o = self.snapshot()?;
        let t = Tags { title: o.song.title.clone(), artist: o.song.artist.clone() };
        p(0.1, "Preparo il master")?;
        let y = Self::sound(&o, what)?;
        p(0.6, "Scrivo il file")?;
        codec::export(path, &y, &t)?;
        Ok(json!({ "path": path, "lufs": (fx::loudness(&y) * 10.).round() / 10. }))
    }

    // ───────────────────────────── comandi ─────────────────────────────

    /// Un blocco di immagini dalla webcam.
    pub fn film(&self, b: &[u8]) -> Res<()> {
        lock(&self.tape).as_mut().map_or(Ok(()), |t| t.push(b))
    }
    pub fn call(self: &Arc<Self>, cmd: &str, a: Value) -> Res<Value> {
        let s = |k: &str| arg::<String>(&a, k);
        match cmd {
            "init" => {
                let now = env!("CARGO_PKG_VERSION");
                let old = lock(&self.set).last_version.clone();
                if old != now {
                    self.save_set(|s| s.last_version = now.into())?;
                }
                let new = !old.is_empty() && update::version(now) > update::version(&old);
                Ok(json!({ "version": now, "updated": new, "songs": self.lib().list(), "settings": self.settings(), "models": self.model_list(), "voice": self.voice_info(), "link": self.link.ready(), "choirs": tune::choirs(), "open": self.view().ok(), "engine": onnx::status() }))
            }
            "songs" => Ok(json!(self.lib().list())),
            "import" => {
                let p = s("path")?;
                self.job("importa", move |me, g| me.import(&p, &a, g))
            }
            "midi_info" => {
                let m = midi::parse(&std::fs::read(s("path")?).ctx("Il file non si apre")?)?;
                Ok(json!({ "voices": m.voices, "guess": m.guess, "harmony": m.harmony, "lyrics": m.lyrics.len(), "dur": m.dur, "title": m.title }))
            }
            "midi_now" => {
                let o = self.snapshot()?;
                let m = midi::parse(&std::fs::read(self.lib().dir(&o.song.id)?.join("brano.mid")).ctx("Manca il file MIDI della canzone")?)?;
                Ok(json!({ "voices": m.voices, "guess": m.guess, "harmony": m.harmony, "opts": o.song.midi }))
            }
            "midi_set" => {
                let o: midi::Opts = arg(&a, "midi")?;
                self.job("midi", move |me, p| me.remidi(o, p))
            }
            "link" => Ok(json!({ "ready": self.link.ready() })),
            "link_install" => self.job("link", |me, p| me.link.install(p).map(|_| json!({ "ready": true }))),
            "link_uninstall" => self.link.uninstall().map(|_| json!({ "ready": false })),
            "open" => self.open_song(&s("id")?),
            "view" => self.view(),
            "close" => {
                self.audio.pause();
                *lock(&self.open) = None;
                self.audio.load(Deck::default());
                Ok(Value::Null)
            }
            "rename" => {
                let (id, t, r) = (s("id")?, s("title")?, s("artist")?);
                if t.trim().is_empty() {
                    return Err("Il titolo non può essere vuoto.".into());
                }
                let same = lock(&self.open).as_ref().is_some_and(|o| o.song.id == id);
                if same {
                    self.edit(|o| { (o.song.title, o.song.artist) = (t.trim().into(), r.trim().into()); Ok(()) })?;
                } else {
                    let mut x = self.lib().open(&id)?;
                    (x.title, x.artist) = (t.trim().into(), r.trim().into());
                    self.lib().save(&x)?;
                }
                Ok(json!(self.lib().list()))
            }
            "delete" => {
                let id = s("id")?;
                if self.busy.load(Relaxed) {
                    return Err("C'è un lavoro in corso: aspetta che finisca, poi elimina la canzone.".into());
                }
                if lock(&self.open).as_ref().is_some_and(|o| o.song.id == id) {
                    self.call("close", Value::Null)?;
                }
                self.lib().delete(&id)?;
                Ok(json!(self.lib().list()))
            }
            "cancel" => {
                self.stop.store(true, Relaxed);
                Ok(Value::Null)
            }

            "play" => {
                if self.audio.deck().is_empty() {
                    return Err("Apri prima una canzone.".into());
                }
                self.wake(false, false)?;
                let d = self.audio.deck();
                if self.audio.pos() >= d.end() - 0.002 || self.audio.pos() < d.from {
                    self.audio.seek(d.from);
                }
                self.audio.play();
                Ok(Value::Null)
            }
            "pause" => {
                self.audio.pause();
                Ok(Value::Null)
            }
            "seek" => {
                if !self.audio.recording() {
                    self.audio.seek(arg(&a, "t")?);
                }
                Ok(Value::Null)
            }
            // Fader: 0 base, 1 voce originale, 2 la mia voce, 3 cori
            "fader" => {
                let (i, d): (usize, f32) = (arg(&a, "i")?, arg(&a, "db")?);
                self.audio.gain(i, if d <= -40. { 0. } else { undb(d) });
                if opt(&a, "save").unwrap_or(false) && i != 1 {
                    self.edit(|o| {
                        let m = &mut o.song.mix;
                        *match i { 0 => &mut m.base_db, 2 => &mut m.voice_db, _ => &mut m.choir_db } = d;
                        Ok(())
                    })?;
                }
                Ok(Value::Null)
            }
            "monitor" => {
                self.audio.monitor(arg(&a, "gain")?, arg(&a, "rev")?, &opt::<String>(&a, "space").unwrap_or_default());
                if !self.audio.ways()[0].is_empty() {
                    self.route(false)?;
                }
                Ok(json!({ "ways": self.audio.ways() }))
            }
            "mic" => {
                if opt(&a, "on").unwrap_or(true) {
                    self.wake(true, false)?;
                } else if !self.audio.recording() {
                    self.audio.input(None, Default::default())?;
                    if !self.audio.ways()[0].is_empty() {
                        self.route(false)?;
                    }
                }
                Ok(json!({ "ways": self.audio.ways() }))
            }
            "rec" => {
                if self.busy.load(Relaxed) {
                    return Err("C'è un lavoro in corso: aspetta che finisca, poi registra.".into());
                }
                if self.audio.recording() {
                    return Err("Sto già registrando.".into());
                }
                let o = self.snapshot()?;
                self.wake(true, true)?;
                let mate = o.song.duet.as_ref().and_then(|d| o.duo[1 - d.now as usize % 2].clone());
                if mate.is_some() {
                    // Chi canta il duetto sente l'altro, non la propria ripresa di prima
                    self.audio.load(Deck { t: [Some(o.base.clone()), o.guide.clone(), mate, None], ..Default::default() });
                } else {
                    if self.audio.deck().again {
                        self.load_deck();
                    }
                    self.audio.gain(2, 0.);
                }
                self.audio.gain(3, 0.);
                *lock(&self.rec) = Some(format!("canzone:{}", opt::<String>(&a, "singer").unwrap_or_default()));
                self.audio.record(arg(&a, "from")?, arg(&a, "count")?, o.song.bpm);
                Ok(Value::Null)
            }
            // Allenamento: una frase in ciclo, anche rallentata. La tonalità non cambia
            "practice" => {
                let (from, to, sp): (f64, f64, f64) = (arg(&a, "from")?, arg(&a, "to")?, arg(&a, "speed")?);
                if self.busy.load(Relaxed) || self.audio.recording() {
                    return Err("C'è un lavoro in corso: aspetta che finisca.".into());
                }
                let o = self.snapshot()?;
                let sp = sp.clamp(0.4, 1.);
                let (i, j) = (((from.max(0.)) * SR as f64) as usize, ((to * SR as f64) as usize).min(o.base.len()));
                if j < i + SR / 2 {
                    return Err("Questa frase è troppo breve per allenarsi.".into());
                }
                let cut = |x: &Stereo| {
                    let y = Stereo::new(x.l[i..j].to_vec(), x.r[i..j].to_vec());
                    let mut y = if sp < 0.999 { stretched(&y, ((j - i) as f64 / sp) as usize) } else { y };
                    let (n, f) = (y.len(), SR / 25);
                    for c in [&mut y.l, &mut y.r] {
                        for k in 0..f {
                            c[k] *= k as f32 / f as f32;
                            c[n - 1 - k] *= k as f32 / f as f32;
                        }
                    }
                    Arc::new(y)
                };
                self.audio.pause();
                self.audio.load(Deck { t: [Some(cut(&o.base)), o.guide.as_ref().map(|g| cut(g)), None, None], from: i as f64 / SR as f64, speed: sp, again: true });
                self.audio.seek(i as f64 / SR as f64);
                self.wake(true, false)?;
                self.audio.play();
                Ok(Value::Null)
            }
            "practice_end" => {
                self.audio.pause();
                self.load_deck();
                self.audio.seek(opt(&a, "t").unwrap_or(0.));
                Ok(Value::Null)
            }
            // Ricantare un tratto della ripresa attiva, con la rincorsa
            "redo" => {
                let (from, to): (f64, f64) = (arg(&a, "from")?, arg(&a, "to")?);
                if self.busy.load(Relaxed) {
                    return Err("C'è un lavoro in corso: aspetta che finisca, poi registra.".into());
                }
                if self.audio.recording() {
                    return Err("Sto già registrando.".into());
                }
                let o = self.snapshot()?;
                let t = o.song.takes.iter().find(|t| t.id == o.song.active).ok_or("Prima registra una ripresa intera.")?;
                if t.transpose != o.song.transpose {
                    return Err("Questa ripresa è stata cantata in un'altra tonalità: riporta la base dov'era, oppure registra una ripresa nuova.".into());
                }
                self.wake(true, true)?;
                self.load_deck();
                let lead = (480. / o.song.bpm.max(40.) as f64).clamp(2.5, 5.);
                *lock(&self.rec) = Some(format!("frase:{}:{from}:{to}", t.id));
                // All'inizio del brano non c'è spazio per la rincorsa: si contano quattro battiti
                let (at, count) = if from > 1.2 { ((from - lead).max(0.), 0) } else { (0., 4) };
                self.audio.record(at, count, o.song.bpm);
                self.audio.hush(from, to);
                Ok(json!({ "at": at }))
            }
            // Seconda voce: si entra, si sceglie la linea, si registra quanti tratti si vuole
            "second_open" => {
                if self.snapshot()?.work.voice.is_none() {
                    return Err("Prima registra la voce principale: il controcanto si canta sopra di lei.".into());
                }
                *lock(&self.due) = Some(Default::default());
                self.load_deck();
                self.view()
            }
            "second_close" => {
                *lock(&self.due) = None;
                self.load_deck();
                Ok(Value::Null)
            }
            "second_line" => {
                let k = s("line")?;
                self.edit(|o| { o.song.second_line = k; Ok(()) })?;
                self.load_deck();
                self.view()
            }
            "second_set" => {
                let v: f32 = arg(&a, "amount")?;
                self.edit(|o| { if let Some(k) = o.song.second.as_mut() { k.amount = v.clamp(0., 1.); } Ok(()) })?;
                Ok(Value::Null)
            }
            "second_rec" => {
                if self.busy.load(Relaxed) {
                    return Err("C'è un lavoro in corso: aspetta che finisca, poi registra.".into());
                }
                if self.audio.recording() {
                    return Err("Sto già registrando.".into());
                }
                let o = self.snapshot()?;
                if o.song.second.as_ref().is_some_and(|k| k.transpose != o.song.transpose) {
                    return Err("Il controcanto è stato cantato in un'altra tonalità: riporta la base dov'era, oppure eliminalo e ricantalo.".into());
                }
                self.wake(true, true)?;
                self.load_deck();
                self.audio.gain(3, 0.);
                let from: f64 = arg(&a, "from")?;
                *lock(&self.rec) = Some(format!("seconda:{from}"));
                self.audio.record(from, arg(&a, "count")?, o.song.bpm);
                Ok(Value::Null)
            }
            "second_undo" => self.job("seconda-via", |me, p| me.second_drop(false, p)),
            "second_delete" => self.job("seconda-via", |me, p| me.second_drop(true, p)),
            // Avvisi tra la finestra principale e quella per la TV
            "tv" => {
                self.ui.emit("tv", a);
                Ok(Value::Null)
            }
            // La frase rifatta va bene: la versione ritoccata precedente non serve più
            "redo_keep" => {
                self.forget(arg(&a, "prev")?)?;
                self.view()
            }
            // Meglio prima
            "redo_undo" => {
                let (id, prev): (u32, u32) = (arg(&a, "id")?, arg(&a, "prev")?);
                if self.busy.load(Relaxed) {
                    return Err("C'è un lavoro in corso: aspetta che finisca.".into());
                }
                self.edit(|o| if o.song.takes.iter().any(|t| t.id == prev) { o.song.choose(prev); Ok(()) } else { Err("La versione di prima non c'è più.".into()) })?;
                self.forget(id)?;
                self.job("lavora", |me, p| me.render(p).map(|_| json!({})))
            }
            "rec_stop" => self.rec_stop(),
            "rec_drop" => {
                *lock(&self.rec) = None;
                if let Some(t) = lock(&self.tape).take() {
                    let _ = std::fs::remove_file(&t.path);
                }
                let _ = self.audio.stop_record();
                self.load_deck();
                Ok(Value::Null)
            }
            "take" => {
                let id: u32 = arg(&a, "id")?;
                self.edit(|o| if o.song.takes.iter().any(|t| t.id == id) { o.song.choose(id); Ok(()) } else { Err("Ripresa non trovata.".into()) })?;
                self.job("lavora", |me, p| me.render(p).map(|_| json!({})))
            }
            "take_name" => {
                let (id, n): (u32, String) = (arg(&a, "id")?, s("name")?);
                self.edit(|o| { if let Some(t) = o.song.takes.iter_mut().find(|t| t.id == id) { t.name = n.trim().chars().take(40).collect(); } Ok(()) })?;
                self.view()
            }
            "take_delete" => {
                let id: u32 = arg(&a, "id")?;
                let o = self.snapshot()?;
                if self.busy.load(Relaxed) {
                    return Err("C'è un lavoro in corso: aspetta che finisca.".into());
                }
                let f = self.lib().take_path(&o.song.id, id)?;
                std::fs::remove_file(&f).ctx("La ripresa non si elimina")?;
                let _ = std::fs::remove_file(f.with_extension("lavorata.flac"));
                let _ = std::fs::remove_file(f.with_extension("lavorata.txt"));
                let change = self.edit(|o| {
                    let was = (o.song.active, o.song.duet.as_ref().map(|d| d.takes));
                    o.song.drop_take(id);
                    Ok(was != (o.song.active, o.song.duet.as_ref().map(|d| d.takes)))
                })?;
                self.lib().sweep(&self.snapshot()?.song);
                if change { self.job("lavora", |me, p| me.render(p).map(|_| json!({}))) } else { self.view() }
            }
            "comp" => self.job("meglio", |me, p| me.comp(p)),
            "nudge" => {
                let ms: f32 = arg(&a, "ms")?;
                self.edit(|o| { let id = o.song.active; if let Some(t) = o.song.takes.iter_mut().find(|t| t.id == id) { t.nudge = ms.clamp(-1000., 1000.); } Ok(()) })?;
                self.job("lavora", |me, p| me.finish(false, p))
            }
            // `all`: l'IA riparte da zero e sceglie tutto; altrimenti solo quello che le è stato lasciato
            "auto" => {
                let all = opt(&a, "all").unwrap_or(true);
                self.job("ottimizza", move |me, p| {
                    if all {
                        me.edit(|o| { o.song.tune = Tune::default(); o.song.auto = Auto::default(); Ok(()) })?;
                    }
                    me.finish(true, p)
                })
            }
            // Le scelte di questa canzone valgono per le prossime e per quelle non ancora cantate
            "plan_set" => {
                let o = self.snapshot()?;
                let p = Plan::of(&o.song);
                self.save_set(|s| s.plan = Some(p.clone()))?;
                let lib = self.lib();
                let mut n = 0;
                for id in lib.list().into_iter().map(|x| x.id).filter(|x| *x != o.song.id) {
                    if let Ok(mut s) = lib.open(&id) {
                        if s.takes.is_empty() {
                            p.put(&mut s);
                            lib.save(&s)?;
                            n += 1;
                        }
                    }
                }
                Ok(json!({ "songs": n }))
            }
            // Regolazioni: tune, mix, choirs, timbre
            "set" => {
                let (t, m, c, b): (Option<Tune>, Option<Mix>, Option<Vec<Choir>>, Option<Timbre>) = (opt(&a, "tune"), opt(&a, "mix"), opt(&a, "choirs"), opt(&a, "timbre"));
                self.edit(|o| {
                    let g = &mut o.song;
                    if let Some(t) = t { g.tune = t; }
                    if let Some(m) = m { g.mix = m; }
                    if let Some(x) = opt(&a, "auto") { g.auto = x; }
                    // `null` vuol dire: nei ritornelli niente di diverso
                    if let Some(x) = a.get("refrain") { g.refrain = serde_json::from_value::<Option<Look>>(x.clone()).unwrap_or_default(); }
                    if let Some(c) = c { g.choirs = c; }
                    if let Some(b) = b {
                        g.timbre = b;
                        // In un duetto il modello è di chi sta cantando adesso
                        if let Some(d) = g.duet.as_mut() { d.model = d.now; }
                    }
                    Ok(())
                })?;
                Ok(Value::Null)
            }
            "chords" => self.job("accordi", |me, p| me.find_chords(p)),
            // Un accordo corretto a mano; senza `root` si toglie
            "chord_set" => {
                let i: usize = arg(&a, "i")?;
                let c = self.edit(|o| {
                    let up = o.song.transpose;
                    let c = Arc::make_mut(o.chords.as_mut().ok_or("Gli accordi non ci sono ancora.")?);
                    if i >= c.len() {
                        return Err("Accordo non trovato.".into());
                    }
                    match opt::<i32>(&a, "root") {
                        Some(r) => (c[i].root, c[i].kind) = ((r - up).rem_euclid(12) as u8, opt::<String>(&a, "kind").filter(|k| ["", "m", "7", "m7", "maj7", "dim", "sus4"].contains(&k.as_str())).unwrap_or_default()),
                        None => { c.remove(i); }
                    }
                    Ok((o.song.id.clone(), c.clone()))
                })?;
                self.keep_chords(&c.0, &c.1)?;
                self.view()
            }
            // Le parti: chi canta ogni riga, e quali righe sono ritornello
            "parts" => {
                let (who, rf): (Option<Vec<u8>>, Option<Vec<bool>>) = (opt(&a, "who"), opt(&a, "refrain"));
                self.edit(|o| {
                    let was = lyrics::refrains(&o.song.lyrics);
                    for (i, l) in o.song.lyrics.iter_mut().enumerate() {
                        if let Some(w) = who.as_ref().and_then(|w| w.get(i)) {
                            l.who = (*w).min(2);
                        }
                        // Si ricorda solo quello che è stato cambiato
                        if let Some(r) = rf.as_ref().and_then(|r| r.get(i)).filter(|r| **r != was[i]) {
                            l.refrain = Some(*r);
                        }
                    }
                    Ok(())
                })?;
                self.view()
            }
            // Duetto: si apre, si cambiano i nomi, o si chiude con `names` assente
            "duet" => {
                let names: Option<[String; 2]> = opt(&a, "names");
                self.edit(|o| {
                    let s = &mut o.song;
                    let Some(n) = names.map(|n| n.map(|x| x.trim().chars().take(24).collect::<String>())) else {
                        s.duet = None;
                        s.takes.iter_mut().for_each(|t| t.part = None);
                        if s.active == 0 {
                            s.active = s.takes.last().map_or(0, |t| t.id);
                        }
                        return Ok(());
                    };
                    if n.iter().any(|n| n.is_empty()) {
                        return Err("Servono tutti e due i nomi.".into());
                    }
                    if let Some(d) = s.duet.as_mut() {
                        d.names = n;
                        return Ok(());
                    }
                    let mut d = Duet { names: n, ..Default::default() };
                    for t in s.takes.iter_mut() {
                        let p = (t.singer.to_lowercase() == d.names[1].to_lowercase()) as u8;
                        t.part = Some(p);
                        if d.takes[p as usize] == 0 || t.id == s.active {
                            d.takes[p as usize] = t.id;
                            if t.id == s.active { d.now = p; }
                        }
                    }
                    s.duet = Some(d);
                    Ok(())
                })?;
                self.view()
            }
            "duet_now" => {
                let p: u8 = arg(&a, "part")?;
                if self.audio.recording() {
                    return Err("Ferma prima la registrazione.".into());
                }
                self.edit(|o| { if let Some(d) = o.song.duet.as_mut() { d.now = p.min(1); o.song.active = d.takes[d.now as usize]; } Ok(()) })?;
                self.job("lavora", |me, p| me.render(p).map(|_| json!({})))
            }
            "duet_mix" => {
                let (db, pan): ([f32; 2], [f32; 2]) = (arg(&a, "db")?, arg(&a, "pan")?);
                self.edit(|o| { if let Some(d) = o.song.duet.as_mut() { (d.db, d.pan) = (db.map(|v| v.clamp(-60., 6.)), pan.map(|v| v.clamp(-1., 1.))); } Ok(()) })?;
                Ok(Value::Null)
            }
            // Righe o cantanti cambiati: i voti si rifanno sulle parti nuove
            "duet_vote" => self.job("lavora", |me, p| {
                let o = me.snapshot()?;
                let ids: Vec<(u32, f32)> = o.song.duet.as_ref().map_or(vec![(o.song.active, 1.)], |d| vec![(d.takes[1 - d.now as usize % 2], 0.5), (d.takes[d.now as usize % 2], 1.)]);
                let was = (o.song.active, o.song.duet.as_ref().map_or(0, |d| d.now));
                let mut from = 0.;
                for (id, to) in ids.into_iter().filter(|x| x.0 != 0) {
                    me.edit(|o| { o.song.choose(id); Ok(()) })?;
                    me.finish(false, &part(p, from, to))?;
                    from = to;
                }
                me.edit(|o| { if was.0 != 0 { o.song.choose(was.0) } else if let Some(d) = o.song.duet.as_mut() { d.now = was.1; o.song.active = 0; } Ok(()) })?;
                me.render(p).map(|_| json!({}))
            }),
            "progress" => self.progress(),
            "progress_learn" => self.job("progressi", |me, p| me.learn(p)),
            // Si ricomincia da oggi: le riprese e i loro voti restano nelle canzoni
            "progress_clear" => {
                self.save_set(|s| s.progress_from = project::now())?;
                self.diary(|d| d.clear())?;
                self.progress()
            }
            "cam_start" => {
                let o = self.snapshot()?;
                let f = self.lib().dir(&o.song.id)?.join("riprese").join("nuova.cam.parziale");
                *lock(&self.tape) = Some(cam::Tape::new(&f, arg(&a, "w")?, arg(&a, "h")?, arg(&a, "jpeg")?)?);
                Ok(Value::Null)
            }
            "render" => self.job("lavora", |me, p| me.render(p).map(|_| json!({}))),
            "note" => {
                let (i, to): (usize, Option<f32>) = (arg(&a, "i")?, opt(&a, "to"));
                self.edit(|o| {
                    let n = o.work.notes.get(i).cloned().ok_or("Nota non trovata.")?;
                    let id = o.song.active;
                    let t = o.song.takes.iter_mut().find(|t| t.id == id).ok_or("Nessuna ripresa.")?;
                    let mid = 0.5 * (n.start + n.end);
                    t.notes.retain(|e| !(n.start <= 0.5 * (e.start + e.end) && 0.5 * (e.start + e.end) < n.end) && !(e.start <= mid && mid < e.end));
                    if let Some(to) = to {
                        t.notes.push(Note { to: to.clamp(24., 96.), edited: true, ..n });
                    }
                    Ok(())
                })?;
                self.job("lavora", |me, p| me.render(p).map(|_| json!({})))
            }
            "notes_reset" => {
                self.edit(|o| { let id = o.song.active; if let Some(t) = o.song.takes.iter_mut().find(|t| t.id == id) { t.notes.clear(); } Ok(()) })?;
                self.job("lavora", |me, p| me.render(p).map(|_| json!({})))
            }
            "key" => {
                let (t, m): (u8, bool) = (arg(&a, "tonic")?, arg(&a, "minor")?);
                self.edit(|o| { o.song.key = Key { tonic: ((t as i32 - o.song.transpose).rem_euclid(12)) as u8, minor: m, ..o.song.key }; Ok(()) })?;
                self.job("lavora", |me, p| me.render(p).map(|_| json!({})))
            }
            "bpm" => {
                let b: f32 = arg(&a, "bpm")?;
                self.edit(|o| { o.song.bpm = b.clamp(40., 240.); Ok(()) })?;
                self.view()
            }
            "transpose" => {
                let n: i32 = arg(&a, "n")?;
                if !(-6..=6).contains(&n) {
                    return Err("La base si può spostare al massimo di sei semitoni.".into());
                }
                self.job("tonalita", move |me, p| {
                    p(0.05, "Sposto la tonalità della base")?;
                    me.audio.pause();
                    let mut o = me.snapshot()?;
                    o.song.transpose = n;
                    let (b, g, c, l) = me.tracks(&o.song)?;
                    me.edit(|o| { o.song.transpose = n; (o.base, o.guide, o.melody, o.lines) = (b, g, c, l); Ok(()) })?;
                    me.load_deck();
                    me.render(&part(p, 0.6, 1.))?;
                    Ok(json!({}))
                })
            }

            "lyrics_auto" => {
                let l = opt::<String>(&a, "lang");
                self.job("testo", move |me, p| me.transcribe(l, p))
            }
            "lyrics_text" => {
                let t = s("text")?;
                self.edit(|o| { o.song.lyrics = lyrics::align(&t, &o.song.lyrics, &o.melody); Ok(()) })?;
                self.view()
            }
            "lyrics_line" => {
                let (i, st): (usize, Option<f64>) = (arg(&a, "i")?, opt(&a, "start"));
                let t = opt::<String>(&a, "text");
                self.edit(|o| {
                    let c = o.melody.clone();
                    let l = o.song.lyrics.get_mut(i).ok_or("Riga non trovata.")?;
                    if let Some(st) = st {
                        let d = st.max(0.) - l.start;
                        l.start += d;
                        l.end += d;
                        l.words.iter_mut().for_each(|w| { w.start += d; w.end += d; });
                    }
                    match t {
                        Some(t) if t.trim().is_empty() => { o.song.lyrics.remove(i); }
                        Some(t) => lyrics::retime(l, &t, &c),
                        None => {}
                    }
                    o.song.lyrics.sort_by(|a, b| a.start.total_cmp(&b.start));
                    Ok(())
                })?;
                self.view()
            }
            "lrc_in" => {
                let b = std::fs::read(s("path")?).ctx("Il file non si apre")?;
                let t = String::from_utf8(b).unwrap_or_else(|e| e.into_bytes().iter().map(|c| *c as char).collect());
                self.edit(|o| {
                    let l = lyrics::from_lrc(&t, &o.melody);
                    if l.is_empty() {
                        return Err("Nel file non ci sono righe con i tempi, per esempio [01:23.45].".into());
                    }
                    o.song.lyrics = l;
                    Ok(())
                })?;
                self.view()
            }
            "lrc_out" => {
                let o = self.snapshot()?;
                let t = lyrics::to_lrc(&o.song.lyrics, &o.song.title, &o.song.artist);
                codec::write_atomic(Path::new(&s("path")?), |w| std::io::Write::write_all(w, t.as_bytes()))?;
                Ok(Value::Null)
            }
            "export" => {
                let (p, w) = (PathBuf::from(s("path")?), s("what")?);
                self.job("esporta", move |me, g| me.export(&p, &w, g))
            }

            "video" => {
                let (f, w, n) = (PathBuf::from(s("path")?), s("what")?, opt::<String>(&a, "singer").unwrap_or_default());
                let v = opt(&a, "vote").unwrap_or(false);
                let c = opt(&a, "face").unwrap_or(false);
                self.job("esporta", move |me, g| me.video(&f, &w, v, &n, c, g))
            }
            // La serata la guida l'interfaccia; qui si conserva tra un avvio e l'altro
            "party" => Ok(std::fs::read(self.conf.join("serata.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_else(|| json!(Party::default()))),
            "party_set" => {
                let v: Party = arg(&a, "party")?;
                let b = serde_json::to_vec(&v).ctx("Serata")?;
                codec::write_atomic(&self.conf.join("serata.json"), |w| std::io::Write::write_all(w, &b))?;
                Ok(json!(v))
            }

            "models" => Ok(self.model_list()),
            "model_get" => {
                let ids: Vec<String> = arg(&a, "ids")?;
                self.job("modelli", move |me, p| {
                    let tot: u64 = ids.iter().filter_map(|i| models::get(i).ok()).map(|m| m.size).sum::<u64>().max(1);
                    let mut done = 0;
                    for i in &ids {
                        let m = models::get(i)?;
                        models::install(&me.models, i, &part(p, done as f32 / tot as f32, (done + m.size) as f32 / tot as f32))?;
                        done += m.size;
                    }
                    Ok(me.model_list())
                })
            }
            "model_remove" => {
                models::remove(&self.models, &s("id")?)?;
                Ok(self.model_list())
            }

            "settings" => Ok(self.settings()),
            "settings_set" => {
                let old = lock(&self.set).clone();
                self.save_set(|x| {
                    if let Some(v) = opt(&a, "out") { x.out = v; }
                    if let Some(v) = opt(&a, "mic") { x.mic = v; }
                    if let Some(v) = opt::<String>(&a, "path").filter(|v| ["auto", "esclusiva", "normale"].contains(&v.as_str())) { x.path = v; }
                    if let Some(v) = opt::<[f32; 2]>(&a, "range") { x.range = (v[1] > v[0]).then_some([v[0].clamp(20., 100.), v[1].clamp(20., 100.)]); }
                    if let Some(v) = opt(&a, "gpu") { x.gpu = v; }
                    if let Some(v) = opt(&a, "count") { x.count = v; }
                    if let Some(v) = opt(&a, "auto_update") { x.auto_update = v; }
                    if let Some(v) = opt::<f32>(&a, "cam_ms") { x.cam_ms = v.clamp(-500., 500.); }
                    if let Some(v) = opt::<f32>(&a, "delay") { let k = x.pair(); x.delay.insert(k, v.clamp(-300., 600.)); }
                })?;
                let new = lock(&self.set).clone();
                if new.gpu != old.gpu {
                    onnx::use_gpu(new.gpu);
                    onnx::forget();
                }
                if let Some(l) = opt::<String>(&a, "library") {
                    if self.busy.load(Relaxed) || self.audio.recording() {
                        return Err("C'è un lavoro in corso: aspetta che finisca.".into());
                    }
                    std::fs::create_dir_all(&l).ctx("La cartella non è utilizzabile")?;
                    self.call("close", Value::Null)?;
                    self.save_set(|x| x.library = l.clone())?;
                    *lock(&self.lib) = l.into();
                }
                Ok(self.settings())
            }
            "measure" => {
                if self.audio.recording() {
                    return Err("Ferma prima la registrazione.".into());
                }
                self.job("misura", |me, p| {
                    p(0.05, "Tieni la cuffia vicino al microfono")?;
                    me.wake(true, true)?;
                    let (x, _) = audio::probe();
                    let r: Res<()> = (|| {
                        me.audio.gain(0, 1.);
                        me.audio.load(Deck { t: [Some(Arc::new(x)), None, None, None], ..Default::default() });
                        me.audio.record(0., 0, 120.);
                        let t = std::time::Instant::now();
                        while t.elapsed().as_millis() < 5600 {
                            std::thread::sleep(std::time::Duration::from_millis(60));
                            p(0.1 + t.elapsed().as_secs_f32() / 6.3, "Tieni la cuffia vicino al microfono")?;
                        }
                        Ok(())
                    })();
                    let t = me.audio.stop_record();
                    me.audio.seek(0.);
                    if lock(&me.open).is_some() { me.load_deck() } else { me.audio.load(Deck::default()) }
                    r?;
                    let ms = audio::measure(&t?).ok_or("Non sento i colpi di prova. Alza il volume, avvicina il microfono all'auricolare e riprova.")?;
                    let ms = (ms * 10.).round() / 10.;
                    me.save_set(|s| { let k = s.pair(); s.delay.insert(k, ms); })?;
                    Ok(json!({ "ms": ms }))
                })
            }

            "voice" => Ok(self.voice_info()),
            "voice_install" => self.job("officina", |me, p| me.voice.install(p).map(|_| me.voice_info())),
            "voice_uninstall" => {
                self.voice.uninstall()?;
                Ok(self.voice_info())
            }
            "voice_create" => self.voice.create(s("name")?.trim()).map(|_| self.voice_info()),
            "voice_delete" => {
                let n = s("name")?;
                self.voice.delete(&n)?;
                if lock(&self.open).as_ref().is_some_and(|o| o.song.timbre.model == n) {
                    self.edit(|o| { o.song.timbre.model.clear(); Ok(()) })?;
                }
                Ok(self.voice_info())
            }
            "voice_rec" => {
                if self.audio.recording() || self.busy.load(Relaxed) {
                    return Err("C'è un lavoro in corso: aspetta che finisca.".into());
                }
                let n = s("name")?;
                self.wake(true, true)?;
                *lock(&self.rec) = Some(format!("voce:{n}"));
                self.audio.record_free();
                Ok(Value::Null)
            }
            "voice_file" => {
                let (n, p) = (s("name")?, s("path")?);
                self.voice.add(&n, &codec::decode(Path::new(&p))?.0.mono())?;
                Ok(self.voice_info())
            }
            // Usa le riprese della canzone aperta come campioni, già ripulite
            "voice_takes" => {
                let n = s("name")?;
                self.job("campioni", move |me, p| {
                    let o = me.snapshot()?;
                    let l = o.song.takes.iter().filter(|t| t.name != project::BEST).count().max(1) as f32;
                    for (i, t) in o.song.takes.iter().filter(|t| t.name != project::BEST).enumerate() {
                        let x = project::read(&me.lib().take_path(&o.song.id, t.id)?)?.l;
                        me.voice.add(&n, &denoise::clean(&x, 24., &part(p, i as f32 / l, (i + 1) as f32 / l))?)?;
                    }
                    Ok(me.voice_info())
                })
            }
            "voice_drop" => {
                self.voice.remove_sample(&s("name")?, &s("file")?)?;
                Ok(self.voice_info())
            }
            "voice_train" => {
                let (n, e): (String, u32) = (s("name")?, arg(&a, "epochs")?);
                self.audio.pause();
                self.job("addestra", move |me, p| me.voice.train(&n, e.clamp(20, 800), p).map(|_| me.voice_info()))
            }

            "update_check" => {
                let auto = opt(&a, "auto").unwrap_or(false);
                let o = lock(&self.set).clone();
                if auto && (!o.auto_update || project::now().saturating_sub(o.last_check) < 86_400) {
                    return Ok(Value::Null);
                }
                let r = update::check(update::API, env!("CARGO_PKG_VERSION"));
                if let Ok(u) = &r {
                    // Se c'è una versione nuova lo si ripete anche al prossimo avvio
                    let t = if u.is_none() { project::now() } else { 0 };
                    self.save_set(|s| s.last_check = t)?;
                }
                Ok(json!(r?))
            }
            _ => Err(format!("Comando sconosciuto: {cmd}")),
        }
    }
    /// Scarica l'installer nuovo e lo avvia. Chi chiama chiude il programma.
    pub fn update(&self) -> Res<()> {
        let u = update::check(update::API, env!("CARGO_PKG_VERSION"))?.ok_or("Il programma è già aggiornato.")?;
        let last = std::cell::Cell::new(0);
        let exe = update::download(update::API, &u, &self.update_dir, |n| {
            if n - last.get() > 400_000 || n == u.size {
                last.set(n);
                self.ui.emit("update", json!({ "done": n, "total": u.size }));
            }
        })?;
        update::launch(&exe)
    }
    pub fn busy(&self) -> bool {
        self.busy.load(Relaxed) || self.audio.recording()
    }
    fn settings(&self) -> Value {
        let s = lock(&self.set).clone();
        let (o, i, od, id) = audio::devices();
        json!({ "s": s, "delay": s.lag(), "ways": self.audio.ways(), "measured": s.delay.contains_key(&s.pair()), "outs": o, "mics": i, "outDefault": od, "micDefault": id, "library": lock(&self.lib).clone(), "engine": onnx::status() })
    }
    fn model_list(&self) -> Value {
        json!(models::LIST.iter().map(|m| { let mut v = json!(m); v["here"] = json!(models::path(&self.models, m.id).is_some()); v }).collect::<Vec<_>>())
    }
    fn voice_info(&self) -> Value {
        json!({ "ready": self.voice.ready(), "gpu": self.voice.gpu(), "list": self.voice.list() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn innesto_senza_toccare_il_resto() {
        let (mut x, y) = (vec![0.5f32; SR * 4], vec![-0.25f32; SR * 4]);
        graft(&mut x, &y, SR, SR * 2, 2.);
        assert!(x[..SR - SR / 50].iter().chain(&x[SR * 2 + SR / 50..]).all(|v| *v == 0.5));
        assert!(x[SR + SR / 50..SR * 2 - SR / 50].iter().all(|v| *v == -0.5));
        // Le giunzioni sfumano: nessuno scatto
        assert!(x.windows(2).all(|w| (w[0] - w[1]).abs() < 0.01));
        graft(&mut x, &y, 0, SR * 4, 1.);
        assert!(x.iter().all(|v| *v == -0.25));
    }
    #[test]
    fn la_linea_si_sente_solo_dove_c_e() {
        let mut c = Curve { midi: vec![0.; 250] };
        c.midi[60..120].fill(69.);
        let s = whistle(&c, &Stereo::from_mono(&melody::tone(60., SR * 4)));
        let r = |a: f64, b: f64| super::super::dsp::rms(&s.l[(a * SR as f64) as usize..(b * SR as f64) as usize]);
        assert!(r(1.2, 1.8) > 0.02 && r(0.2, 0.8) < 1e-5 && r(3., 3.9) < 1e-4);
    }
}
