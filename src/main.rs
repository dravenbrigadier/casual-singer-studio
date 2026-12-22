#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Finestra e ponte tra l'interfaccia e il motore.
use serde_json::Value;
use singer::engine::{studio::Studio, Res, Ui};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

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
        .invoke_handler(tauri::generate_handler![call, show, update_install])
        .run(tauri::generate_context!());
    if let Err(e) = r {
        eprintln!("Casual Singer Studio non si avvia: {e}");
    }
}
