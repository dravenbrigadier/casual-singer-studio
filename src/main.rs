#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Finestra e ponte tra l'interfaccia e il motore.
use serde_json::Value;
use singer::engine::{studio::Studio, Res, Ui};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

struct Window(AppHandle);
impl Ui for Window {
    fn emit(&self, event: &str, payload: Value) {
        let _ = self.0.emit(event, payload);
    }
}
type S<'a> = State<'a, Arc<Studio>>;

#[tauri::command]
async fn call(s: S<'_>, cmd: String, args: Value) -> Res<Value> {
    let s = s.inner().clone();
    tokio_blocking(move || s.call(&cmd, args)).await
}
async fn tokio_blocking<T: Send + 'static>(f: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| format!("Errore interno: {e}"))?
}
/// Le immagini della webcam arrivano a blocchi, così come sono.
#[tauri::command]
fn film(s: S<'_>, request: tauri::ipc::Request<'_>) -> Res<()> {
    match request.body() {
        tauri::ipc::InvokeBody::Raw(b) => s.film(b),
        // Se il canale veloce non è disponibile i byte arrivano come elenco di numeri
        tauri::ipc::InvokeBody::Json(v) => {
            let b: Option<Vec<u8>> = v.as_array().map(|a| a.iter().filter_map(|x| x.as_u64().map(|x| x as u8)).collect());
            s.film(&b.ok_or("Immagini non valide.")?)
        }
    }
}
/// Mostra un file o una cartella in Esplora risorse.
#[tauri::command]
fn show(path: String) -> Res<()> {
    let p = std::path::Path::new(&path);
    if p.is_dir() { tauri_plugin_opener::open_path(p, None::<&str>) } else { tauri_plugin_opener::reveal_item_in_dir(p) }.map_err(|e| e.to_string())
}
#[tauri::command]
async fn update_install(app: AppHandle, s: S<'_>) -> Res<()> {
    if !cfg!(windows) {
        return Err("L'installer è disponibile solo per Windows.".into());
    }
    if s.busy() {
        return Err("C'è un lavoro in corso: aspetta che finisca, poi aggiorna.".into());
    }
    let s = s.inner().clone();
    tokio_blocking(move || s.update()).await?;
    app.exit(0);
    Ok(())
}

/// La finestra per la TV. `what`: "schermi", "apri" (`i`: quale schermo, -1 = una finestra normale), "chiudi".
/// Asincrono: su Windows una finestra creata da un comando sincrono blocca il programma.
#[tauri::command]
async fn tv(app: AppHandle, what: String, i: i32) -> Res<Value> {
    let main = app.get_webview_window("main").ok_or("Manca la finestra principale.")?;
    let all = main.available_monitors().map_err(|e| e.to_string())?;
    match what.as_str() {
        "schermi" => {
            let here = main.current_monitor().ok().flatten().map(|m| *m.position());
            Ok(all.iter().map(|m| serde_json::json!({ "w": m.size().width, "h": m.size().height, "qui": Some(*m.position()) == here })).collect())
        }
        "chiudi" => {
            if let Some(w) = app.get_webview_window("tv") {
                w.close().map_err(|e| e.to_string())?;
            }
            Ok(Value::Null)
        }
        _ => {
            if app.get_webview_window("tv").is_some() {
                return Ok(Value::Null);
            }
            let w = WebviewWindowBuilder::new(&app, "tv", WebviewUrl::App("tv.html".into()))
                .title("Casual Singer Studio, testo")
                .inner_size(1120., 630.)
                .background_color(tauri::window::Color(38, 13, 24, 255))
                .focused(false)
                .visible(false)
                .build()
                .map_err(|e| format!("La finestra per la TV non si apre: {e}"))?;
            if let Some(m) = usize::try_from(i).ok().and_then(|i| all.get(i)) {
                // Prima si sposta sullo schermo scelto, poi lo riempie
                let _ = w.set_position(*m.position());
                let _ = w.set_fullscreen(true);
            }
            w.show().map_err(|e| e.to_string())?;
            // I tasti restano alla finestra principale
            let _ = main.set_focus();
            Ok(Value::Null)
        }
    }
}

/// Usato dalla disinstallazione, se l'utente chiede di cancellare anche modelli e impostazioni.
/// Le canzoni, che stanno nella cartella Musica, non si toccano mai.
fn erase() {
    for v in ["LOCALAPPDATA", "APPDATA"] {
        if let Some(d) = std::env::var_os(v) {
            let _ = std::fs::remove_dir_all(std::path::Path::new(&d).join("Casual Singer Studio"));
        }
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--cancella-dati") {
        return erase();
    }
    let r = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let p = app.path();
            let music = p.audio_dir().or_else(|_| p.home_dir())?.join("Casual Singer Studio");
            let s = Studio::new(Arc::new(Window(app.handle().clone())), p.config_dir()?.join("Casual Singer Studio"), p.local_data_dir()?.join("Casual Singer Studio"), music);
            app.manage(s);
            Ok(())
        })
        .on_window_event(|w, e| {
            if w.label() == "tv" {
                if let tauri::WindowEvent::Destroyed = e {
                    let _ = w.app_handle().emit("tv", serde_json::json!({ "chiusa": true }));
                }
                return;
            }
            // Senza la finestra principale quella della TV non serve più
            if let tauri::WindowEvent::Destroyed = e {
                w.app_handle().exit(0);
            }
            // Chiudere durante una registrazione la perderebbe: prima si chiede
            if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                if w.state::<Arc<Studio>>().busy() {
                    api.prevent_close();
                    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
                    let app = w.app_handle().clone();
                    w.dialog()
                        .message("C'è una registrazione o un lavoro in corso. Se chiudi adesso si perde.")
                        .title("Casual Singer Studio")
                        .buttons(MessageDialogButtons::OkCancelCustom("Chiudi lo stesso".into(), "Resta".into()))
                        .show(move |ok| {
                            if ok {
                                app.exit(0);
                            }
                        });
                }
            }
        })
        .invoke_handler(tauri::generate_handler![call, film, show, update_install, tv])
        .run(tauri::generate_context!());
    if let Err(e) = r {
        eprintln!("Casual Singer Studio non si avvia: {e}");
    }
}
