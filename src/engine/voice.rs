//! Modello della propria voce (RVC). L'addestramento richiede PyTorch: è un componente a parte,
//! installato su richiesta nella cartella dei dati e guidato da `assets/officina.py`.
use super::{models, Ctx, Prog, Res, STOP};
use serde::Serialize;
use serde_json::Value;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const DRIVER: &str = include_str!("../../assets/officina.py");
const UV: (&str, &str, u64) = ("https://github.com/astral-sh/uv/releases/download/0.14.0/uv-x86_64-pc-windows-msvc.zip", "4599e5fcab7f4eb1c1524c2ead0a95f825971b5d32015cdc22477193b4b7e27f", 15_809_813);
const APPLIO: (&str, &str) = ("https://github.com/IAHispano/Applio/archive/refs/tags/3.7.2.zip", "384055ae8a009decf2552502628af95088717439436bddcb204e7c7d7c6267c2");
const TORCH: &str = "https://download.pytorch.org/whl/cu128";

pub struct Voice {
    pub dir: PathBuf,
}
#[derive(Serialize, Clone)]
pub struct Info {
    pub name: String,
    pub trained: bool,
    pub secs: f64,
    pub samples: Vec<String>,
}

fn hide(c: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // niente finestra nera
    }
    c
}

impl Voice {
    fn python(&self) -> PathBuf {
        self.dir.join("env").join(if cfg!(windows) { "Scripts/python.exe" } else { "bin/python" })
    }
    fn applio(&self) -> PathBuf {
        self.dir.join("applio")
    }
    pub fn ready(&self) -> bool {
        self.dir.join("pronto").is_file() && self.python().is_file()
    }
    pub fn gpu(&self) -> String {
        std::fs::read_to_string(self.dir.join("pronto")).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()).and_then(|v| v["gpu"].as_str().map(|s| s.to_string())).unwrap_or_default()
    }

    /// Esegue un comando e ne segue le righe. L'annullamento chiude anche i processi figli.
    fn run(&self, c: &mut Command, p: Prog, a: f32, b: f32, text: &str) -> Res<String> {
        let mut ch = hide(c).env("PYTHONUTF8", "1").env("PYTHONIOENCODING", "utf-8").env("PYTHONUNBUFFERED", "1").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().ctx("Il componente della voce non parte")?;
        let pid = ch.id();
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let pipe = |r: Box<dyn Read + Send>, tx: std::sync::mpsc::Sender<String>| {
            std::thread::spawn(move || {
                let mut r = BufReader::new(r);
                let mut buf = vec![];
                // Le barre di avanzamento finiscono con \r, non con \n
                while let Ok(n) = r.read_until(b'\n', &mut buf) {
                    if n == 0 {
                        break;
                    }
                    for l in String::from_utf8_lossy(&buf).split(['\r', '\n']).map(str::trim).filter(|l| !l.is_empty()) {
                        let _ = tx.send(l.to_string());
                    }
                    buf.clear();
                }
            })
        };
        if let Some(o) = ch.stdout.take() {
            pipe(Box::new(o), tx.clone());
        }
        if let Some(e) = ch.stderr.take() {
            pipe(Box::new(e), tx.clone());
        }
        drop(tx);
        let mut log: Vec<String> = vec![];
        let (mut f, mut t) = (0f32, text.to_string());
        let mut said = None;
        let stop = |ch: &mut std::process::Child| {
            if cfg!(windows) {
                let _ = hide(Command::new("taskkill").args(["/T", "/F", "/PID", &pid.to_string()])).status();
            }
            let _ = ch.kill();
            let _ = ch.wait();
        };
        loop {
            match rx.recv_timeout(std::time::Duration::from_millis(300)) {
                Ok(l) => {
                    if let Some(r) = l.strip_prefix("@@ ") {
                        let (x, y) = r.split_once(' ').unwrap_or((r, text));
                        f = x.parse().unwrap_or(f);
                        t = y.into();
                    } else if let Some(r) = l.strip_prefix("@! ") {
                        said = Some(r.to_string());
                    }
                    log.push(l);
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => break,
            }
            if let Err(e) = p(a + (b - a) * f, &t) {
                stop(&mut ch);
                return Err(e);
            }
        }
        let ok = ch.wait().ctx("Componente della voce")?.success();
        let _ = std::fs::write(self.dir.join("ultimo.log"), log.join("\n"));
        if ok && said.is_none() {
            return Ok(log.join("\n"));
        }
        Err(said.unwrap_or_else(|| {
            let bad = log.iter().rev().find(|l| l.to_lowercase().contains("error")).or(log.last()).cloned().unwrap_or_default();
            format!("{text}: non riuscito. {}", bad.chars().take(300).collect::<String>())
        }))
    }
    fn py(&self, args: &[&str]) -> Command {
        let mut c = Command::new(self.python());
        c.current_dir(self.applio()).arg(self.dir.join("officina.py")).args(args);
        c
    }
    fn driver(&self) -> Res<()> {
        std::fs::write(self.dir.join("officina.py"), DRIVER).ctx("Componente della voce")
    }

    /// Installa tutto in `dir`: circa 4 GB scaricati, 9 su disco.
    pub fn install(&self, p: Prog) -> Res<()> {
        if !cfg!(windows) {
            return Err("Il componente della voce si installa solo su Windows.".into());
        }
        std::fs::create_dir_all(&self.dir).ctx("Cartella non scrivibile")?;
        let _ = std::fs::remove_file(self.dir.join("pronto"));
        let uv = self.dir.join("uv.exe");
        if !uv.is_file() {
            let z = self.dir.join("uv.zip");
            models::fetch(UV.0, UV.1, UV.2, &z, "Preparo l'ambiente", &super::part(p, 0., 0.02))?;
            unzip(&z, &self.dir, |n| (n == "uv.exe").then(|| "uv.exe".into()))?;
            let _ = std::fs::remove_file(z);
        }
        if !self.applio().join("core.py").is_file() {
            let z = self.dir.join("applio.zip");
            models::fetch(APPLIO.0, APPLIO.1, 0, &z, "Scarico il motore della voce", &super::part(p, 0.02, 0.04))?;
            let tmp = self.dir.join("applio.parziale");
            let _ = std::fs::remove_dir_all(&tmp);
            unzip(&z, &tmp, |n| n.split_once('/').map(|x| x.1.to_string()).filter(|s| !s.is_empty()))?;
            std::fs::rename(&tmp, self.applio()).ctx("Componente della voce")?;
            let _ = std::fs::remove_file(z);
        }
        self.driver()?;
        let env = |c: &mut Command| {
            c.env("UV_PYTHON_INSTALL_DIR", self.dir.join("python")).env("UV_CACHE_DIR", self.dir.join("cache")).env("UV_NO_PROGRESS", "1").env("UV_HTTP_TIMEOUT", "300").current_dir(&self.dir);
        };
        if !self.python().is_file() {
            let mut c = Command::new(&uv);
            c.args(["venv", "--python", "3.12", "--managed-python", "env"]);
            env(&mut c);
            self.run(&mut c, p, 0.04, 0.06, "Installo Python")?;
        }
        let mut c = Command::new(&uv);
        c.args(["pip", "install", "--python"]).arg(self.python()).arg("-r").arg(self.applio().join("requirements-engine.txt")).args(["--extra-index-url", TORCH, "--index-strategy", "unsafe-best-match"]);
        env(&mut c);
        // Il gestore dei pacchetti non dice a che punto è: si mostra il tempo che passa
        let t = std::time::Instant::now();
        self.run(&mut c, &|_, s| { let m = t.elapsed().as_secs(); p(0.06 + 0.64 * (1. - (-(m as f32) / 400.).exp()), &format!("{s} ({}:{:02})", m / 60, m % 60)) }, 0.06, 0.7, "Installo PyTorch per la scheda video, circa 4 GB")?;
        self.run(&mut self.py(&["prepara"]), p, 0.7, 0.96, "Scarico i modelli di partenza")?;
        let o = self.run(&mut self.py(&["prova"]), p, 0.96, 0.99, "Provo la scheda video")?;
        let v = o.lines().rev().find(|l| l.starts_with('{')).ok_or("La prova della scheda video non ha risposto.")?;
        std::fs::write(self.dir.join("pronto"), v).ctx("Componente della voce")?;
        let _ = std::fs::remove_dir_all(self.dir.join("cache"));
        p(1., "Componente pronto")
    }
    pub fn uninstall(&self) -> Res<()> {
        // I modelli e le registrazioni della voce restano
        for d in ["env", "applio", "python", "cache", "applio.parziale"] {
            let d = self.dir.join(d);
            if d.is_dir() {
                std::fs::remove_dir_all(&d).ctx("Il componente non si elimina del tutto")?;
            }
        }
        for f in ["pronto", "uv.exe", "officina.py", "ultimo.log", "uv.zip", "applio.zip"] {
            let _ = std::fs::remove_file(self.dir.join(f));
        }
        Ok(())
    }

    fn home(&self, name: &str) -> Res<PathBuf> {
        let s = super::project::slug(name);
        if name.trim().is_empty() || s != name {
            return Err("Per il nome usa solo lettere, numeri e spazi.".into());
        }
        Ok(self.dir.join("voci").join(s))
    }
    pub fn list(&self) -> Vec<Info> {
        let mut v: Vec<Info> = std::fs::read_dir(self.dir.join("voci"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().is_dir())
            .map(|e| {
                let mut s: Vec<String> = std::fs::read_dir(e.path().join("campioni")).into_iter().flatten().flatten().map(|f| f.file_name().to_string_lossy().into_owned()).filter(|f| f.ends_with(".wav")).collect();
                s.sort();
                // WAV mono a 16 bit: due byte per campione
                let b: u64 = std::fs::read_dir(e.path().join("campioni")).into_iter().flatten().flatten().filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum();
                Info { name: e.file_name().to_string_lossy().into_owned(), trained: e.path().join("voce.pth").is_file(), secs: b as f64 / 2. / super::SR as f64, samples: s }
            })
            .collect();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        v
    }
    pub fn create(&self, name: &str) -> Res<()> {
        std::fs::create_dir_all(self.home(name)?.join("campioni")).ctx("La voce non si crea")
    }
    pub fn delete(&self, name: &str) -> Res<()> {
        std::fs::remove_dir_all(self.home(name)?).ctx("La voce non si elimina")
    }
    /// Aggiunge una registrazione, senza i silenzi lunghi.
    pub fn add(&self, name: &str, x: &[f32]) -> Res<f64> {
        let d = self.home(name)?.join("campioni");
        std::fs::create_dir_all(&d).ctx("La voce non si salva")?;
        let y = tighten(x);
        if y.len() < super::SR * 2 {
            return Err("La registrazione contiene meno di due secondi di voce.".into());
        }
        let n = (1..9999).find(|n| !d.join(format!("{n:03}.wav")).exists()).unwrap_or(9999);
        super::codec::write_atomic(&d.join(format!("{n:03}.wav")), |w| {
            use std::io::Write;
            w.write_all(&super::codec::wav_header(y.len(), 1, 16, super::SR as u32))?;
            y.iter().try_for_each(|v| w.write_all(&((v * 32767.).clamp(-32768., 32767.) as i16).to_le_bytes()))
        })?;
        Ok(y.len() as f64 / super::SR as f64)
    }
    pub fn remove_sample(&self, name: &str, file: &str) -> Res<()> {
        if file.contains(['/', '\\', ':']) || !file.ends_with(".wav") {
            return Err("Registrazione non valida.".into());
        }
        std::fs::remove_file(self.home(name)?.join("campioni").join(file)).ctx("La registrazione non si elimina")
    }

    pub fn train(&self, name: &str, epochs: u32, p: Prog) -> Res<()> {
        self.check()?;
        let h = self.home(name)?;
        let info = self.list().into_iter().find(|i| i.name == name).ok_or("Voce non trovata.")?;
        if info.secs < 120. {
            return Err(format!("Servono almeno due minuti di registrazioni, meglio 5-10. Ora ce ne sono {:.0} secondi.", info.secs));
        }
        self.driver()?;
        let s = |p: &Path| p.to_string_lossy().into_owned();
        let tag = format!("css{}", super::project::now());
        self.run(&mut self.py(&["addestra", &tag, &s(&h.join("campioni")), &epochs.to_string(), "8", &s(&h)]), p, 0., 1., "Addestro il modello").map(|_| ())
    }
    fn check(&self) -> Res<()> {
        if self.ready() { Ok(()) } else { Err("Prima installa il componente della voce, dalla pagina Timbro.".into()) }
    }
    /// Porta una registrazione al timbro del modello.
    pub fn convert(&self, name: &str, x: &[f32], amount: f32, p: Prog) -> Res<Vec<f32>> {
        self.check()?;
        let h = self.home(name)?;
        if !h.join("voce.pth").is_file() {
            return Err(format!("Il modello «{name}» non è ancora addestrato."));
        }
        self.driver()?;
        let (a, b) = (self.dir.join("entra.wav"), self.dir.join("esce.wav"));
        let _ = std::fs::remove_file(&b);
        super::codec::write_wav(&a, &super::dsp::Stereo::from_mono(x))?;
        let s = |p: &Path| p.to_string_lossy().into_owned();
        let r = self.run(&mut self.py(&["converti", &s(&h), &s(&a), &s(&b), &amount.to_string()]), p, 0., 1., "Applico il timbro");
        let y = r.and_then(|_| super::codec::decode(&b));
        for f in [a, b] {
            let _ = std::fs::remove_file(f);
        }
        let mut y = y?.0.mono();
        y.resize(x.len(), 0.);
        Ok(y)
    }
}

/// Accorcia i silenzi a 300 ms e porta la voce a un livello comodo.
fn tighten(x: &[f32]) -> Vec<f32> {
    let hop = 441;
    let l = super::dsp::level_track(x, hop);
    let top = l.iter().fold(-120f32, |a, b| a.max(*b));
    if top < -60. {
        return vec![];
    }
    let on: Vec<bool> = l.iter().map(|v| *v > top - 38.).collect();
    let pk = x.iter().fold(0f32, |m, v| m.max(v.abs())).max(1e-6);
    let g = 0.7 / pk;
    let mut o = Vec::with_capacity(x.len());
    for (i, c) in x.chunks(hop).enumerate() {
        let near = on[i.saturating_sub(15)..(i + 16).min(on.len())].iter().any(|b| *b);
        if near {
            o.extend(c.iter().map(|v| v * g));
        }
    }
    o
}

/// Estrae uno zip; `name` decide il nome di ogni file, o lo salta.
fn unzip(z: &Path, dst: &Path, name: impl Fn(&str) -> Option<String>) -> Res<()> {
    let e = "L'archivio non si estrae";
    let mut a = zip::ZipArchive::new(std::fs::File::open(z).ctx(e)?).ctx(e)?;
    for i in 0..a.len() {
        let mut f = a.by_index(i).ctx(e)?;
        // Un percorso che esce dalla cartella viene scartato
        let Some(n) = f.enclosed_name().map(|n| n.to_string_lossy().replace('\\', "/")).and_then(|n| name(&n)) else { continue };
        let o = dst.join(n);
        if f.is_dir() {
            std::fs::create_dir_all(&o).ctx(e)?;
            continue;
        }
        if let Some(d) = o.parent() {
            std::fs::create_dir_all(d).ctx(e)?;
        }
        std::io::copy(&mut f, &mut std::fs::File::create(&o).ctx(e)?).ctx(e)?;
    }
    Ok(())
}

pub fn stopped(e: &str) -> bool {
    e == STOP
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn campioni() {
        let d = tempfile::tempdir().unwrap();
        let v = Voice { dir: d.path().into() };
        let mut x = crate::engine::melody::tone(60., super::super::SR * 3);
        x.extend(vec![0.; super::super::SR * 5]);
        x.extend(crate::engine::melody::tone(62., super::super::SR * 3));
        v.create("Stefano").unwrap();
        let s = v.add("Stefano", &x).unwrap();
        assert!((6.0..6.6).contains(&s), "{s}");
        let l = v.list();
        assert!((l[0].secs - s).abs() < 0.01 && !l[0].trained);
        assert!(v.create("../x").is_err());
        assert!(v.train("Stefano", 1, &|_, _| Ok(())).is_err());
    }
    /// Con l'ambiente di prova: `CSS_VOCE=cartella CSS_CAMPIONE=voce.wav cargo test voce_vera -- --ignored`
    #[test]
    #[ignore]
    fn voce_vera() {
        let v = Voice { dir: std::env::var_os("CSS_VOCE").unwrap().into() };
        let (x, _) = crate::engine::codec::decode(Path::new(&std::env::var("CSS_CAMPIONE").unwrap())).unwrap();
        let m = std::sync::Mutex::new(vec![]);
        let y = v.convert("Prova", &x.mono(), 0.8, &|f, s| { m.lock().unwrap().push(format!("{f:.2} {s}")); Ok(()) }).unwrap();
        assert_eq!(y.len(), x.len());
        assert!(y.iter().all(|v| v.is_finite()));
        eprintln!("{:?}", m.lock().unwrap().last());
        let t = std::time::Instant::now();
        let e = v.convert("Prova", &x.mono(), 0.8, &|_, _| if t.elapsed().as_secs() > 2 { Err(STOP.into()) } else { Ok(()) }).unwrap_err();
        assert_eq!(e, STOP);
        assert!(t.elapsed().as_secs() < 6);
    }
}
