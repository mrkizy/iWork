//! 唯一的应用窗口。WebView 没有文件系统、进程或外部页面权限。
#[cfg(target_os = "linux")]
mod clipboard;
mod dock;
#[cfg(target_os = "macos")]
mod frame_rate;
mod native;
#[cfg(any(target_os = "linux", test))]
mod rendering;

use iwork_client_core::ade::{Desktop, Result, fault};
use prost::Message;
use serde_json::{Value, json};
use std::path::PathBuf;
use tauri::ipc::{Channel, InvokeBody, Request, Response};
use tauri::webview::NewWindowResponse;
use tauri::{Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

const MAIN: &str = "main";

#[tauri::command]
fn attach(app: tauri::AppHandle, client: State<'_, Desktop>, events: Channel<Response>) {
    let client = client.inner().clone();
    tauri::async_runtime::spawn(async move {
        let effects = native::Effects::default();
        client
            .attach(move |patch| {
                if let Err(e) = effects.apply(&app, &patch) {
                    native::warn(&app, &e)
                }
                events.send(Response::new(patch.encode_to_vec())).is_ok()
            })
            .await;
    });
}

#[tauri::command]
async fn upload(client: State<'_, Desktop>, request: Request<'_>) -> Result<Value> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err(fault("缺少文件内容"));
    };
    let pasted = iwork_proto::pb::AdePastedFile::decode(bytes.as_slice()).map_err(fault)?;
    client.upload(&pasted.name, pasted.data.to_vec()).await
}

#[tauri::command]
async fn ui_intent(
    app: tauri::AppHandle,
    client: State<'_, Desktop>,
    action: String,
    op: String,
    args: Value,
) -> Result<Response> {
    let get = |key: &str| args[key].as_str().unwrap_or_default();
    let bytes = match action.as_str() {
        "command" => {
            if op == "settings" {
                native::validate_shortcut(&app, get("shortcut"))?;
            }
            let result = client.command(&op, args, None).await?;
            serde_json::to_vec(&result).map_err(fault)?
        }
        "query" => {
            client
                .query(
                    &op,
                    get("id"),
                    args["before"].as_u64().unwrap_or(0),
                    get("keyword"),
                )
                .await?
        }
        "pick" if op == "directory" => {
            let path = rfd::AsyncFileDialog::new()
                .pick_folder()
                .await
                .map(|p| p.path().to_owned());
            serde_json::to_vec(&path).map_err(fault)?
        }
        "pick" if op == "files" => {
            let paths = rfd::AsyncFileDialog::new()
                .pick_files()
                .await
                .unwrap_or_default()
                .into_iter()
                .map(|f| f.path().to_owned())
                .collect();
            let refs = native::import(&client, paths).await?;
            serde_json::to_vec(&refs).map_err(fault)?
        }
        #[cfg(target_os = "linux")]
        "pick" if op == "clipboard" => {
            serde_json::to_vec(&clipboard::files(&app, &client).await?).map_err(fault)?
        }
        "save" => {
            let filename = std::path::Path::new(get("name"))
                .file_name()
                .and_then(|n| n.to_str())
                .filter(|n| !n.is_empty())
                .unwrap_or("iWork.txt");
            if let Some(path) = rfd::AsyncFileDialog::new()
                .set_file_name(filename)
                .save_file()
                .await
            {
                let data = if op == "file" {
                    client.query("file", "", 0, get("keyword")).await?
                } else {
                    get("text").as_bytes().to_vec()
                };
                path.write(&data).await.map_err(fault)?;
                b"true".to_vec()
            } else {
                b"false".to_vec()
            }
        }
        "open" if op == "link" => {
            let url = tauri::Url::parse(get("url")).map_err(fault)?;
            if !matches!(url.scheme(), "http" | "https") {
                return Err(fault("只可打开网页链接"));
            }
            let cmd = if cfg!(target_os = "macos") {
                "open"
            } else {
                "xdg-open"
            };
            let mut opener = tokio::process::Command::new(cmd);
            #[cfg(target_os = "linux")]
            iwork_client_core::desktop_env::for_user(opener.as_std_mut());
            let status = opener.arg(url.as_str()).status().await.map_err(fault)?;
            if !status.success() {
                return Err(fault("打开链接失败"));
            }
            b"true".to_vec()
        }
        _ => return Err(fault("不支持的操作")),
    };
    Ok(Response::new(bytes))
}

fn is_app_origin(url: &tauri::Url) -> bool {
    match url.scheme() {
        "tauri" => url.host_str() == Some("localhost"),
        "http" | "https" => {
            url.host_str() == Some("tauri.localhost")
                || (cfg!(debug_assertions)
                    && url.host_str() == Some("127.0.0.1")
                    && url.port() == Some(1420))
        }
        _ => false,
    }
}

fn main_window<'a, M: Manager<tauri::Wry>>(m: &'a M) -> WebviewWindowBuilder<'a, tauri::Wry, M> {
    WebviewWindowBuilder::new(m, MAIN, WebviewUrl::App("index.html".into()))
        .title("iWork")
        .inner_size(1280.0, 820.0)
        .min_inner_size(880.0, 640.0)
        .on_navigation(is_app_origin)
        .on_new_window(|_, _| NewWindowResponse::Deny)
}

fn open(app: &tauri::AppHandle, focus_input: bool) {
    if let Some(w) = app.get_webview_window(MAIN) {
        if let Err(e) = w
            .show()
            .and_then(|_| w.unminimize())
            .and_then(|_| w.set_focus())
        {
            tracing::warn!(%e,"could not open window")
        }
        if focus_input && let Err(e) = w.emit("focus-idea", ()) {
            tracing::warn!(%e,"focus request failed")
        }
    }
}

fn dropped(app: tauri::AppHandle, paths: Vec<PathBuf>) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    tauri::async_runtime::spawn(async move {
        let value = if paths.len() == 1 && paths[0].is_dir() {
            json!({"directory":paths[0]})
        } else {
            // 在开始读文件之前让当前输入框认领。切换页面不会改变接收位置。
            let batch = NEXT.fetch_add(1, Ordering::Relaxed).to_string();
            if let Err(e) = app.emit_to(MAIN, "dropped", json!({"begin":batch})) {
                tracing::warn!(%e, "could not start file drop");
                native::warn(&app, "无法开始添加附件，请重试");
                return;
            }
            let client = app.state::<Desktop>();
            match native::import(&client, paths).await {
                Ok(files) => json!({"batch":batch,"files":files}),
                Err(f) => {
                    json!({"batch":batch,"message":f["message"].as_str().unwrap_or("附加文件失败")})
                }
            }
        };
        if let Err(e) = app.emit_to(MAIN, "dropped", value) {
            tracing::warn!(%e,"drop failed");
            native::warn(&app, "无法交付拖入的内容，请重新打开窗口后重试");
        }
    });
}

fn main() {
    #[cfg(target_os = "linux")]
    let graphics = rendering::bootstrap();
    let _log = iwork_client_core::logging::init();
    #[cfg(target_os = "linux")]
    if let Err(error) = graphics {
        tracing::warn!(%error, "early WebKit configuration failed, using window settings");
    }
    tauri::Builder::default()
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _, event| {
                    if event.state == ShortcutState::Pressed {
                        open(app, true)
                    }
                })
                .build(),
        )
        .manage(Desktop::default())
        .invoke_handler(tauri::generate_handler![attach, upload, ui_intent])
        .setup(|app| {
            let client = app.state::<Desktop>().inner().clone();
            tauri::async_runtime::spawn(async move { client.prepare().await });
            let _window = main_window(app).build()?;
            #[cfg(target_os = "macos")]
            frame_rate::configure(&_window);
            #[cfg(target_os = "linux")]
            rendering::configure(&_window);
            Ok(())
        })
        .on_window_event(|w, event| match event {
            WindowEvent::CloseRequested { api, .. } if cfg!(target_os = "macos") => {
                api.prevent_close();
                if let Err(e) = w.hide() {
                    tracing::warn!(%e,"hide window failed")
                }
            }
            WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) => {
                dropped(w.app_handle().clone(), paths.clone())
            }
            _ => {}
        })
        .build(tauri::generate_context!())
        .expect("Tauri 运行时启动失败")
        .run(|app, event| match event {
            #[cfg(target_os = "macos")]
            RunEvent::Reopen { .. } => open(app, false),
            RunEvent::Exit => {
                if let Err(e) = app.global_shortcut().unregister_all() {
                    tracing::warn!(%e,"unregister shortcut failed")
                }
                iwork_client_core::logging::flush_global()
            }
            _ => {}
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_application_origin_can_navigate() {
        assert!(is_app_origin(
            &tauri::Url::parse("tauri://localhost/index.html").unwrap()
        ));
        for url in [
            "tauri://other/",
            "https://localhost/",
            "file:///etc/hosts",
            "https://tauri.localhost.example.org/",
            "http://127.0.0.1:1430/",
        ] {
            assert!(!is_app_origin(&tauri::Url::parse(url).unwrap()));
        }
    }
}
