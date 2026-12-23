//! Cuffie e microfono: riproduzione a più tracce e registrazione allineata alla base.
//!
//! La sincronia non si affida alla fortuna: per ogni blocco si conosce l'istante in cui la base si
//! sente in cuffia e quello in cui il microfono ha raccolto la voce. La differenza dà la posizione
//! esatta della ripresa nel brano; resta da misurare solo il ritardo proprio dell'apparecchio.
use super::{dsp::Stereo, fx::{Reverb, SPACES}, pitch, Ctx, Res, Ui, SR};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use serde_json::json;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone)]
pub struct Deck {
    /// Base, voce originale, la mia voce, cori
    pub t: [Option<Arc<Stereo>>; 4],
    /// Secondo del brano del primo campione: nell'allenamento si carica solo una frase
    pub from: f64,
    /// Velocità a cui le tracce sono già state rallentate (1 = normale)
    pub speed: f64,
    /// Alla fine ricomincia
    pub again: bool,
}
impl Default for Deck {
    fn default() -> Self {
        Deck { t: Default::default(), from: 0., speed: 1., again: false }
    }
}
impl Deck {
    pub fn len(&self) -> usize {
        self.t.iter().flatten().map(|s| s.len()).max().unwrap_or(0)
    }
    /// Il punto del brano in cui finisce.
    pub fn end(&self) -> f64 {
        self.from + self.len() as f64 / SR as f64 * self.speed
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

struct F32(AtomicU32);
impl F32 {
    const fn new() -> Self {
        F32(AtomicU32::new(0))
    }
    fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Relaxed))
    }
    fn set(&self, v: f32) {
        self.0.store(v.to_bits(), Relaxed)
    }
}
struct F64(AtomicU64);
impl F64 {
    fn get(&self) -> f64 {
        f64::from_bits(self.0.load(Relaxed))
    }
    fn set(&self, v: f64) {
        self.0.store(v.to_bits(), Relaxed)
    }
}

struct Shared {
    /// Attuale e precedenti: la memoria non si libera mai nel tempo reale
    deck: Mutex<(Arc<Deck>, Vec<Arc<Deck>>)>,
    /// Durante le lavorazioni la voce in cuffia tace
    quiet: AtomicBool,
    ver: AtomicU32,
    gain: [F32; 4],
    mon: F32,
    mon_rev: F32,
    mon_space: AtomicU32,
    /// Quanto dopo averla cantata la voce torna in cuffia, in millisecondi (0 = non si sa)
    lag: F32,
    zero: Instant,
    pos: F64,
    seek: F64, // NaN = nessuno
    gate: F64, // prima di questo punto si sente solo il conteggio
    beat: F64,
    /// Tratto in cui la mia voce e i cori tacciono: è quello che si sta ricantando
    hush: [F64; 2],
    /// Quanto scorre il brano per ogni secondo vero
    pace: F64,
    /// Giri fatti dall'allenamento
    laps: AtomicU32,
    loops: AtomicBool,
    play: AtomicBool,
    ended: AtomicBool,
    /// "Alle ore X si sentiva il punto Y del brano"
    anchor: Mutex<Option<(Instant, f64)>>,
    out: [F32; 2],
    mic: F32,
    rec: AtomicBool,
    fail: AtomicBool,
    /// Un flusso è caduto: alla prossima richiesta va riaperto
    broken: AtomicBool,
}

/// Che strada prendono i flussi audio.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Speed {
    /// Bassa latenza senza zittire le altre applicazioni; esclusiva se il driver non la offre
    #[default]
    Auto,
    /// Solo ascolto: niente fretta, una scorta abbondante che regge anche le lavorazioni
    Gentle,
    Alone,
    Plain,
}
enum Cmd {
    Out(String, Speed, mpsc::Sender<Res<String>>),
    In(Option<String>, Speed, mpsc::Sender<Res<String>>),
}
/// Quello che il microfono ha raccolto.
#[derive(Default)]
struct Tape {
    x: Vec<[f32; 2]>,
    rate: usize,
    /// Stime del punto del brano corrispondente al primo campione
    at: Vec<f64>,
}
pub struct Take {
    pub voice: Vec<f32>,
    /// Secondo del brano in cui comincia
    pub at: f64,
    pub clipped: bool,
    /// Il computer ha perso qualche istante di audio durante la ripresa
    pub glitch: bool,
}

pub struct Audio {
    s: Arc<Shared>,
    tx: Mutex<mpsc::Sender<Cmd>>,
    tape: Arc<Mutex<Tape>>,
    way: Arc<Mutex<[String; 2]>>,
}

type Meta = (u64, Instant);

fn host_name(d: &cpal::Device) -> String {
    d.name().unwrap_or_else(|_| "Dispositivo".into())
}
/// (uscite, ingressi, uscita predefinita, ingresso predefinito)
pub fn devices() -> (Vec<String>, Vec<String>, String, String) {
    let h = cpal::default_host();
    (
        h.output_devices().map(|d| d.map(|d| host_name(&d)).collect()).unwrap_or_default(),
        h.input_devices().map(|d| d.map(|d| host_name(&d)).collect()).unwrap_or_default(),
        h.default_output_device().map(|d| host_name(&d)).unwrap_or_default(),
        h.default_input_device().map(|d| host_name(&d)).unwrap_or_default(),
    )
}

impl Audio {
    pub fn new(ui: Arc<dyn Ui>) -> Audio {
        let s = Arc::new(Shared {
            deck: Mutex::new(Default::default()),
            quiet: AtomicBool::new(false),
            ver: AtomicU32::new(0),
            gain: [F32::new(), F32::new(), F32::new(), F32::new()],
            mon: F32::new(),
            mon_rev: F32::new(),
            mon_space: AtomicU32::new(1),
            lag: F32::new(),
            zero: Instant::now(),
            pos: F64(AtomicU64::new(0)),
            seek: F64(AtomicU64::new(f64::NAN.to_bits())),
            gate: F64(AtomicU64::new(f64::NEG_INFINITY.to_bits())),
            beat: F64(AtomicU64::new(0.5f64.to_bits())),
            hush: [F64(AtomicU64::new(0)), F64(AtomicU64::new(0))],
            pace: F64(AtomicU64::new(1f64.to_bits())),
            laps: AtomicU32::new(0),
            loops: AtomicBool::new(false),
            play: AtomicBool::new(false),
            ended: AtomicBool::new(false),
            anchor: Mutex::new(None),
            out: [F32::new(), F32::new()],
            mic: F32::new(),
            rec: AtomicBool::new(false),
            fail: AtomicBool::new(false),
            broken: AtomicBool::new(false),
        });
        for (g, v) in s.gain.iter().zip([1., 0., 1., 1.]) {
            g.set(v);
        }
        let tape = Arc::new(Mutex::new(Tape::default()));
        let (tx, rx) = mpsc::channel();
        let (a, b, u) = (s.clone(), tape.clone(), ui.clone());
        // I flussi audio vivono tutti in questo filo: su Windows non si possono spostare
        let way: Arc<Mutex<[String; 2]>> = Default::default();
        let w = way.clone();
        std::thread::spawn(move || control(rx, a, b, u, w));
        let a = s.clone();
        std::thread::spawn(move || ticker(a, ui));
        Audio { s, tx: Mutex::new(tx), tape, way }
    }
    fn ask(&self, f: impl FnOnce(mpsc::Sender<Res<String>>) -> Cmd) -> Res<String> {
        let (t, r) = mpsc::channel();
        self.tx.lock().map_err(|_| "Audio fermo")?.send(f(t)).map_err(|_| "Audio fermo")?;
        r.recv_timeout(Duration::from_secs(12)).map_err(|_| "Il dispositivo audio non risponde.".to_string())?
    }
    pub fn output(&self, name: &str, k: Speed) -> Res<String> {
        self.ask(|t| Cmd::Out(name.into(), k, t))
    }
    pub fn input(&self, name: Option<&str>, k: Speed) -> Res<String> {
        self.ask(|t| Cmd::In(name.map(|s| s.into()), k, t))
    }
    /// Le strade aperte adesso: [cuffia, microfono]. Vuoto se il flusso è chiuso.
    pub fn ways(&self) -> [String; 2] {
        self.way.lock().map(|w| w.clone()).unwrap_or_default()
    }
    pub fn load(&self, d: Deck) {
        self.s.pace.set(d.speed);
        self.s.laps.store(0, Relaxed);
        self.s.loops.store(d.again, Relaxed);
        if let Ok(mut g) = self.s.deck.lock() {
            let old = std::mem::replace(&mut g.0, Arc::new(d));
            g.1.push(old);
        }
        self.s.ver.fetch_add(1, Relaxed);
    }
    pub fn deck(&self) -> Deck {
        self.s.deck.lock().map(|g| (*g.0).clone()).unwrap_or_default()
    }
    pub fn gain(&self, i: usize, g: f32) {
        if let Some(v) = self.s.gain.get(i) {
            v.set(g)
        }
    }
    pub fn monitor(&self, g: f32, rev: f32, space: &str) {
        self.s.mon_space.store(SPACES.iter().position(|x| *x == space).unwrap_or(1) as u32, Relaxed);
        self.s.mon.set(g);
        self.s.mon_rev.set(rev);
    }
    /// La voce sta tornando in cuffia adesso: serve la strada veloce.
    pub fn returning(&self) -> bool {
        self.s.mon.get() > 1e-3 && !self.ways()[1].is_empty()
    }
    pub fn quiet(&self, on: bool) {
        self.s.quiet.store(on, Relaxed);
    }
    pub fn pos(&self) -> f64 {
        let k = self.s.seek.get();
        if k.is_nan() { self.s.pos.get() } else { k }
    }
    pub fn playing(&self) -> bool {
        self.s.play.load(Relaxed)
    }
    pub fn recording(&self) -> bool {
        self.s.rec.load(Relaxed)
    }
    pub fn seek(&self, t: f64) {
        self.s.gate.set(f64::NEG_INFINITY);
        self.s.seek.set(t.max(0.));
        if !self.playing() {
            self.s.pos.set(t.max(0.));
        }
    }
    pub fn play(&self) {
        self.s.ended.store(false, Relaxed);
        self.s.play.store(true, Relaxed);
    }
    pub fn pause(&self) {
        self.s.play.store(false, Relaxed);
        if let Ok(mut a) = self.s.anchor.lock() {
            *a = None;
        }
    }
    /// Fa tacere la mia voce e i cori tra `a` e `b`. Uguali: nessun silenzio.
    pub fn hush(&self, a: f64, b: f64) {
        self.s.hush[0].set(a);
        self.s.hush[1].set(b);
    }
    /// Comincia a registrare dal secondo `from`, con `beats` battiti di conteggio.
    pub fn record(&self, from: f64, beats: u32, bpm: f32) {
        self.pause();
        let b = 60. / bpm.clamp(50., 200.) as f64;
        self.s.beat.set(b);
        if let Ok(mut t) = self.tape.lock() {
            t.x.clear();
            t.at.clear();
        }
        self.s.gate.set(if beats > 0 { from } else { f64::NEG_INFINITY });
        self.s.seek.set(from - beats as f64 * b);
        self.s.rec.store(true, Relaxed);
        self.play();
    }
    /// Registra senza base (per i campioni della voce).
    pub fn record_free(&self) {
        self.pause();
        if let Ok(mut t) = self.tape.lock() {
            t.x.clear();
            t.at.clear();
        }
        self.s.rec.store(true, Relaxed);
    }
    pub fn stop_record(&self) -> Res<Take> {
        // L'ultima sillaba è ancora in viaggio tra microfono e programma
        std::thread::sleep(Duration::from_millis(120));
        self.s.rec.store(false, Relaxed);
        std::thread::sleep(Duration::from_millis(30));
        let mut est = {
            let t = self.tape.lock().map_err(|_| "Registrazione persa")?;
            t.at.clone()
        };
        self.pause();
        self.hush(0., 0.);
        self.s.gate.set(f64::NEG_INFINITY);
        let (x, rate) = {
            let mut t = self.tape.lock().map_err(|_| "Registrazione persa")?;
            (std::mem::take(&mut t.x), t.rate)
        };
        if x.len() < rate / 3 || rate == 0 {
            return Err("Dal microfono non è arrivato audio. Controlla che sia collegato e che Windows permetta ai programmi di usarlo.".into());
        }
        est.sort_by(|a, b| a.total_cmp(b));
        let at = if est.is_empty() { 0. } else { est[est.len() / 2] };
        let glitch = est.len() > 20 && est[est.len() * 95 / 100] - est[est.len() * 5 / 100] > 0.05;
        // Una cuffia manda la voce su uno o due canali: si usa quello che c'è
        let e = |c: usize| x.iter().map(|f| (f[c] as f64).powi(2)).sum::<f64>();
        let (a, b) = (e(0), e(1));
        let m: Vec<f32> = if b < a * 0.05 { x.iter().map(|f| f[0]).collect() } else if a < b * 0.05 { x.iter().map(|f| f[1]).collect() } else { x.iter().map(|f| 0.5 * (f[0] + f[1])).collect() };
        if m.iter().all(|v| v.abs() < 1e-5) {
            return Err("Il microfono è muto. Controlla l'interruttore sulla cuffia e il volume di ingresso in Windows.".into());
        }
        let clipped = m.iter().filter(|v| v.abs() > 0.985).count() > 40;
        Ok(Take { voice: super::dsp::resample(&m, rate, SR), at, clipped, glitch })
    }
}

/// Interruzioni dell'audio contate finora.
fn drops() -> u32 {
    #[cfg(windows)]
    return super::wasapi::DROPS.load(Relaxed);
    #[cfg(not(windows))]
    0
}
/// Il filo che la chiama cede il passo all'audio e all'interfaccia.
pub fn humble() {
    #[cfg(windows)]
    super::wasapi::humble();
}

fn ticker(s: Arc<Shared>, ui: Arc<dyn Ui>) {
    let mut idle = 0;
    loop {
        std::thread::sleep(Duration::from_millis(33));
        let (p, r) = (s.play.load(Relaxed), s.rec.load(Relaxed));
        let l = [s.out[0].get(), s.out[1].get(), s.mic.get()];
        for v in s.out.iter().chain([&s.mic]) {
            v.set(v.get() * 0.5);
        }
        if s.fail.swap(false, Relaxed) {
            s.play.store(false, Relaxed);
            ui.emit("audio-error", json!("Il dispositivo audio si è fermato. Ricollega la cuffia; se succede ancora, nelle Impostazioni scegli un altro Percorso."));
        }
        // I vecchi brani che il flusso audio ha lasciato si liberano qui
        if let Ok(mut d) = s.deck.try_lock() {
            d.1.retain(|x| Arc::strong_count(x) > 1);
        }
        // Dove si è arrivati ad ascoltare, non dove si è arrivati a preparare
        let mut pos = s.pos.get();
        if p && s.seek.get().is_nan() {
            if let Some((at, t)) = s.anchor.lock().ok().and_then(|a| *a) {
                let now = Instant::now();
                let d = if at >= now { -(at - now).as_secs_f64() } else { (now - at).as_secs_f64() };
                if d.abs() < 0.3 {
                    pos = (t + d * s.pace.get()).min(pos);
                }
            }
        }
        idle = if p || r || l.iter().any(|v| *v > 1e-3) { 0 } else { idle + 1 };
        if idle < 20 {
            ui.emit("tick", json!({ "pos": pos, "drops": drops(), "play": p, "rec": r, "l": l[0], "r": l[1], "mic": l[2], "speed": s.pace.get(), "loop": s.loops.load(Relaxed), "laps": s.laps.load(Relaxed), "lag": s.lag.get(), "ended": s.ended.swap(false, Relaxed) }));
        }
    }
}

enum Stream {
    Cpal(#[allow(dead_code)] cpal::Stream),
    #[cfg(windows)]
    Fast(#[allow(dead_code)] super::wasapi::Flow),
}
type Link = Arc<Mutex<Option<Return>>>;

fn control(rx: mpsc::Receiver<Cmd>, s: Arc<Shared>, tape: Arc<Mutex<Tape>>, ui: Arc<dyn Ui>, way: Arc<Mutex<[String; 2]>>) {
    let (mut out, mut inp): (Option<Stream>, Option<Stream>) = (None, None);
    // Richiesta che ha aperto ogni flusso e nome del dispositivo ottenuto
    let mut have: [Option<(String, Speed, String)>; 2] = [None, None];
    let same = |h: &Option<(String, Speed, String)>, name: &str, k: Speed, w: String, input: bool| -> Option<String> {
        let (n, q, real) = h.as_ref()?;
        // Per cantare serve la strada veloce, per ascoltare quella con la scorta
        let ok = n == name && !w.is_empty() && *q == k;
        // Se si usa il dispositivo predefinito, Windows può averlo cambiato nel frattempo
        (ok && (!name.is_empty() || pick("", input).is_ok_and(|d| host_name(&d) == *real))).then(|| real.clone())
    };
    // Il ritorno in cuffia passa dal flusso d'ingresso a quello d'uscita
    let mon: Link = Default::default();
    let mut stop = Arc::new(AtomicBool::new(false));
    let note = |i: usize, t: &str| {
        if let Ok(mut w) = way.lock() {
            w[i] = t.into();
        }
    };
    while let Ok(c) = rx.recv() {
        // Dopo un guasto si riapre tutto
        if s.fail.load(Relaxed) || s.broken.swap(false, Relaxed) {
            have = [None, None];
        }
        match c {
            Cmd::Out(name, k, r) => {
                if let Some(n) = same(&have[0], &name, k, way.lock().map(|w| w[0].clone()).unwrap_or_default(), false) {
                    let _ = r.send(Ok(n));
                    continue;
                }
                drop(out.take());
                have[0] = None;
                note(0, "");
                let _ = r.send(open_out(&name, k, &s, &mon).map(|(st, n, w)| {
                    out = Some(st);
                    have[0] = Some((name, k, n.clone()));
                    note(0, &w);
                    n
                }));
            }
            Cmd::In(name, k, r) => {
                if let Some(n) = name.as_ref().and_then(|n| same(&have[1], n, k, way.lock().map(|w| w[1].clone()).unwrap_or_default(), true)) {
                    let _ = r.send(Ok(n));
                    continue;
                }
                drop(inp.take());
                have[1] = None;
                note(1, "");
                stop.store(true, Relaxed);
                if let Ok(mut m) = mon.lock() {
                    *m = None;
                }
                s.mic.set(0.);
                s.lag.set(0.);
                let Some(name) = name else {
                    // Senza microfono non serve tenere la cuffia tutta per sé
                    if way.lock().is_ok_and(|w| w[0] == "esclusiva") && !s.play.load(Relaxed) {
                        drop(out.take());
                        have[0] = None;
                        note(0, "");
                    }
                    let _ = r.send(Ok(String::new()));
                    continue;
                };
                stop = Arc::new(AtomicBool::new(false));
                let _ = r.send(open_in(&name, k, &s, &tape, &ui, &mon, stop.clone()).map(|(st, n, w)| {
                    inp = Some(st);
                    have[1] = Some((name, k, n.clone()));
                    note(1, &w);
                    n
                }));
            }
        }
    }
}

#[cfg(windows)]
fn ways(k: Speed) -> Vec<super::wasapi::Way> {
    use super::wasapi::Way::*;
    match k {
        Speed::Auto => vec![Quick, Alone, Plain],
        Speed::Gentle => vec![Calm, Plain],
        Speed::Alone => vec![Alone, Quick, Plain],
        Speed::Plain => vec![Plain],
    }
}
#[cfg(windows)]
fn way_name(w: super::wasapi::Way) -> String {
    use super::wasapi::Way::*;
    match w { Quick => "veloce", Alone => "esclusiva", Plain => "normale", Calm => "ascolto" }.into()
}

fn pick(name: &str, input: bool) -> Res<cpal::Device> {
    let h = cpal::default_host();
    let l: Vec<cpal::Device> = if input { h.input_devices().map(|d| d.collect()) } else { h.output_devices().map(|d| d.collect()) }.unwrap_or_default();
    if let Some(d) = l.into_iter().find(|d| !name.is_empty() && host_name(d) == name) {
        return Ok(d);
    }
    if input { h.default_input_device() } else { h.default_output_device() }.ok_or_else(|| if input { "Nessun microfono trovato. Collega la cuffia e riprova.".into() } else { "Nessuna uscita audio trovata.".into() })
}

fn open_out(name: &str, k: Speed, s: &Arc<Shared>, mon: &Link) -> Res<(Stream, String, String)> {
    #[cfg(windows)]
    {
        let (a, m, f) = (s.clone(), mon.clone(), s.clone());
        if let Ok(x) = super::wasapi::output(name, ways(k), move |rate| player(a, m, rate), move || { f.fail.store(true, Relaxed); f.broken.store(true, Relaxed) }) {
            let (n, w) = (x.name.clone(), way_name(x.way));
            return Ok((Stream::Fast(x), n, w));
        }
    }
    let _ = k;
    let d = pick(name, false)?;
    let c = d.default_output_config().ctx("L'uscita audio non risponde")?;
    let st = match c.sample_format() {
        SampleFormat::F32 => out_stream::<f32>(&d, &c, s, mon),
        SampleFormat::I16 => out_stream::<i16>(&d, &c, s, mon),
        SampleFormat::I32 => out_stream::<i32>(&d, &c, s, mon),
        SampleFormat::U16 => out_stream::<u16>(&d, &c, s, mon),
        f => Err(format!("Formato audio non gestito: {f}")),
    }?;
    st.play().ctx("L'uscita audio non parte")?;
    Ok((Stream::Cpal(st), host_name(&d), "normale".into()))
}

fn out_stream<T: SizedSample + FromSample<f32> + Send + 'static>(d: &cpal::Device, c: &cpal::SupportedStreamConfig, s: &Arc<Shared>, mon: &Link) -> Res<cpal::Stream> {
    let ch = c.channels() as usize;
    let mut h = player(s.clone(), mon.clone(), c.sample_rate().0 as usize);
    let mut x: Vec<[f32; 2]> = vec![[0.; 2]; 8192];
    let f = s.clone();
    d.build_output_stream(
        &c.config(),
        move |o: &mut [T], info: &cpal::OutputCallbackInfo| {
            let ts = info.timestamp();
            let at = Instant::now() + ts.playback.duration_since(&ts.callback).unwrap_or_default();
            let n = o.len() / ch;
            if x.len() < n {
                x.resize(n, [0.; 2]);
            }
            h(&mut x[..n], at);
            for (fr, [l, r]) in o.chunks_exact_mut(ch).zip(&x) {
                match ch {
                    1 => fr[0] = T::from_sample(0.5 * (l + r)),
                    _ => {
                        fr[0] = T::from_sample(*l);
                        fr[1] = T::from_sample(*r);
                        fr[2..].fill(T::EQUILIBRIUM);
                    }
                }
            }
        },
        move |_| { f.fail.store(true, Relaxed); f.broken.store(true, Relaxed) },
        None,
    )
    .ctx("L'uscita audio non si apre")
}

/// Il ritorno del microfono in cuffia: tiene la scorta più piccola possibile.
///
/// Microfono e cuffia hanno due orologi diversi e consegnano a blocchi. La scorta si misura e si
/// corregge leggendo appena più in fretta o più piano, senza tagli che si sentirebbero.
struct Return {
    c: rtrb::Consumer<f32>,
    rate: f64,
    /// Campioni letti finora, e a che istante il microfono ha raccolto il campione `cap.0`
    used: u64,
    cap: Arc<(AtomicU64, F64)>,
    margin: f64,
    low: f64,
    seen: f64,
    nudge: f64,
    age: u32,
    f: f64,
    m: [f32; 4],
}
impl Return {
    fn new(c: rtrb::Consumer<f32>, rate: usize, cap: Arc<(AtomicU64, F64)>) -> Self {
        Return { c, rate: rate as f64, used: 0, cap, margin: 0.001, low: f64::MAX, seen: 0., nudge: 0., age: 0, f: 0., m: [0.; 4] }
    }
    fn drop_all_but(&mut self, keep: usize) {
        let n = self.c.slots();
        if n > keep {
            if let Ok(k) = self.c.read_chunk(n - keep) {
                k.commit_all();
                self.used += (n - keep) as u64;
            }
        }
    }
    /// Prima di un blocco di `n` campioni a `rate`, che si sentirà all'istante `at`. Rende il ritardo in ms.
    fn begin(&mut self, n: usize, rate: f64, at: f64) -> f32 {
        let need = n as f64 * self.rate / rate + 3.;
        if self.c.slots() as f64 > need + self.rate * 0.03 {
            self.drop_all_but((need + self.margin * self.rate) as usize);
        }
        let lag = at - (self.cap.1.get() + (self.used as f64 - self.cap.0.load(Relaxed) as f64) / self.rate);
        (lag * 1000.) as f32
    }
    #[inline]
    fn next(&mut self, rate: f64) -> f32 {
        self.f += self.rate / rate * (1. + self.nudge);
        while self.f >= 1. {
            match self.c.pop() {
                Ok(v) => {
                    self.f -= 1.;
                    self.used += 1;
                    self.m = [self.m[1], self.m[2], self.m[3], v];
                }
                Err(_) => {
                    // Finita la scorta: si sfuma e la prossima volta se ne tiene un po' di più
                    self.f = 0.999;
                    self.low = -1.;
                    self.m = [self.m[1], self.m[2], self.m[3], self.m[3] * 0.98];
                    break;
                }
            }
        }
        let [a, b, c, d] = self.m;
        let (m, n, f) = (0.5 * (c - a), 0.5 * (d - b), self.f.min(1.) as f32);
        ((2. * b - 2. * c + m + n) * f + (-3. * b + 3. * c - 2. * m - n)) * f * f + m * f + b
    }
    fn end(&mut self, n: usize, rate: f64) {
        self.age = self.age.saturating_add(1);
        if self.low < 0. {
            self.low = f64::MAX;
            if self.age > 60 {
                self.margin = (self.margin + 0.001).min(0.015);
            }
            self.nudge = -0.004;
            self.seen = 0.;
            return;
        }
        self.low = self.low.min(self.c.slots() as f64 / self.rate);
        self.seen += n as f64 / rate;
        if self.seen > 0.25 {
            self.nudge = ((self.low - self.margin) * 1.5).clamp(-0.004, 0.004);
            self.low = f64::MAX;
            self.seen = 0.;
        }
    }
}

/// Riempie i blocchi per la cuffia: base, voci, conteggio e ritorno del microfono.
/// Riceve anche l'istante in cui il blocco si sentirà.
fn player(s: Arc<Shared>, mon: Link, rate: usize) -> Box<dyn FnMut(&mut [[f32; 2]], Instant) + Send> {
    let rate = rate as f64;
    let step = SR as f64 / rate;
    let mut deck: Arc<Deck> = Default::default();
    let mut ver = u32::MAX;
    let mut g = [0f32; 4];
    let mut fade = 0f32;
    let mut rev: Vec<Reverb> = SPACES.iter().map(|x| Reverb::at(x, rate as usize)).collect();
    let (mut mg, mut mr) = (0f32, 0f32);
    Box::new(
        move |o: &mut [[f32; 2]], at: Instant| {
            let v = s.ver.load(Relaxed);
            if v != ver {
                if let Ok(d) = s.deck.try_lock() {
                    deck = d.0.clone();
                    ver = v;
                }
            }
            let mut pos = s.pos.get();
            let k = s.seek.get();
            if !k.is_nan() {
                pos = k;
                s.seek.set(f64::NAN);
                fade = 0.;
            }
            let play = s.play.load(Relaxed);
            let (len, from, speed) = (deck.end(), deck.from, deck.speed);
            let (h0, h1) = (s.hush[0].get(), s.hush[1].get());
            if play {
                if let Ok(mut a) = s.anchor.try_lock() {
                    if s.play.load(Relaxed) {
                        *a = Some((at, pos));
                    }
                }
            }
            let (gate, beat) = (s.gate.get(), s.beat.get());
            let mut mc = mon.try_lock().ok();
            let mut mc = mc.as_mut().and_then(|m| m.as_mut());
            if let Some(m) = mc.as_mut() {
                let l = m.begin(o.len(), rate, at.saturating_duration_since(s.zero).as_secs_f64());
                if (0. ..1000.).contains(&l) {
                    let k = s.lag.get();
                    s.lag.set(if k > 0. { k + (l - k) * 0.05 } else { l });
                }
            }
            let rev = &mut rev[s.mon_space.load(Relaxed) as usize % SPACES.len()];
            let (want, wrev) = (if s.quiet.load(Relaxed) { 0. } else { s.mon.get() }, s.mon_rev.get());
            let (mut pl, mut pr) = (0f32, 0f32);
            for fr in o.iter_mut() {
                let (mut l, mut r) = (0f32, 0f32);
                fade += (if play { 1. } else { 0. } - fade) * 0.004;
                if fade > 1e-4 {
                    if pos < gate {
                        // Conteggio: un tocco per battito, più acuto sul primo
                        let left = gate - pos;
                        let n = (left / beat).ceil();
                        let t = (n * beat - left) as f32;
                        if t < 0.05 {
                            let hz = if n as i64 % 4 == 0 { 1760. } else { 1320. };
                            l = (t * hz * std::f32::consts::TAU).sin() * (-t * 90.).exp() * 0.35;
                            r = l;
                        }
                    } else {
                        let p = ((pos - from) / speed * SR as f64).max(0.);
                        let i = p as usize;
                        let still = pos >= h0 && pos < h1;
                        let f = (p - i as f64) as f32;
                        for (q, t) in deck.t.iter().enumerate() {
                            g[q] += (if still && q > 1 { 0. } else { s.gain[q].get() } - g[q]) * 0.002;
                            let Some(t) = t else { continue };
                            if i == 0 || i + 2 >= t.len() || g[q] < 1e-5 {
                                continue;
                            }
                            let h = |x: &[f32]| {
                                let (a, b, c, d) = (x[i - 1], x[i], x[i + 1], x[i + 2]);
                                let (m, n) = (0.5 * (c - a), 0.5 * (d - b));
                                ((2. * b - 2. * c + m + n) * f + (-3. * b + 3. * c - 2. * m - n)) * f * f + m * f + b
                            };
                            l += h(&t.l) * g[q];
                            r += h(&t.r) * g[q];
                        }
                    }
                    l *= fade;
                    r *= fade;
                }
                if play {
                    pos += step / SR as f64 * speed;
                }
                mg += (want - mg) * 0.001;
                mr += (wrev - mr) * 0.001;
                if let Some(m) = mc.as_mut() {
                    let v = m.next(rate) * mg;
                    if mg > 1e-4 {
                        let (a, b) = rev.run(v);
                        l += v + a * mr;
                        r += v + b * mr;
                    }
                }
                // Protezione morbida: più fader al massimo non devono gracchiare
                let soft = |x: f32| if x.abs() < 0.8 { x } else { x.signum() * (0.8 + 0.2 * ((x.abs() - 0.8) / 0.2).tanh()) };
                (l, r) = (soft(l), soft(r));
                pl = pl.max(l.abs());
                pr = pr.max(r.abs());
                *fr = [l, r];
            }
            if let Some(m) = mc.as_mut() {
                m.end(o.len(), rate);
            }
            if play && pos >= len && deck.again {
                // Le tracce cominciano e finiscono sfumate: il salto non si sente
                pos = from;
                s.laps.fetch_add(1, Relaxed);
            } else if play && pos >= len && !deck.is_empty() {
                pos = len;
                s.play.store(false, Relaxed);
                s.ended.store(true, Relaxed);
            }
            s.pos.set(pos);
            s.out[0].set(s.out[0].get().max(pl));
            s.out[1].set(s.out[1].get().max(pr));
        },
    )
}

/// Le tre code che partono dal microfono: registrazione, tempi, ritorno in cuffia.
struct Ear {
    s: Arc<Shared>,
    px: rtrb::Producer<[f32; 2]>,
    pm: rtrb::Producer<Meta>,
    pn: rtrb::Producer<f32>,
    cap: Arc<(AtomicU64, F64)>,
    n: u64,
    k: u64,
}
impl Ear {
    fn hear(&mut self, x: impl Iterator<Item = [f32; 2]>, at: Instant) {
        let _ = self.pm.push((self.n, at));
        self.cap.0.store(self.k, Relaxed);
        self.cap.1.set(at.saturating_duration_since(self.s.zero).as_secs_f64());
        let mut pk = 0f32;
        for [a, b] in x {
            pk = pk.max(a.abs()).max(b.abs());
            // Se la coda è piena il conteggio avanza lo stesso: la ripresa non slitta
            if self.px.push([a, b]).is_ok() {
                self.n += 1;
            }
            if self.pn.push(if a.abs() > b.abs() { a } else { b }).is_ok() {
                self.k += 1;
            }
        }
        self.s.mic.set(self.s.mic.get().max(pk));
    }
}
fn ear(rate: usize, s: &Arc<Shared>, tape: &Arc<Mutex<Tape>>, ui: &Arc<dyn Ui>, mon: &Link, stop: Arc<AtomicBool>) -> Ear {
    let (px, cx) = rtrb::RingBuffer::<[f32; 2]>::new(rate * 2);
    let (pm, cm) = rtrb::RingBuffer::<Meta>::new(4096);
    let (pn, cn) = rtrb::RingBuffer::<f32>::new(rate / 2);
    let cap = Arc::new((AtomicU64::new(0), F64(AtomicU64::new(0))));
    if let Ok(mut m) = mon.lock() {
        *m = Some(Return::new(cn, rate, cap.clone()));
    }
    if let Ok(mut t) = tape.lock() {
        *t = Tape { rate, ..Default::default() };
    }
    let (a, tape, ui) = (s.clone(), tape.clone(), ui.clone());
    std::thread::spawn(move || listen(cx, cm, rate, a, tape, ui, stop));
    Ear { s: s.clone(), px, pm, pn, cap, n: 0, k: 0 }
}

fn open_in(name: &str, k: Speed, s: &Arc<Shared>, tape: &Arc<Mutex<Tape>>, ui: &Arc<dyn Ui>, mon: &Link, stop: Arc<AtomicBool>) -> Res<(Stream, String, String)> {
    #[cfg(windows)]
    {
        let (a, t, u, m, q, f) = (s.clone(), tape.clone(), ui.clone(), mon.clone(), stop.clone(), s.clone());
        let make = move |rate: usize| -> super::wasapi::Take {
            let mut e = ear(rate, &a, &t, &u, &m, q);
            Box::new(move |x: &[[f32; 2]], at: Instant| e.hear(x.iter().copied(), at))
        };
        if let Ok(x) = super::wasapi::input(name, ways(k), make, move || { f.fail.store(true, Relaxed); f.broken.store(true, Relaxed) }) {
            let (n, w) = (x.name.clone(), way_name(x.way));
            return Ok((Stream::Fast(x), n, w));
        }
    }
    let _ = k;
    let d = pick(name, true)?;
    let c = d.default_input_config().ctx("Il microfono non risponde. In Windows controlla Impostazioni, Privacy, Microfono")?;
    let e = ear(c.sample_rate().0 as usize, s, tape, ui, mon, stop);
    let st = match c.sample_format() {
        SampleFormat::F32 => in_stream::<f32>(&d, &c, s, e),
        SampleFormat::I16 => in_stream::<i16>(&d, &c, s, e),
        SampleFormat::I32 => in_stream::<i32>(&d, &c, s, e),
        SampleFormat::U16 => in_stream::<u16>(&d, &c, s, e),
        f => Err(format!("Formato del microfono non gestito: {f}")),
    }?;
    st.play().ctx("Il microfono non parte")?;
    Ok((Stream::Cpal(st), host_name(&d), "normale".into()))
}

fn in_stream<T: SizedSample + Send + 'static>(d: &cpal::Device, c: &cpal::SupportedStreamConfig, s: &Arc<Shared>, mut e: Ear) -> Res<cpal::Stream>
where
    f32: FromSample<T>,
{
    let ch = c.channels() as usize;
    let f = s.clone();
    d.build_input_stream(
        &c.config(),
        move |x: &[T], info: &cpal::InputCallbackInfo| {
            let now = Instant::now();
            let ts = info.timestamp();
            let lat = ts.callback.duration_since(&ts.capture).unwrap_or_default();
            e.hear(x.chunks_exact(ch).map(|fr| { let a = f32::from_sample(fr[0]); [a, if ch > 1 { f32::from_sample(fr[1]) } else { a }] }), now.checked_sub(lat).unwrap_or(now));
        },
        move |_| { f.fail.store(true, Relaxed); f.broken.store(true, Relaxed) },
        None,
    )
    .ctx("Il microfono non si apre")
}

/// Raccoglie la registrazione e segue l'intonazione dal vivo.
fn listen(mut cx: rtrb::Consumer<[f32; 2]>, mut cm: rtrb::Consumer<Meta>, rate: usize, s: Arc<Shared>, tape: Arc<Mutex<Tape>>, ui: Arc<dyn Ui>, stop: Arc<AtomicBool>) {
    let win = rate * 46 / 1000;
    let mut last: Vec<f32> = vec![];
    let (mut n, mut start) = (0u64, None::<u64>);
    let mut said = Instant::now();
    while !stop.load(Relaxed) {
        std::thread::sleep(Duration::from_millis(8));
        let rec = s.rec.load(Relaxed);
        let mut new = vec![];
        while let Ok(v) = cx.pop() {
            new.push(v);
        }
        if rec && start.is_none() {
            start = Some(n);
        }
        if !rec {
            start = None;
        }
        n += new.len() as u64;
        last.extend(new.iter().map(|f| if f[0].abs() > f[1].abs() { f[0] } else { f[1] }));
        if last.len() > win {
            last.drain(..last.len() - win);
        }
        let anchor = s.anchor.lock().ok().and_then(|a| *a);
        let mut est = vec![];
        while let Ok((i, t)) = cm.pop() {
            if let (Some(a), Some(b)) = (anchor, start) {
                let at = if t >= a.0 { a.1 + (t - a.0).as_secs_f64() } else { a.1 - (a.0 - t).as_secs_f64() };
                est.push(at - (i as f64 - b as f64) / rate as f64);
            }
        }
        if rec {
            if let Ok(mut t) = tape.lock() {
                t.x.extend(new);
                t.at.extend(est);
            }
        }
        if last.len() == win && said.elapsed() > Duration::from_millis(28) {
            said = Instant::now();
            if last.iter().fold(0f32, |m, v| m.max(v.abs())) > 0.006 {
                if let Some((m, c)) = pitch::yin(&last, rate) {
                    // Il punto del brano che chi canta sta ascoltando
                    let t = anchor.map(|a| a.1 + s.pace.get() * if said >= a.0 { (said - a.0).as_secs_f64() } else { -(a.0 - said).as_secs_f64() });
                    ui.emit("nota", json!({ "t": t, "m": m, "c": c }));
                }
            }
        }
    }
}

/// Brano di prova per misurare il ritardo: colpi secchi a intervalli irregolari.
pub fn probe() -> (Stereo, Vec<f64>) {
    let at = [0.6, 1.1, 1.75, 2.2, 2.95, 3.5, 3.9, 4.65];
    let mut x = vec![0f32; SR * 5 + SR / 2];
    for t in at {
        let k = (t * SR as f64) as usize;
        for i in 0..SR / 50 {
            let u = i as f32 / SR as f32;
            x[k + i] += (std::f32::consts::TAU * (2500. - 40_000. * u) * u).sin() * (-u * 220.).exp() * 0.8;
        }
    }
    (Stereo::from_mono(&x), at.to_vec())
}
/// Ritardo (ms) tra la prova e la sua registrazione; `None` se i colpi non si sentono.
pub fn measure(t: &Take) -> Option<f32> {
    let (p, at) = probe();
    let tpl: Vec<f32> = p.l[(at[0] * SR as f64) as usize..][..SR / 100].to_vec();
    let mut found = vec![];
    for a in at {
        // Da 60 ms prima a 400 ms dopo: comprende anche le cuffie Bluetooth
        let c = (a - t.at) * SR as f64;
        let (from, to) = (c - 0.06 * SR as f64, c + 0.4 * SR as f64);
        if from < 0. || to as usize + tpl.len() >= t.voice.len() {
            continue;
        }
        let v: Vec<f32> = (from as usize..to as usize).map(|i| t.voice[i..i + tpl.len()].iter().zip(&tpl).map(|(a, b)| a * b).sum::<f32>().abs()).collect();
        let (k, m) = v.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
        let avg = v.iter().sum::<f32>() / v.len() as f32;
        if *m > avg * 6. {
            // Il primo arrivo forte, non l'eco
            let k = v.iter().position(|x| *x > m * 0.7).map_or(k, |f| (f..(f + 60).min(v.len())).max_by(|a, b| v[*a].total_cmp(&v[*b])).unwrap_or(k));
            found.push((k as f64 + from.floor() - c) as f32 / SR as f32 * 1000.);
        }
    }
    if found.len() < 4 {
        return None;
    }
    let m = super::dsp::median(&mut found);
    (found.iter().filter(|f| (**f - m).abs() < 4.).count() * 2 >= found.len()).then_some(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Microfono e cuffia con blocchi, frequenze e orologi diversi: il ritorno resta pulito e breve.
    #[test]
    fn ritorno_in_cuffia_breve_e_pulito() {
        for (ri, ro, bi, bo, drift, max) in [(48000., 48000., 120, 120, 1., 3.), (48000., 48000., 128, 128, 1.0003, 4.), (44100., 48000., 441, 144, 0.9998, 6.), (48000., 48000., 480, 480, 1., 12.), (16000., 48000., 160, 480, 1., 12.)] {
            let (mut p, c) = rtrb::RingBuffer::<f32>::new(48000);
            let cap = Arc::new((AtomicU64::new(0), F64(AtomicU64::new(0))));
            let mut r = Return::new(c, ri as usize, cap.clone());
            let (mut ti, mut to, mut k, mut out, mut lag) = (0f64, 0.0013f64, 0u64, vec![], 0f32);
            while to < 12. {
                let (ei, eo) = (ti + bi as f64 / (ri * drift), to + bo as f64 / ro);
                if ei <= to {
                    // Un blocco del microfono arriva quando è pieno
                    cap.0.store(k, Relaxed);
                    cap.1.set(ti);
                    for i in 0..bi {
                        let _ = p.push((std::f64::consts::TAU * 220. * (ti + i as f64 / (ri * drift))).sin() as f32 * 0.5);
                        k += 1;
                    }
                    ti = ei;
                } else {
                    lag = r.begin(bo, ro, to + 2. * bo as f64 / ro);
                    for _ in 0..bo {
                        out.push(r.next(ro));
                    }
                    r.end(bo, ro);
                    to = eo;
                }
            }
            let y = &out[out.len() - 4 * ro as usize..];
            // Un seno resta un seno: gli scatti si vedono nella seconda differenza
            let w = std::f32::consts::TAU * 220. / ro as f32;
            let worst = y.windows(3).map(|v| (v[2] - 2. * v[1] + v[0]).abs()).fold(0f32, f32::max);
            assert!(worst < 0.5 * w * w * 1.6 + 2e-3, "{ri}/{ro} blocchi {bi}/{bo}: scatto {worst}");
            let min = (bi as f64 / ri + 2. * bo as f64 / ro) as f32 * 1000.;
            eprintln!("{ri}/{ro} blocchi {bi}/{bo}: {lag:.1} ms (minimo teorico {min:.1})");
            assert!(lag < min + max && lag > min * 0.9, "{lag}");
        }
    }
    #[test]
    fn misura_il_ritardo_dell_apparecchio() {
        let (p, _) = probe();
        let mut v = vec![0f32; (0.037 * SR as f32) as usize];
        v.extend(p.l.iter().map(|x| x * 0.05));
        for (i, x) in v.iter_mut().enumerate() {
            *x += ((i * 7919) % 1000) as f32 / 1000. * 0.004 - 0.002;
        }
        let m = measure(&Take { voice: v, at: 0., clipped: false, glitch: false }).unwrap();
        assert!((m - 37.).abs() < 0.5, "{m}");
        assert!(measure(&Take { voice: vec![0.001; SR * 6], at: 0., clipped: false, glitch: false }).is_none());
    }
}
