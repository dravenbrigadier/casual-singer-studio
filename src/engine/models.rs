//! Catalogo dei modelli IA: scaricamento con ripresa, controllo dell'impronta, estrazione.
use super::{Ctx, Prog, Res};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

#[derive(Serialize, Clone, Copy)]
pub struct Model {
    pub id: &'static str,
    pub name: &'static str,
    pub what: &'static str,
    /// Nome del file, o della cartella per gli archivi
    pub file: &'static str,
    pub size: u64,
    pub need: bool,
    pub license: &'static str,
    #[serde(skip)]
    pub url: &'static str,
    #[serde(skip)]
    pub sha: &'static str,
    /// File da estrarre dall'archivio tar.bz2; vuoto se si usa così com'è
    #[serde(skip)]
    pub pick: &'static [&'static str],
}
macro_rules! uvr {
    ($f:literal) => {
        concat!("https://github.com/TRvlvr/model_repo/releases/download/all_public_uvr_models/", $f)
    };
}
pub const LIST: &[Model] = &[
    Model { id: "base", name: "Togli la voce", what: "Separa la base dalla voce del cantante originale", file: "UVR-MDX-NET-Inst_HQ_3.onnx", size: 66_759_214, need: true, license: "Ultimate Vocal Remover", url: uvr!("UVR-MDX-NET-Inst_HQ_3.onnx"), sha: "317554b07fe1ea5279a77f2b1520a41ea4b93432560c4ffd08792c30fddf9adc", pick: &[] },
    Model { id: "voce", name: "Isola la voce", what: "Seconda rete per la qualità alta: base più pulita e melodia più precisa", file: "UVR-MDX-NET-Voc_FT.onnx", size: 66_762_490, need: true, license: "Ultimate Vocal Remover", url: uvr!("UVR-MDX-NET-Voc_FT.onnx"), sha: "534b2070fcc7df514b13ef660dc8cbb328679c2374d04354a5c42bb14ecce111", pick: &[] },
    Model { id: "cori", name: "Conserva i cori", what: "Toglie solo la voce principale e lascia i cori nella base", file: "UVR_MDXNET_KARA_2.onnx", size: 52_786_726, need: false, license: "Ultimate Vocal Remover", url: uvr!("UVR_MDXNET_KARA_2.onnx"), sha: "bf32e15105a09c0f7dddd2b67346146334d6f3ecb399ed7638eba2ab07cbf5f4", pick: &[] },
    Model { id: "eco", name: "Togli l'eco della stanza", what: "Asciuga una voce registrata in una stanza che rimbomba", file: "Reverb_HQ_By_FoxJoy.onnx", size: 66_780_123, need: false, license: "FoxJoy, Ultimate Vocal Remover", url: uvr!("Reverb_HQ_By_FoxJoy.onnx"), sha: "233bb5c6aaa365e568659a0a81211746fa881f8f47f82d9e864fce1f7692db80", pick: &[] },
    Model {
        id: "testo",
        name: "Trascrivi il testo",
        what: "Whisper large-v3 turbo: ascolta la canzone e scrive le parole a tempo",
        file: "whisper-turbo",
        size: 563_790_207,
        need: false,
        license: "MIT (OpenAI), conversione k2-fsa",
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-whisper-turbo.tar.bz2",
        sha: "b11acbbcd660b44a8e0df33724feb5aaa709cf65668f2823d59f656312544f22",
        pick: &["turbo-encoder.int8.onnx", "turbo-decoder.int8.onnx", "turbo-tokens.txt"],
    },
];
pub fn get(id: &str) -> Res<&'static Model> {
    LIST.iter().find(|m| m.id == id).ok_or_else(|| format!("Modello sconosciuto: {id}"))
}

pub fn path(dir: &Path, id: &str) -> Option<PathBuf> {
    let m = get(id).ok()?;
    let p = dir.join(m.file);
    let ok = if m.pick.is_empty() { std::fs::metadata(&p).is_ok_and(|f| f.len() == m.size) } else { m.pick.iter().all(|f| p.join(f).is_file()) };
    ok.then_some(p)
}
/// Percorso di un modello che serve adesso.
pub fn want(dir: &Path, id: &str) -> Res<PathBuf> {
    path(dir, id).ok_or_else(|| format!("Manca il modello «{}». Scaricalo dalla pagina Modelli IA.", get(id).map(|m| m.name).unwrap_or(id)))
}

pub fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .https_only(true)
        .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build())
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(40)))
        .user_agent(concat!("CasualSingerStudio/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// Scarica `url` in `dst` controllando l'impronta. Riprende da dove si era fermato.
pub fn fetch(url: &str, sha: &str, size: u64, dst: &Path, what: &str, p: Prog) -> Res<()> {
    let part = dst.with_extension("scarico");
    if let Some(d) = dst.parent() {
        std::fs::create_dir_all(d).ctx("Cartella dei modelli non scrivibile")?;
    }
    let mut tries = 0;
    loop {
        match once(url, size, &part, what, p) {
            Ok(()) => break,
            Err(e) if e == super::STOP => return Err(e),
            Err(e) => {
                tries += 1;
                if tries >= 4 {
                    return Err(e);
                }
                p(0., "Connessione interrotta, riprovo")?;
                std::thread::sleep(Duration::from_secs(2 * tries));
            }
        }
    }
    p(0.99, "Controllo il file")?;
    let mut f = std::fs::File::open(&part).ctx("Scaricamento")?;
    let (mut h, mut b) = (Sha256::new(), vec![0; 1 << 20]);
    loop {
        let n = f.read(&mut b).ctx("Scaricamento")?;
        if n == 0 {
            break;
        }
        h.update(&b[..n]);
    }
    drop(f);
    let got: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != sha {
        let _ = std::fs::remove_file(&part);
        return Err("Il file scaricato non corrisponde a quello atteso. Riprova più tardi.".into());
    }
    std::fs::rename(&part, dst).ctx("Scaricamento")
}
fn once(url: &str, size: u64, part: &Path, what: &str, p: Prog) -> Res<()> {
    let mut f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(part).ctx("Non riesco a scrivere il modello")?;
    let mut at = f.metadata().map(|m| m.len()).unwrap_or(0);
    if at == size && size > 0 {
        return Ok(());
    }
    if at > size && size > 0 {
        at = 0;
    }
    let net = "Scaricamento non riuscito: controlla la connessione a Internet";
    let mut r = agent().get(url);
    if at > 0 {
        r = r.header("Range", format!("bytes={at}-"));
    }
    let mut r = r.call().ctx(net)?;
    match r.status().as_u16() {
        206 => {}
        200 => at = 0,
        c => return Err(format!("{net} (risposta {c})")),
    }
    f.set_len(at).ctx("Scaricamento")?;
    f.seek(SeekFrom::Start(at)).ctx("Scaricamento")?;
    let mut rd = r.body_mut().with_config().limit(8 << 30).reader();
    let mut b = vec![0; 1 << 17];
    let mut said = 0;
    loop {
        let n = rd.read(&mut b).ctx(net)?;
        if n == 0 {
            break;
        }
        f.write_all(&b[..n]).ctx("Disco pieno o non scrivibile")?;
        at += n as u64;
        if at - said > 400_000 {
            said = at;
            p(if size > 0 { at as f32 / size as f32 * 0.99 } else { 0.5 }, what)?;
        }
    }
    if size > 0 && at != size {
        return Err(format!("{net} (interrotto)"));
    }
    Ok(())
}

pub fn install(dir: &Path, id: &str, p: Prog) -> Res<()> {
    let m = get(id)?;
    if path(dir, id).is_some() {
        return Ok(());
    }
    if m.pick.is_empty() {
        return fetch(m.url, m.sha, m.size, &dir.join(m.file), m.name, p);
    }
    let arc = dir.join(format!("{}.tar.bz2", m.file));
    fetch(m.url, m.sha, m.size, &arc, m.name, &super::part(p, 0., 0.85))?;
    p(0.85, "Estraggo il modello")?;
    let tmp = dir.join(format!("{}.parziale", m.file));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).ctx("Modelli")?;
    let e = "Il modello non si estrae";
    let count = Count { r: std::fs::File::open(&arc).ctx(e)?, n: 0, size: m.size, p };
    let mut t = tar::Archive::new(bzip2_rs::DecoderReader::new(count));
    let mut left = m.pick.len();
    for f in t.entries().ctx(e)? {
        let mut f = f.ctx(e)?;
        let name = f.path().ctx(e)?.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if m.pick.contains(&name.as_str()) {
            let mut o = std::fs::File::create(tmp.join(&name)).ctx(e)?;
            std::io::copy(&mut f, &mut o).map_err(|x| if x.to_string().contains(super::STOP) { super::STOP.into() } else { format!("{e}: {x}") })?;
            left -= 1;
            if left == 0 {
                break;
            }
        }
    }
    if left > 0 {
        return Err(format!("{e}: l'archivio è incompleto."));
    }
    let dst = dir.join(m.file);
    let _ = std::fs::remove_dir_all(&dst);
    std::fs::rename(&tmp, &dst).ctx(e)?;
    let _ = std::fs::remove_file(&arc);
    p(1., m.name)
}
/// Conta i byte letti per mostrare l'avanzamento dell'estrazione.
struct Count<'a> {
    r: std::fs::File,
    n: u64,
    size: u64,
    p: Prog<'a>,
}
impl Read for Count<'_> {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        let n = self.r.read(b)?;
        self.n += n as u64;
        (self.p)(0.85 + 0.15 * self.n as f32 / self.size as f32, "Estraggo il modello").map_err(std::io::Error::other)?;
        Ok(n)
    }
}

pub fn remove(dir: &Path, id: &str) -> Res<()> {
    let m = get(id)?;
    let p = dir.join(m.file);
    if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) }.ctx("Il modello non si elimina")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalogo_coerente() {
        for m in LIST {
            assert_eq!(m.sha.len(), 64);
            assert!(m.url.starts_with("https://github.com/"));
        }
    }
    /// Scarica davvero: `cargo test scarica -- --ignored`
    #[test]
    #[ignore]
    fn scarica_e_riprende() {
        let d = tempfile::tempdir().unwrap();
        let stop = std::sync::atomic::AtomicBool::new(true);
        let p: Prog = &|f, _| if f > 0.4 && stop.load(std::sync::atomic::Ordering::Relaxed) { Err(super::super::STOP.into()) } else { Ok(()) };
        assert_eq!(install(d.path(), "cori", p).unwrap_err(), super::super::STOP);
        assert!(path(d.path(), "cori").is_none());
        stop.store(false, std::sync::atomic::Ordering::Relaxed);
        install(d.path(), "cori", p).unwrap();
        assert!(path(d.path(), "cori").is_some());
    }
    #[test]
    #[ignore]
    fn estrae_il_modello_del_testo() {
        let d = tempfile::tempdir().unwrap();
        let t = std::time::Instant::now();
        install(d.path(), "testo", &|_, _| Ok(())).unwrap();
        eprintln!("{:?}", t.elapsed());
        assert!(path(d.path(), "testo").is_some());
    }
}
