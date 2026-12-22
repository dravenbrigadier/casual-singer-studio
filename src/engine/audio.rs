//! Cuffie e microfono: riproduzione a più tracce e registrazione allineata alla base.
//!
//! La sincronia non si affida alla fortuna: per ogni blocco si conosce l'istante in cui la base si
//! sente in cuffia e quello in cui il microfono ha raccolto la voce. La differenza dà la posizione
//! esatta della ripresa nel brano; resta da misurare solo il ritardo proprio dell'apparecchio.
use super::{dsp::Stereo, fx::Reverb, pitch, Ctx, Res, Ui, SR};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use serde_json::json;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default, Clone)]
pub struct Deck {
    /// Base, voce originale, la mia voce, cori
    pub t: [Option<Arc<Stereo>>; 4],
}
impl Deck {
    pub fn len(&self) -> usize {
        self.t.iter().flatten().map(|s| s.len()).max().unwrap_or(0)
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
    deck: Mutex<(Arc<Deck>, Arc<Deck>)>, // attuale e precedente: la memoria non si libera nel tempo reale
    ver: AtomicU32,
    gain: [F32; 4],
    mon: F32,
    mon_rev: F32,
    pos: F64,
    seek: F64, // NaN = nessuno
    gate: F64, // prima di questo punto si sente solo il conteggio
    beat: F64,
    play: AtomicBool,
    ended: AtomicBool,
    /// "Alle ore X si sentiva il punto Y del brano"
    anchor: Mutex<Option<(Instant, f64)>>,
    out: [F32; 2],
    mic: F32,
    rec: AtomicBool,
    fail: AtomicBool,
}

enum Cmd {
    Out(String, mpsc::Sender<Res<String>>),
    In(Option<String>, mpsc::Sender<Res<String>>),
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
            ver: AtomicU32::new(0),
            gain: [F32::new(), F32::new(), F32::new(), F32::new()],
            mon: F32::new(),
            mon_rev: F32::new(),
            pos: F64(AtomicU64::new(0)),
            seek: F64(AtomicU64::new(f64::NAN.to_bits())),
            gate: F64(AtomicU64::new(f64::NEG_INFINITY.to_bits())),
            beat: F64(AtomicU64::new(0.5f64.to_bits())),
            play: AtomicBool::new(false),
            ended: AtomicBool::new(false),
            anchor: Mutex::new(None),
            out: [F32::new(), F32::new()],
            mic: F32::new(),
            rec: AtomicBool::new(false),
            fail: AtomicBool::new(false),
        });
        for (g, v) in s.gain.iter().zip([1., 0., 1., 1.]) {
            g.set(v);
        }
        let tape = Arc::new(Mutex::new(Tape::default()));
        let (tx, rx) = mpsc::channel();
        let (a, b, u) = (s.clone(), tape.clone(), ui.clone());
        // I flussi audio vivono tutti in questo filo: su Windows non si possono spostare
        std::thread::spawn(move || control(rx, a, b, u));
        let a = s.clone();
        std::thread::spawn(move || ticker(a, ui));
        Audio { s, tx: Mutex::new(tx), tape }
    }
    fn ask(&self, f: impl FnOnce(mpsc::Sender<Res<String>>) -> Cmd) -> Res<String> {
        let (t, r) = mpsc::channel();
        self.tx.lock().map_err(|_| "Audio fermo")?.send(f(t)).map_err(|_| "Audio fermo")?;
        r.recv_timeout(Duration::from_secs(12)).map_err(|_| "Il dispositivo audio non risponde.".to_string())?
    }
    pub fn output(&self, name: &str) -> Res<String> {
        self.ask(|t| Cmd::Out(name.into(), t))
    }
    pub fn input(&self, name: Option<&str>) -> Res<String> {
        self.ask(|t| Cmd::In(name.map(|s| s.into()), t))
    }
    pub fn load(&self, d: Deck) {
        if let Ok(mut g) = self.s.deck.lock() {
            let old = std::mem::replace(&mut g.0, Arc::new(d));
            g.1 = old;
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
    pub fn monitor(&self, g: f32, rev: f32) {
        self.s.mon.set(g);
        self.s.mon_rev.set(rev);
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
            ui.emit("audio-error", json!("Il dispositivo audio si è scollegato. Ricollegalo e scegli di nuovo le cuffie nelle Impostazioni."));
        }
        idle = if p || r || l.iter().any(|v| *v > 1e-3) { 0 } else { idle + 1 };
        if idle < 20 {
            ui.emit("tick", json!({ "pos": s.pos.get(), "play": p, "rec": r, "l": l[0], "r": l[1], "mic": l[2], "ended": s.ended.swap(false, Relaxed) }));
        }
    }
}

fn control(rx: mpsc::Receiver<Cmd>, s: Arc<Shared>, tape: Arc<Mutex<Tape>>, ui: Arc<dyn Ui>) {
    let (mut out, mut inp): (Option<cpal::Stream>, Option<cpal::Stream>) = (None, None);
    // Il ritorno in cuffia passa dal flusso d'ingresso a quello d'uscita
    let mon: Arc<Mutex<Option<(rtrb::Consumer<f32>, usize)>>> = Default::default();
    let stop: Arc<Mutex<Arc<AtomicBool>>> = Default::default();
    let _keep = (&out, &inp);
    while let Ok(c) = rx.recv() {
        match c {
            Cmd::Out(name, r) => {
                out = None;
                let _ = r.send(open_out(&name, &s, &mon).map(|(st, n)| {
                    out = Some(st);
                    n
                }));
            }
            Cmd::In(name, r) => {
                inp = None;
                if let Ok(g) = stop.lock() {
                    g.store(true, Relaxed);
                }
                s.mic.set(0.);
                let Some(name) = name else {
                    let _ = r.send(Ok(String::new()));
                    continue;
                };
                let flag = Arc::new(AtomicBool::new(false));
                if let Ok(mut g) = stop.lock() {
                    *g = flag.clone();
                }
                let _ = r.send(open_in(&name, &s, &tape, &ui, &mon, flag).map(|(st, n)| {
                    inp = Some(st);
                    n
                }));
            }
        }
    }
    drop((out, inp));
}

fn pick(name: &str, input: bool) -> Res<cpal::Device> {
    let h = cpal::default_host();
    let l: Vec<cpal::Device> = if input { h.input_devices().map(|d| d.collect()) } else { h.output_devices().map(|d| d.collect()) }.unwrap_or_default();
    if let Some(d) = l.into_iter().find(|d| !name.is_empty() && host_name(d) == name) {
        return Ok(d);
    }
    if input { h.default_input_device() } else { h.default_output_device() }.ok_or_else(|| if input { "Nessun microfono trovato. Collega la cuffia e riprova.".into() } else { "Nessuna uscita audio trovata.".into() })
}

fn open_out(name: &str, s: &Arc<Shared>, mon: &Arc<Mutex<Option<(rtrb::Consumer<f32>, usize)>>>) -> Res<(cpal::Stream, String)> {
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
    Ok((st, host_name(&d)))
}

fn out_stream<T: SizedSample + FromSample<f32> + Send + 'static>(d: &cpal::Device, c: &cpal::SupportedStreamConfig, s: &Arc<Shared>, mon: &Arc<Mutex<Option<(rtrb::Consumer<f32>, usize)>>>) -> Res<cpal::Stream> {
    let (ch, rate) = (c.channels() as usize, c.sample_rate().0 as f64);
    let (s, mon, f) = (s.clone(), mon.clone(), s.clone());
    let step = SR as f64 / rate;
    let mut deck: Arc<Deck> = Default::default();
    let mut ver = u32::MAX;
    let mut g = [0f32; 4];
    let mut fade = 0f32;
    let mut rev = Reverb::new("piastra");
    let (mut mg, mut m0, mut m1, mut mf) = (0f32, 0f32, 0f32, 0f64);
    d.build_output_stream(
        &c.config(),
        move |o: &mut [T], info: &cpal::OutputCallbackInfo| {
            let now = Instant::now();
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
            let len = deck.len() as f64 / SR as f64;
            if play {
                let ts = info.timestamp();
                let lat = ts.playback.duration_since(&ts.callback).unwrap_or_default();
                if let Ok(mut a) = s.anchor.try_lock() {
                    if s.play.load(Relaxed) {
                        *a = Some((now + lat, pos));
                    }
                }
            }
            let (gate, beat) = (s.gate.get(), s.beat.get());
            let mut mc = mon.try_lock().ok();
            let mut mc = mc.as_mut().and_then(|m| m.as_mut());
            if let Some((c, _)) = mc.as_mut() {
                // Il ritorno in cuffia non deve accumulare ritardo
                let keep = o.len() / ch * 2 + 256;
                let n = c.slots();
                if n > keep * 2 {
                    if let Ok(k) = c.read_chunk(n - keep) {
                        k.commit_all();
                    }
                }
            }
            let (want, wrev) = (s.mon.get(), s.mon_rev.get());
            let (mut pl, mut pr) = (0f32, 0f32);
            for fr in o.chunks_exact_mut(ch) {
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
                        let p = pos * SR as f64;
                        let i = p as usize;
                        let f = (p - i as f64) as f32;
                        for (q, t) in deck.t.iter().enumerate() {
                            g[q] += (s.gain[q].get() - g[q]) * 0.002;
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
                    pos += step / SR as f64;
                }
                mg += (want - mg) * 0.001;
                if let Some((c, mr)) = mc.as_mut() {
                    mf += *mr as f64 / rate;
                    while mf >= 1. {
                        mf -= 1.;
                        m0 = m1;
                        m1 = c.pop().unwrap_or(m1 * 0.99);
                    }
                    if mg > 1e-4 {
                        let v = (m0 + (m1 - m0) * mf as f32) * mg;
                        let (a, b) = rev.run(v);
                        l += v + a * wrev;
                        r += v + b * wrev;
                    }
                }
                // Protezione morbida: più fader al massimo non devono gracchiare
                let soft = |x: f32| if x.abs() < 0.8 { x } else { x.signum() * (0.8 + 0.2 * ((x.abs() - 0.8) / 0.2).tanh()) };
                (l, r) = (soft(l), soft(r));
                pl = pl.max(l.abs());
                pr = pr.max(r.abs());
                match ch {
                    1 => fr[0] = T::from_sample(0.5 * (l + r)),
                    _ => {
                        fr[0] = T::from_sample(l);
                        fr[1] = T::from_sample(r);
                        fr[2..].fill(T::EQUILIBRIUM);
                    }
                }
            }
            if play && pos >= len && len > 0. {
                pos = len;
                s.play.store(false, Relaxed);
                s.ended.store(true, Relaxed);
            }
            s.pos.set(pos);
            s.out[0].set(s.out[0].get().max(pl));
            s.out[1].set(s.out[1].get().max(pr));
        },
        move |_| f.fail.store(true, Relaxed),
        None,
    )
    .ctx("L'uscita audio non si apre")
}

fn open_in(name: &str, s: &Arc<Shared>, tape: &Arc<Mutex<Tape>>, ui: &Arc<dyn Ui>, mon: &Arc<Mutex<Option<(rtrb::Consumer<f32>, usize)>>>, stop: Arc<AtomicBool>) -> Res<(cpal::Stream, String)> {
    let d = pick(name, true)?;
    let c = d.default_input_config().ctx("Il microfono non risponde. In Windows controlla Impostazioni, Privacy, Microfono")?;
    let rate = c.sample_rate().0 as usize;
    let (px, cx) = rtrb::RingBuffer::<[f32; 2]>::new(rate * 2);
    let (pm, cm) = rtrb::RingBuffer::<Meta>::new(4096);
    let (pn, cn) = rtrb::RingBuffer::<f32>::new(rate / 2);
    let st = match c.sample_format() {
        SampleFormat::F32 => in_stream::<f32>(&d, &c, s, px, pm, pn),
        SampleFormat::I16 => in_stream::<i16>(&d, &c, s, px, pm, pn),
        SampleFormat::I32 => in_stream::<i32>(&d, &c, s, px, pm, pn),
        SampleFormat::U16 => in_stream::<u16>(&d, &c, s, px, pm, pn),
        f => Err(format!("Formato del microfono non gestito: {f}")),
    }?;
    st.play().ctx("Il microfono non parte")?;
    if let Ok(mut m) = mon.lock() {
        *m = Some((cn, rate));
    }
    if let Ok(mut t) = tape.lock() {
        *t = Tape { rate, ..Default::default() };
    }
    let (s, tape, ui) = (s.clone(), tape.clone(), ui.clone());
    std::thread::spawn(move || listen(cx, cm, rate, s, tape, ui, stop));
    Ok((st, host_name(&d)))
}

fn in_stream<T: SizedSample + Send + 'static>(d: &cpal::Device, c: &cpal::SupportedStreamConfig, s: &Arc<Shared>, mut px: rtrb::Producer<[f32; 2]>, mut pm: rtrb::Producer<Meta>, mut pn: rtrb::Producer<f32>) -> Res<cpal::Stream>
where
    f32: FromSample<T>,
{
    let ch = c.channels() as usize;
    let (s, f) = (s.clone(), s.clone());
    let mut n = 0u64;
    d.build_input_stream(
        &c.config(),
        move |x: &[T], info: &cpal::InputCallbackInfo| {
            let now = Instant::now();
            let ts = info.timestamp();
            let lat = ts.callback.duration_since(&ts.capture).unwrap_or_default();
            let _ = pm.push((n, now.checked_sub(lat).unwrap_or(now)));
            let mut pk = 0f32;
            for fr in x.chunks_exact(ch) {
                let a = f32::from_sample(fr[0]);
                let b = if ch > 1 { f32::from_sample(fr[1]) } else { a };
                pk = pk.max(a.abs()).max(b.abs());
                // Se la coda è piena il conteggio avanza lo stesso: la ripresa non slitta
                if px.push([a, b]).is_ok() {
                    n += 1;
                }
                let _ = pn.push(if a.abs() > b.abs() { a } else { b });
            }
            s.mic.set(s.mic.get().max(pk));
        },
        move |_| f.fail.store(true, Relaxed),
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
                    let t = anchor.map(|a| a.1 + if said >= a.0 { (said - a.0).as_secs_f64() } else { -(a.0 - said).as_secs_f64() });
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
