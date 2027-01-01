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
            self.verify(&reference)?;
            return Ok(reference);
        }
        let parent = path.parent().expect("摘要对象有上级");
        iwork_log::data_dir::create_private_dir(parent).map_err(io)?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent).map_err(io)?;
        tmp.write_all(data).map_err(io)?;
        self.publish(tmp, reference)
    }

    fn publish(&self, tmp: tempfile::NamedTempFile, reference: FileRef) -> Result<FileRef> {
        let path = self.path(&reference.sha256)?;
        tmp.as_file().sync_all().map_err(io)?;
        match tmp.persist_noclobber(path) {
            Ok(_) => {}
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => {
                self.verify(&reference)?;
            }
            Err(e) => return Err(io(e.error)),
        }
        Ok(reference)
    }

    // 并发产生相同的大记录时校验磁盘内容，避免每个任务再各自读回整份文件。
    fn verify(&self, file: &FileRef) -> Result<()> {
        let mut input = fs::File::open(self.path(&file.sha256)?)
            .map_err(io)?
            .take(MAX_ATTACHMENT + 1);
        let mut hash = Sha256::new();
        let size = std::io::copy(&mut input, &mut hash).map_err(io)?;
        if size != file.size
            || size > MAX_ATTACHMENT
            || format!("{:x}", hash.finalize()) != file.sha256
        {
            return Err(Fault::internal(format!("附件 {} 校验失败", file.name)));
        }
        Ok(())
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

/// 长检查记录的写入句柄。不把每个正在运行的任务的整份记录放进内存。
/// 清洗后的 UTF-8 文本按块追加，只有 finish 完成后才有可引用的摘要。
pub struct CheckLog {
    files: Files,
    temp: tempfile::NamedTempFile,
    hash: Sha256,
    size: u64,
}

impl Files {
    pub fn start_check_log(&self) -> Result<CheckLog> {
        let root = self.0.join("attachments/sha256");
        iwork_log::data_dir::create_private_dir(&root).map_err(io)?;
        Ok(CheckLog {
            files: self.clone(),
            temp: tempfile::NamedTempFile::new_in(root).map_err(io)?,
            hash: Sha256::new(),
            size: 0,
        })
    }
}

impl CheckLog {
    pub fn append(&mut self, text: &str) -> Result<()> {
        let bytes = text.as_bytes();
        if bytes.len() as u64 > MAX_ATTACHMENT - self.size {
            return Err(Fault::invalid("单个检查制品不能超过 20 MB"));
        }
        self.temp.write_all(bytes).map_err(io)?;
        self.hash.update(bytes);
        self.size += bytes.len() as u64;
        Ok(())
    }

    pub fn finish(self) -> Result<FileRef> {
        let hash = format!("{:x}", self.hash.finalize());
        let reference = FileRef {
            id: hash.clone(),
            sha256: hash,
            name: "checks.log".into(),
            mime: "text/plain".into(),
            size: self.size,
        };
        let path = self.files.path(&reference.sha256)?;
        iwork_log::data_dir::create_private_dir(path.parent().expect("制品摘要父目录"))
            .map_err(io)?;
        self.files.publish(self.temp, reference)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t7_i9_streamed_artifact_reuses_verified_objects_and_never_publishes_partial_data() {
        let dir = tempfile::tempdir().unwrap();
        let files = Files(dir.path().into());
        let expected = files.put("checks.log", "first\n第二\n".as_bytes()).unwrap();
        for corrupt in [false, true] {
            let mut log = files.start_check_log().unwrap();
            log.append("first\n").unwrap();
            log.append("第二\n").unwrap();
            if corrupt {
                fs::write(
                    files.path(&expected.sha256).unwrap(),
                    vec![b'x'; expected.size as usize],
                )
                .unwrap();
                assert!(log.finish().is_err());
            } else {
                assert_eq!(log.finish().unwrap(), expected);
            }
        }
        let mut log = files.start_check_log().unwrap();
        log.append("aborted").unwrap();
        drop(log);
        assert!(!files.path(&digest(b"aborted")).unwrap().exists());
        assert_eq!(
            fs::read_dir(dir.path().join("attachments/sha256"))
                .unwrap()
                .count(),
            1
        );
    }

    #[test]
    fn i9_size_limit_is_enforced_across_writes() {
        let dir = tempfile::tempdir().unwrap();
        let files = Files(dir.path().into());
        let mut log = files.start_check_log().unwrap();
        let chunk = "x".repeat(1024 * 1024);
        for _ in 0..20 {
            log.append(&chunk).unwrap()
        }
        assert!(log.append("x").is_err());
        assert_eq!(log.finish().unwrap().size, MAX_ATTACHMENT);
    }
}
