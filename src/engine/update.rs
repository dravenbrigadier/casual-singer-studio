//! Aggiornamento del programma dalle Release di GitHub.
//!
//! Ogni Release contiene `CasualSingerStudio-Setup-<versione>.exe`. Il programma lo scarica, confronta
//! l'impronta SHA-256 con quella pubblicata da GitHub e lo avvia in silenzio: l'installer aspetta
//! che il programma si chiuda, sostituisce i file e lo riapre.
use super::Res;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

pub const API: &str = "https://api.github.com/repos/dravenbrigadier/casual-singer-studio";
const MAX: u64 = 300 << 20;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Update {
    pub version: String,
    pub notes: String,
    pub date: String,
    pub size: u64,
    #[serde(skip)]
    pub url: String,
    #[serde(skip)]
    pub sha256: String,
}

/// "v1.10.2" -> [1, 10, 2]. Le versioni di prova ("-beta") non sono valide.
pub fn version(s: &str) -> Option<[u32; 3]> {
    let mut v = [0; 3];
    let mut n = 0;
    for p in s.trim().trim_start_matches(['v', 'V']).split('.') {
        *v.get_mut(n)? = p.parse().ok()?;
        n += 1;
    }
    (n >= 2).then_some(v)
}

fn agent(api: &str) -> ureq::Agent {
    ureq::Agent::config_builder()
        .https_only(api.starts_with("https://"))
        .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build())
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(Duration::from_secs(900)))
        .user_agent(concat!("CasualSingerStudio/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn get(api: &str, url: &str, accept: &str) -> Res<ureq::http::Response<ureq::Body>> {
    let r = agent(api).get(url).header("Accept", accept).header("X-GitHub-Api-Version", "2022-11-28");
    r.call().map_err(|e| format!("GitHub non raggiungibile: controlla la connessione a Internet. ({e})"))
}

/// `Ok(None)`: il programma è già aggiornato.
pub fn check(api: &str, current: &str) -> Res<Option<Update>> {
    let mut r = get(api, &format!("{api}/releases/latest"), "application/vnd.github+json")?;
    match r.status().as_u16() {
        200 => {}
        403 | 429 => return Err("GitHub ha rifiutato la richiesta per troppe domande ravvicinate. Riprova tra un'ora.".into()),
        404 => return Err("Su GitHub non c'è ancora nessuna versione pubblicata.".into()),
        c => return Err(format!("GitHub ha risposto con un errore ({c}). Riprova più tardi.")),
    }
    let mut body = vec![];
    r.body_mut().as_reader().take(4 << 20).read_to_end(&mut body).map_err(|e| format!("Risposta di GitHub interrotta: {e}"))?;
    let j: Value = serde_json::from_slice(&body).map_err(|_| "Risposta di GitHub non valida.")?;
    let s = |v: &Value| v.as_str().unwrap_or("").to_string();
    let tag = s(&j["tag_name"]);
    let new = version(&tag).ok_or_else(|| format!("La versione pubblicata ha un nome non riconosciuto: {tag:?}"))?;
    if Some(new) <= version(current) {
        return Ok(None);
    }
    let ver = format!("{}.{}.{}", new[0], new[1], new[2]);
    let name = format!("CasualSingerStudio-Setup-{ver}.exe");
    let a = j["assets"].as_array().and_then(|v| v.iter().find(|a| a["name"] == name.as_str())).ok_or_else(|| format!("La versione {ver} è uscita, ma manca ancora il suo installer. Riprova tra poco."))?;
    let url = s(&a["url"]);
    let sha256 = s(&a["digest"]).strip_prefix("sha256:").unwrap_or("").to_lowercase();
    // Il file viene eseguito: senza impronta, o da un altro indirizzo, non si scarica
    if sha256.len() != 64 || !url.starts_with(&format!("{api}/releases/assets/")) {
        return Err(format!("La versione {ver} non ha un'impronta verificabile: aggiornamento non eseguito."));
    }
    Ok(Some(Update { version: ver, notes: s(&j["body"]), date: s(&j["published_at"]).chars().take(10).collect(), size: a["size"].as_u64().unwrap_or(0), url, sha256 }))
}

/// Scarica l'installer in `dir` e ne verifica l'impronta.
pub fn download(api: &str, u: &Update, dir: &Path, progress: impl Fn(u64)) -> Res<PathBuf> {
    let io = |e: std::io::Error| format!("Scaricamento non riuscito: {e}");
    clean(dir);
    std::fs::create_dir_all(dir).map_err(io)?;
    let part = dir.join("scaricamento.part");
    let r = (|| {
        let mut r = get(api, &u.url, "application/octet-stream")?;
        if r.status().as_u16() != 200 {
            return Err(format!("GitHub non ha consegnato l'installer ({}).", r.status().as_u16()));
        }
        let mut rd = r.body_mut().with_config().limit(MAX).reader();
        let mut f = std::fs::File::create(&part).map_err(io)?;
        let (mut h, mut buf, mut n) = (Sha256::new(), vec![0; 128 << 10], 0u64);
        loop {
            let k = rd.read(&mut buf).map_err(io)?;
            if k == 0 {
                break;
            }
            h.update(&buf[..k]);
            f.write_all(&buf[..k]).map_err(io)?;
            n += k as u64;
            progress(n);
        }
        f.sync_all().map_err(io)?;
        let got: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if got != u.sha256 {
            return Err("Il file scaricato non corrisponde a quello pubblicato: aggiornamento annullato, il programma resta com'era.".into());
        }
        let exe = dir.join(format!("CasualSingerStudio-Setup-{}.exe", u.version));
        std::fs::rename(&part, &exe).map_err(io)?;
        Ok(exe)
    })();
    if r.is_err() {
        clean(dir);
    }
    r
}

/// Toglie i file di un aggiornamento precedente (solo quelli creati da qui).
pub fn clean(dir: &Path) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n == "scaricamento.part" || (n.starts_with("CasualSingerStudio-Setup-") && n.ends_with(".exe")) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Avvia l'installer. Chi chiama deve poi chiudere il programma.
pub fn launch(exe: &Path) -> Res<()> {
    std::process::Command::new(exe).args(["/S", "/AGGIORNA"]).spawn().map(|_| ()).map_err(|e| format!("Impossibile avviare l'installer: {e}"))
}

#[cfg(test)]
mod tests {
    use super::version;
    #[test]
    fn versioni() {
        assert!(version("v0.10.0") > version("0.9.9"));
        assert_eq!(version("1.2"), Some([1, 2, 0]));
        assert_eq!(version("v1.0.0-beta"), None);
        assert_eq!(version(""), None);
    }
}
