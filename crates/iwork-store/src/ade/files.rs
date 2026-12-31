//! 附件和证据按摘要存放，读取总是核对长度和内容。
use super::*;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;

#[derive(Clone)]
pub struct Files(pub PathBuf);

fn digest(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
fn io(error: std::io::Error) -> Fault {
    Fault::internal(format!("制品读写失败，{error}"))
}

impl Files {
    pub fn path(&self, hash: &str) -> Result<PathBuf> {
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Fault::invalid("无效的制品摘要"));
        }
        Ok(self
            .0
            .join("attachments/sha256")
            .join(&hash[..2])
            .join(hash))
    }
    pub fn import(&self, file: &Path) -> Result<FileRef> {
        if !file.is_file() {
            return Err(Fault::invalid("附件必须是普通文件"));
        }
        let mut bytes = vec![];
        fs::File::open(file)
            .map_err(io)?
            .take(MAX_ATTACHMENT + 1)
            .read_to_end(&mut bytes)
            .map_err(io)?;
        self.put(
            file.file_name().and_then(|v| v.to_str()).unwrap_or("file"),
            &bytes,
        )
    }
    pub fn put(&self, name: &str, data: &[u8]) -> Result<FileRef> {
        if data.len() as u64 > MAX_ATTACHMENT {
            return Err(Fault::invalid("单个附件不能超过 20 MB"));
        }
        if name.trim().is_empty()
            || name
                .chars()
                .any(|c| c.is_control() || c == '/' || c == '\\')
            || matches!(name, "." | "..")
        {
            return Err(Fault::invalid("无效的附件名称"));
        }
        let hash = digest(data);
        let path = self.path(&hash)?;
        let mime = if data.starts_with(b"\x89PNG\r\n\x1a\n") {
            "image/png"
        } else if data.starts_with(&[255, 216, 255]) {
            "image/jpeg"
        } else if data.starts_with(b"GIF8") {
            "image/gif"
        } else if data.get(8..12) == Some(b"WEBP") {
            "image/webp"
        } else if std::str::from_utf8(data).is_ok() {
            "text/plain"
        } else {
            "application/octet-stream"
        };
        let reference = FileRef {
            id: hash.clone(),
            sha256: hash,
            name: name.into(),
            mime: mime.into(),
            size: data.len() as u64,
        };
        if path.exists() {
            self.read(&reference)?;
            return Ok(reference);
        }
        let parent = path.parent().expect("摘要对象有上级");
        iwork_log::data_dir::create_private_dir(parent).map_err(io)?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent).map_err(io)?;
        tmp.write_all(data).map_err(io)?;
        tmp.as_file().sync_all().map_err(io)?;
        match tmp.persist_noclobber(path) {
            Ok(_) => {}
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => {
                self.read(&reference)?;
            }
            Err(e) => return Err(io(e.error)),
        }
        Ok(reference)
    }

    pub fn read(&self, file: &FileRef) -> Result<Vec<u8>> {
        let path = self.path(&file.sha256)?;
        let mut data = vec![];
        fs::File::open(path)
            .map_err(io)?
            .take(MAX_ATTACHMENT + 1)
            .read_to_end(&mut data)
            .map_err(io)?;
        if data.len() as u64 != file.size
            || file.size > MAX_ATTACHMENT
            || digest(&data) != file.sha256
        {
            return Err(Fault::internal(format!("附件 {} 校验失败", file.name)));
        }
        Ok(data)
    }
}
