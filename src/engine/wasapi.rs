//! Cuffia e microfono a bassa latenza su Windows, senza driver aggiuntivi.
//!
//! Tre strade, dalla più gentile alla più diretta: condivisa a blocchi piccoli (IAudioClient3),
//! esclusiva (il programma parla da solo con la scheda) e condivisa normale.
use super::{Ctx, Res};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};
use windows::core::{Interface, GUID, HSTRING, PCWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Threading::{AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, CreateEventW, GetCurrentThread, SetThreadPriority, WaitForSingleObject, THREAD_PRIORITY_BELOW_NORMAL};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    /// Condivisa a blocchi piccoli: le altre applicazioni si sentono ancora
    Quick,
    /// Solo questo programma usa la cuffia
    Alone,
    /// Condivisa normale, blocchi da circa 10 ms
    Plain,
    /// Condivisa con una scorta abbondante: per ascoltare, anche mentre il computer lavora
    Calm,
}
/// Quante volte la cuffia è rimasta senza audio da quando il programma è aperto.
pub static DROPS: AtomicU32 = AtomicU32::new(0);

/// Le lavorazioni cedono il passo a tutto il resto.
pub fn humble() {
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}
pub type Play = Box<dyn FnMut(&mut [[f32; 2]], Instant) + Send>;
pub type Take = Box<dyn FnMut(&[[f32; 2]], Instant) + Send>;

/// Un flusso aperto. Si ferma quando viene lasciato cadere.
pub struct Flow {
    stop: Arc<AtomicBool>,
    th: Option<std::thread::JoinHandle<()>>,
    pub way: Way,
    pub rate: usize,
    pub period: usize,
    pub name: String,
}
impl Drop for Flow {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        if let Some(t) = self.th.take() {
            let _ = t.join();
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    F32,
    I16,
    I24,
    I32,
}
#[derive(Clone, Copy, Debug)]
struct Fmt {
    kind: Kind,
    ch: usize,
    rate: usize,
}
impl Fmt {
    fn size(&self) -> usize {
        self.ch * match self.kind { Kind::I16 => 2, Kind::I24 => 3, _ => 4 }
    }
    unsafe fn put(&self, p: *mut u8, v: f32) {
        let v = v.clamp(-1., 1.);
        match self.kind {
            Kind::F32 => (p as *mut f32).write_unaligned(v),
            Kind::I16 => (p as *mut i16).write_unaligned((v * 32767.) as i16),
            Kind::I24 => {
                let b = ((v * 8_388_607.) as i32).to_le_bytes();
                std::ptr::copy_nonoverlapping(b.as_ptr(), p, 3);
            }
            Kind::I32 => (p as *mut i32).write_unaligned((v as f64 * 2_147_483_647.) as i32),
        }
    }
    unsafe fn get(&self, p: *const u8) -> f32 {
        match self.kind {
            Kind::F32 => (p as *const f32).read_unaligned(),
            Kind::I16 => (p as *const i16).read_unaligned() as f32 / 32768.,
            Kind::I24 => (i32::from_le_bytes([0, *p, *p.add(1), *p.add(2)]) >> 8) as f32 / 8_388_608.,
            Kind::I32 => (p as *const i32).read_unaligned() as f32 / 2_147_483_648.,
        }
    }
    /// Scrive cuffie stereo su qualunque numero di canali.
    unsafe fn write(&self, p: *mut u8, x: &[[f32; 2]]) {
        let w = self.size() / self.ch;
        for (i, f) in x.iter().enumerate() {
            let q = p.add(i * self.size());
            for c in 0..self.ch {
                let v = match (self.ch, c) { (1, _) => 0.5 * (f[0] + f[1]), (_, 0) => f[0], (_, 1) => f[1], _ => 0. };
                self.put(q.add(c * w), v);
            }
        }
    }
    unsafe fn read(&self, p: *const u8, n: usize, o: &mut Vec<[f32; 2]>) {
        let w = self.size() / self.ch;
        for i in 0..n {
            let q = p.add(i * self.size());
            let a = self.get(q);
            o.push([a, if self.ch > 1 { self.get(q.add(w)) } else { a }]);
        }
    }
}

const FLOAT: GUID = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);
const PCM: GUID = GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);

fn wide(k: Kind, ch: usize, rate: usize) -> WAVEFORMATEXTENSIBLE {
    let (bits, valid) = match k { Kind::I16 => (16, 16), Kind::I24 => (24, 24), Kind::I32 => (32, 32), Kind::F32 => (32, 32) };
    let align = (ch * bits as usize / 8) as u16;
    WAVEFORMATEXTENSIBLE {
        Format: WAVEFORMATEX { wFormatTag: 0xfffe, nChannels: ch as u16, nSamplesPerSec: rate as u32, nAvgBytesPerSec: rate as u32 * align as u32, nBlockAlign: align, wBitsPerSample: bits, cbSize: 22 },
        Samples: WAVEFORMATEXTENSIBLE_0 { wValidBitsPerSample: valid },
        dwChannelMask: if ch == 1 { 4 } else { 3 },
        SubFormat: if k == Kind::F32 { FLOAT } else { PCM },
    }
}
unsafe fn parse(p: *const WAVEFORMATEX) -> Option<Fmt> {
    let f = p.read_unaligned();
    let float = match f.wFormatTag {
        3 => true,
        1 => false,
        0xfffe if f.cbSize >= 22 => {
            let g = std::ptr::addr_of!((*(p as *const WAVEFORMATEXTENSIBLE)).SubFormat).read_unaligned();
            if g == FLOAT { true } else if g == PCM { false } else { return None }
        }
        _ => return None,
    };
    let kind = match (float, f.wBitsPerSample) { (true, 32) => Kind::F32, (false, 16) => Kind::I16, (false, 24) => Kind::I24, (false, 32) => Kind::I32, _ => return None };
    Some(Fmt { kind, ch: f.nChannels as usize, rate: f.nSamplesPerSec as usize })
}

/// L'istante di Windows (in unità di 100 ns) come lo intende il resto del programma.
fn instant(q: u64) -> Instant {
    let (mut c, mut f) = (0i64, 1i64);
    let now = Instant::now();
    unsafe {
        let _ = QueryPerformanceCounter(&mut c);
        let _ = QueryPerformanceFrequency(&mut f);
    }
    let d = (c as i128 * 10_000_000 / f.max(1) as i128) as i64 - q as i64;
    let t = Duration::from_nanos(d.unsigned_abs() * 100);
    if d >= 0 { now.checked_sub(t).unwrap_or(now) } else { now + t }
}

unsafe fn find(name: &str, flow: EDataFlow) -> Res<(IMMDevice, String)> {
    let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ctx("Audio di Windows")?;
    let label = |d: &IMMDevice| -> String { d.OpenPropertyStore(STGM_READ).and_then(|s| s.GetValue(&PKEY_Device_FriendlyName)).map(|v| {
            let x = &v.Anonymous.Anonymous;
            if x.vt.0 == 31 { x.Anonymous.pwszVal.to_string().unwrap_or_default() } else { String::new() }
        }).unwrap_or_default() };
    if !name.is_empty() {
        let l = e.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE).ctx("Audio di Windows")?;
        for i in 0..l.GetCount().unwrap_or(0) {
            if let Ok(d) = l.Item(i) {
                if label(&d) == name {
                    return Ok((d, name.into()));
                }
            }
        }
    }
    let d = e.GetDefaultAudioEndpoint(flow, eConsole).ctx("Nessun dispositivo audio")?;
    let n = label(&d);
    Ok((d, n))
}

struct Event(HANDLE);
impl Drop for Event {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
struct Ready {
    c: IAudioClient,
    f: Fmt,
    period: usize,
    buf: usize,
    ev: Event,
    way: Way,
}

unsafe fn start(d: &IMMDevice, way: Way, mic: bool) -> Res<Ready> {
    let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK;
    let e = |w: &str| format!("WASAPI, {w}");
    let done = |c: IAudioClient, f: Fmt, period: usize| -> Res<Ready> {
        let ev = Event(CreateEventW(None, false, false, None).ctx(&e("evento"))?);
        c.SetEventHandle(ev.0).ctx(&e("evento"))?;
        let buf = c.GetBufferSize().ctx(&e("buffer"))? as usize;
        Ok(Ready { c, f, period, buf, ev, way })
    };
    // Per il microfono si salta l'elaborazione di Windows, che aggiunge ritardo; se non si può pazienza
    let raw = |c: &IAudioClient, on: bool| {
        if let Ok(c2) = c.cast::<IAudioClient2>() {
            let p = AudioClientProperties { cbSize: std::mem::size_of::<AudioClientProperties>() as u32, bIsOffload: false.into(), eCategory: AudioCategory_Media, Options: if on { AUDCLNT_STREAMOPTIONS_RAW } else { AUDCLNT_STREAMOPTIONS_NONE } };
            return c2.SetClientProperties(&p).is_ok();
        }
        false
    };
    match way {
        Way::Quick => {
            let mut last = String::new();
            for r in if mic { [true, false] } else { [false, false] } {
                let c: IAudioClient3 = d.Activate(CLSCTX_ALL, None).ctx(&e("versione 3"))?;
                if r && !raw(&c.cast().ctx(&e("versione 2"))?, true) {
                    continue;
                }
                let p = c.GetMixFormat().ctx(&e("formato"))?;
                let out = (|| {
                    let f = parse(p).ok_or_else(|| e("formato sconosciuto"))?;
                    let (mut def, mut fun, mut min, mut max) = (0, 0, 0, 0);
                    c.GetSharedModeEnginePeriod(p, &mut def, &mut fun, &mut min, &mut max).ctx(&e("periodo"))?;
                    // Sotto i 2,5 ms il guadagno non si sente e il rischio di scatti sì
                    let want = (f.rate as u32 / 400).max(min).min(max);
                    let want = if fun > 0 { want.div_ceil(fun) * fun } else { want }.min(max);
                    if want as usize * 1000 > f.rate * 6 {
                        return Err(e("il driver non accetta blocchi piccoli"));
                    }
                    c.InitializeSharedAudioStream(flags, want, p, None).ctx(&e("condivisa veloce"))?;
                    Ok((f, want as usize))
                })();
                CoTaskMemFree(Some(p as *const _));
                match out {
                    Ok((f, n)) => return done(c.cast().ctx(&e("versione 1"))?, f, n),
                    Err(x) => last = x,
                }
            }
            Err(last)
        }
        Way::Alone => {
            let c: IAudioClient = d.Activate(CLSCTX_ALL, None).ctx(&e("client"))?;
            let p = c.GetMixFormat().ctx(&e("formato"))?;
            let m = parse(p);
            CoTaskMemFree(Some(p as *const _));
            let (r0, c0) = m.map_or((48000, 2), |m| (m.rate, m.ch));
            let mut min = 0i64;
            c.GetDevicePeriod(None, Some(&mut min)).ctx(&e("periodo"))?;
            let mut rates = vec![r0, 48000, 44100];
            rates.dedup();
            let chans: Vec<usize> = if mic { vec![c0, 1, 2] } else { vec![2, c0, 1] };
            for rate in rates {
                for ch in &chans {
                    for k in [Kind::I32, Kind::I24, Kind::I16, Kind::F32] {
                        let w = wide(k, *ch, rate);
                        let q = &w as *const _ as *const WAVEFORMATEX;
                        if c.IsFormatSupported(AUDCLNT_SHAREMODE_EXCLUSIVE, q, None).is_err() {
                            continue;
                        }
                        let f = Fmt { kind: k, ch: *ch, rate };
                        // Tre millisecondi, o il minimo della scheda se è più alto
                        let mut dur = min.max(30_000);
                        let mut c = c.clone();
                        for _ in 0..3 {
                            match c.Initialize(AUDCLNT_SHAREMODE_EXCLUSIVE, flags, dur, dur, q, None) {
                                Ok(()) => {
                                    let n = c.GetBufferSize().ctx(&e("buffer"))? as usize;
                                    return done(c, f, n);
                                }
                                Err(x) if x.code() == AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED => {
                                    let n = c.GetBufferSize().ctx(&e("buffer"))? as i64;
                                    dur = (10_000_000 * n + rate as i64 / 2) / rate as i64;
                                }
                                Err(x) if x.code() == AUDCLNT_E_INVALID_DEVICE_PERIOD => dur = dur.max(30_000) * 2,
                                Err(x) => return Err(format!("{}: {x}", e("esclusiva"))),
                            }
                            c = d.Activate(CLSCTX_ALL, None).ctx(&e("client"))?;
                        }
                    }
                }
            }
            Err(e("la scheda non accetta l'uso esclusivo"))
        }
        Way::Plain | Way::Calm => {
            let c: IAudioClient = d.Activate(CLSCTX_ALL, None).ctx(&e("client"))?;
            let p = c.GetMixFormat().ctx(&e("formato"))?;
            let mut def = 100_000i64;
            let _ = c.GetDevicePeriod(Some(&mut def), None);
            let f = parse(p);
            let r = c.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, if way == Way::Calm { 1_000_000 } else { 0 }, 0, p, None);
            CoTaskMemFree(Some(p as *const _));
            r.ctx(&e("condivisa"))?;
            let f = f.ok_or_else(|| e("formato sconosciuto"))?;
            done(c, f, (def as usize * f.rate / 10_000_000).max(1))
        }
    }
}

/// Apre un flusso provando le strade nell'ordine dato. Il gestore si crea solo quando si conosce la frequenza.
fn open<H: Send + 'static>(name: &str, ways: Vec<Way>, mic: bool, make: impl FnOnce(usize) -> H, fail: impl Fn() + Send + 'static, run: unsafe fn(&Ready, H, &AtomicBool) -> Res<()>) -> Res<Flow> {
    let (tx, rx) = mpsc::channel::<Res<(Way, usize, usize, String)>>();
    let (th, rh) = mpsc::channel::<H>();
    let stop = Arc::new(AtomicBool::new(false));
    let (s, name) = (stop.clone(), name.to_string());
    let t = std::thread::Builder::new()
        .name("audio".into())
        .spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let r = (|| {
                let (d, n) = find(&name, if mic { eCapture } else { eRender })?;
                let mut e = String::new();
                for w in ways {
                    match start(&d, w, mic) {
                        Ok(r) => return Ok((r, n)),
                        Err(x) => e = x,
                    }
                }
                Err(e)
            })();
            let r = match r {
                Ok((r, n)) => {
                    let _ = tx.send(Ok((r.way, r.f.rate, r.period, n)));
                    r
                }
                Err(e) => {
                    let _ = tx.send(Err(e));
                    return;
                }
            };
            let Ok(h) = rh.recv() else { return };
            // Priorità da audio professionale: il ritorno in cuffia non può aspettare
            let mut i = 0;
            let m = AvSetMmThreadCharacteristicsW(PCWSTR(HSTRING::from("Pro Audio").as_ptr()), &mut i);
            let out = run(&r, h, &s);
            let _ = r.c.Stop();
            if let Ok(m) = m {
                let _ = AvRevertMmThreadCharacteristics(m);
            }
            if out.is_err() && !s.load(Relaxed) {
                fail();
            }
        })
        .ctx("Audio")?;
    let (way, rate, period, name) = rx.recv_timeout(Duration::from_secs(8)).map_err(|_| "Il dispositivo audio non risponde.".to_string())??;
    let _ = th.send(make(rate));
    Ok(Flow { stop, th: Some(t), way, rate, period, name })
}
unsafe fn wait(r: &Ready) -> Res<()> {
    if WaitForSingleObject(r.ev.0, 1500) == WAIT_OBJECT_0 { Ok(()) } else { Err("Il dispositivo audio si è fermato.".into()) }
}

unsafe fn play(r: &Ready, mut h: Play, stop: &AtomicBool) -> Res<()> {
    let o: IAudioRenderClient = r.c.GetService().ctx("Uscita")?;
    let clock: Option<(IAudioClock, u64)> = r.c.GetService::<IAudioClock>().ok().and_then(|c| c.GetFrequency().ok().map(|f| (c, f.max(1))));
    let alone = r.way == Way::Alone;
    // In condivisa si tengono pronti due blocchi, non tutto il buffer: ogni blocco in più è ritardo
    let mut goal = match r.way { Way::Alone => r.buf, Way::Calm => (r.f.rate * 6 / 100).max(r.period * 2).min(r.buf), _ => (r.period * 2).min(r.buf) };
    let mut x = vec![[0f32; 2]; r.buf];
    let mut sent = goal as u64;
    let p = o.GetBuffer(goal as u32).ctx("Uscita")?;
    r.f.write(p, &x[..goal]);
    o.ReleaseBuffer(goal as u32, 0).ctx("Uscita")?;
    r.c.Start().ctx("Uscita")?;
    while !stop.load(Relaxed) {
        wait(r)?;
        let pad = if alone { 0 } else { r.c.GetCurrentPadding().ctx("Uscita")? as usize };
        if !alone && pad == 0 && sent > goal as u64 {
            // Scorta finita: si è sentito uno scatto. La prossima volta se ne tiene di più
            DROPS.fetch_add(1, Relaxed);
            goal = (goal + r.period).min(r.buf);
        }
        let n = goal.saturating_sub(pad);
        if n == 0 {
            continue;
        }
        // Quando si sentirà il primo campione di questo blocco
        let mut at = None;
        if let Some((c, f)) = &clock {
            let (mut k, mut q) = (0u64, 0u64);
            if c.GetPosition(&mut k, Some(&mut q)).is_ok() && k > 0 {
                let left = sent as f64 / r.f.rate as f64 - k as f64 / *f as f64;
                if (0. ..0.5).contains(&left) {
                    at = Some(instant(q) + Duration::from_secs_f64(left));
                }
            }
        }
        let at = at.unwrap_or_else(|| Instant::now() + Duration::from_secs_f64((if alone { r.buf } else { pad }) as f64 / r.f.rate as f64));
        h(&mut x[..n], at);
        let p = o.GetBuffer(n as u32).ctx("Uscita")?;
        r.f.write(p, &x[..n]);
        o.ReleaseBuffer(n as u32, 0).ctx("Uscita")?;
        sent += n as u64;
    }
    Ok(())
}

unsafe fn take(r: &Ready, mut h: Take, stop: &AtomicBool) -> Res<()> {
    let i: IAudioCaptureClient = r.c.GetService().ctx("Microfono")?;
    let mut x: Vec<[f32; 2]> = Vec::with_capacity(r.buf * 2);
    r.c.Start().ctx("Microfono")?;
    while !stop.load(Relaxed) {
        wait(r)?;
        loop {
            let (mut p, mut n, mut fl, mut q) = (std::ptr::null_mut(), 0u32, 0u32, 0u64);
            i.GetBuffer(&mut p, &mut n, &mut fl, None, Some(&mut q)).ctx("Microfono")?;
            if n == 0 {
                break;
            }
            x.clear();
            if fl & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || p.is_null() {
                x.resize(n as usize, [0.; 2]);
            } else {
                r.f.read(p, n as usize, &mut x);
            }
            i.ReleaseBuffer(n).ctx("Microfono")?;
            let t = if q == 0 || fl & AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0 as u32 != 0 {
                let now = Instant::now();
                now.checked_sub(Duration::from_secs_f64(n as f64 / r.f.rate as f64)).unwrap_or(now)
            } else {
                instant(q)
            };
            h(&x, t);
            if r.way == Way::Alone {
                break;
            }
        }
    }
    Ok(())
}

pub fn output(name: &str, ways: Vec<Way>, make: impl FnOnce(usize) -> Play, fail: impl Fn() + Send + 'static) -> Res<Flow> {
    open(name, ways, false, make, fail, play)
}
pub fn input(name: &str, ways: Vec<Way>, make: impl FnOnce(usize) -> Take, fail: impl Fn() + Send + 'static) -> Res<Flow> {
    open(name, ways, true, make, fail, take)
}
