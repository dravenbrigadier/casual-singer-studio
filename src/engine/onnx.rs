//! ONNX Runtime: un solo punto per aprire i modelli su scheda video (DirectML) o processore.
//!
//! La prima volta che un modello gira sulla scheda video il risultato si confronta con quello del
//! processore: se non coincide, quel modello resta sul processore.
use super::{Ctx, Res};
use ort::{environment::Environment, ep, session::Session, value::Tensor};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

static ENV: OnceLock<Res<Environment>> = OnceLock::new();
static GPU_FILE: OnceLock<PathBuf> = OnceLock::new();
static GPU_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

fn lib() -> PathBuf {
    if let Some(p) = std::env::var_os("ORT_DYLIB_PATH") {
        return p.into();
    }
    let n = if cfg!(windows) { "onnxruntime.dll" } else { "libonnxruntime.so" };
    std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(n))).unwrap_or_else(|| n.into())
}
fn env() -> Res<&'static Environment> {
    ENV.get_or_init(|| {
        let p = lib();
        if !p.exists() {
            return Err(format!("Manca {}: ripeti l'installazione del programma.", p.display()));
        }
        ort::init_from(&p).map_err(|e| e.to_string())?.with_name("css").with_telemetry(false).build().map_err(|e| e.to_string())
    })
    .as_ref()
    .map_err(|e| format!("Il motore IA non si avvia. {e}"))
}

/// Dove ricordare quali modelli funzionano sulla scheda video.
pub fn setup(verdicts: PathBuf, gpu: bool) {
    let _ = GPU_FILE.set(verdicts);
    use_gpu(gpu);
}
pub fn use_gpu(on: bool) {
    GPU_ON.store(on, std::sync::atomic::Ordering::Relaxed);
}
fn verdicts() -> serde_json::Map<String, serde_json::Value> {
    GPU_FILE.get().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
fn verdict(name: &str, ok: bool) {
    if let Some(p) = GPU_FILE.get() {
        let mut v = verdicts();
        v.insert(name.into(), ok.into());
        let _ = std::fs::write(p, serde_json::Value::Object(v).to_string());
    }
}
/// Dimentica le prove fatte (dopo un cambio di scheda o di driver).
pub fn forget() {
    if let Some(p) = GPU_FILE.get() {
        let _ = std::fs::remove_file(p);
    }
}

pub enum Src<'a> {
    File(&'a Path),
    Mem(&'a [u8]),
}
fn open(src: &Src, gpu: bool) -> Res<Session> {
    let mut b = Session::builder(env()?).map_err(|e| e.to_string())?;
    if gpu {
        // DirectML richiede l'esecuzione in sequenza e memoria non preallocata
        let d = ep::DirectML::default().with_performance_preference(ep::directml::PerformancePreference::HighPerformance).with_device_filter(ep::directml::DeviceFilter::Gpu);
        b = b.with_memory_pattern(false).map_err(|e| e.to_string())?.with_parallel_execution(false).map_err(|e| e.to_string())?;
        b = b.with_execution_providers([d.build().error_on_failure()]).map_err(|e| e.to_string())?;
    } else {
        let n = std::thread::available_parallelism().map_or(4, |n| n.get());
        b = b.with_intra_threads((n / 2).clamp(2, 12).min(n)).map_err(|e| e.to_string())?;
    }
    match src {
        Src::File(p) => b.commit_from_file(p),
        Src::Mem(m) => b.commit_from_memory(m),
    }
    .ctx("Il modello IA non si carica")
}

/// Un modello "un ingresso, una uscita", con scelta e verifica della scheda video.
pub struct Net {
    name: String,
    path: PathBuf,
    s: Mutex<(Session, bool, bool)>, // sessione, su GPU, già verificata
    input: String,
}
impl Net {
    pub fn load(path: &Path) -> Res<Net> {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let known = verdicts().get(&name).and_then(|v| v.as_bool());
        let want = cfg!(windows) && GPU_ON.load(std::sync::atomic::Ordering::Relaxed) && known != Some(false);
        let (s, gpu) = match want.then(|| open(&Src::File(path), true)) {
            Some(Ok(s)) => (s, true),
            _ => (open(&Src::File(path), false)?, false),
        };
        let input = s.inputs().first().map(|i| i.name().to_string()).ok_or("Modello senza ingressi.")?;
        Ok(Net { name, path: path.into(), s: Mutex::new((s, gpu, known == Some(true) || !gpu)), input })
    }
    pub fn on_gpu(&self) -> bool {
        self.s.lock().map(|s| s.1).unwrap_or(false)
    }
    pub fn run(&self, shape: [usize; 4], x: Vec<f32>) -> Res<Vec<f32>> {
        let mut g = self.s.lock().map_err(|_| "Motore IA fermo.")?;
        if g.1 && !g.2 {
            let mut cpu = open(&Src::File(&self.path), false)?;
            let want = call(&mut cpu, &self.input, shape, x.clone())?;
            let got = call(&mut g.0, &self.input, shape, x);
            let ok = got.as_ref().is_ok_and(|y| close(y, &want));
            verdict(&self.name, ok);
            if !ok {
                *g = (cpu, false, true);
            }
            g.2 = true;
            return Ok(want);
        }
        if !g.1 {
            return call(&mut g.0, &self.input, shape, x);
        }
        match call(&mut g.0, &self.input, shape, x.clone()) {
            Ok(y) => Ok(y),
            // La scheda video può esaurire la memoria a metà lavoro: si continua sul processore
            Err(_) => {
                *g = (open(&Src::File(&self.path), false)?, false, true);
                call(&mut g.0, &self.input, shape, x)
            }
        }
    }
}
fn call(s: &mut Session, name: &str, shape: [usize; 4], x: Vec<f32>) -> Res<Vec<f32>> {
    let t = Tensor::from_array((shape, x)).ctx("Dati non validi per il modello")?;
    let o = s.run(ort::inputs![name => t]).ctx("Il modello IA si è fermato")?;
    let (_, d) = o[0].try_extract_tensor::<f32>().ctx("Risposta del modello non valida")?;
    Ok(d.to_vec())
}
fn close(a: &[f32], b: &[f32]) -> bool {
    let (mut e, mut p) = (0f64, 1e-9f64);
    for (x, y) in a.iter().zip(b) {
        e += (*x as f64 - *y as f64).powi(2);
        p += (*y as f64).powi(2);
    }
    a.len() == b.len() && e.is_finite() && e / p < 0.01
}

/// Sessione sul solo processore, per i modelli piccoli o con più ingressi.
pub fn cpu(src: Src) -> Res<Session> {
    open(&src, false)
}

/// Descrizione per la pagina delle impostazioni.
pub fn status() -> serde_json::Value {
    let v = verdicts();
    serde_json::json!({
        "ready": env().is_ok(), "error": env().err(),
        "gpu": GPU_ON.load(std::sync::atomic::Ordering::Relaxed),
        "ok": v.iter().filter(|x| x.1 == true).map(|x| x.0.clone()).collect::<Vec<_>>(),
        "no": v.iter().filter(|x| x.1 == false).map(|x| x.0.clone()).collect::<Vec<_>>(),
    })
}
