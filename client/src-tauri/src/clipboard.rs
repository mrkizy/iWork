//! WebKitGTK 收到系统粘贴事件但没给出 File 时，异步读取图片或本机文件地址。
//! 普通文字由浏览器插入。既不请求文字内容，也不把任何地址传给系统打开。
use super::*;
use gtk::{
    Clipboard,
    gdk::{self, Atom},
};
use iwork_client_core::ade::LIMIT;
use tokio::sync::oneshot;

const FORMATS: [(&str, &str); 5] = [
    ("text/uri-list", ""),
    ("image/png", "粘贴图片.png"),
    ("image/jpeg", "粘贴图片.jpg"),
    ("image/gif", "粘贴图片.gif"),
    ("image/webp", "粘贴图片.webp"),
];

enum Input {
    Paths(Vec<PathBuf>),
    Image(&'static str, Vec<u8>),
}

fn local_path(uri: &str) -> Option<PathBuf> {
    let url = tauri::Url::parse(uri).ok()?;
    if url.scheme() != "file" || url.host_str().is_some_and(|host| host != "localhost") {
        return None;
    }
    url.to_file_path().ok()
}

fn read(data: &gtk::SelectionData, name: &'static str) -> Result<Input> {
    let size = data.length();
    if size <= 0 {
        return Err(fault("剪贴板内容已失效，请重新复制。"));
    }
    if size as usize > LIMIT {
        return Err(fault("单个附件不能超过 20 MB"));
    }
    if name.is_empty() {
        Ok(Input::Paths(
            data.uris().iter().filter_map(|s| local_path(s)).collect(),
        ))
    } else {
        Ok(Input::Image(name, data.data()))
    }
}

fn request(tx: oneshot::Sender<Result<Input>>) {
    let clipboard = Clipboard::get(&gdk::SELECTION_CLIPBOARD);
    clipboard.request_contents(&Atom::intern("TARGETS"), move |clipboard, list| {
        let targets = list.targets().unwrap_or_default();
        let selection = FORMATS
            .iter()
            .find(|(mime, _)| targets.contains(&Atom::intern(mime)));
        if let Some(&(mime, name)) = selection {
            clipboard.request_contents(&Atom::intern(mime), move |_, data| {
                // 等待方已超时退出时，丢弃迟到的结果。
                let _ = tx.send(read(data, name));
            });
        } else {
            let _ = tx.send(Ok(Input::Paths(vec![])));
        }
    });
}

pub(super) async fn files(app: &tauri::AppHandle, client: &Desktop) -> Result<Vec<Value>> {
    let (tx, rx) = oneshot::channel();
    app.run_on_main_thread(move || request(tx)).map_err(fault)?;
    let result = tokio::time::timeout(std::time::Duration::from_secs(5), rx)
        .await
        .map_err(|_| fault("读取剪贴板超时，请重试。"))?
        .map_err(|_| fault("系统剪贴板不可用"))??;
    match result {
        Input::Paths(paths) => native::import(client, paths).await,
        Input::Image(name, data) => Ok(vec![client.upload(name, data).await?]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a2_only_local_file_uris_are_paths() {
        assert_eq!(
            local_path("file:///tmp/%E5%9B%BE%201.png"),
            Some(PathBuf::from("/tmp/图 1.png"))
        );
        assert_eq!(
            local_path("file://localhost/tmp/x"),
            Some(PathBuf::from("/tmp/x"))
        );
        for value in [
            "file://remote/tmp/secret",
            "https://example.net/picture.png",
            "data:image/png,ABBA",
            "/tmp/filename",
            "plain text",
        ] {
            assert_eq!(local_path(value), None, "{value}");
        }
    }
}
