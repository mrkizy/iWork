//! 两条管道分别拼行，移除常见敏感信息后才允许进入本地检查结果。
//! 只向投影放入小段摘要。命令行、完整制品都不写到后台诊断日志。
use super::*;
use iwork_store::ade::CheckLog;
use tokio::io::{AsyncRead, AsyncReadExt};

const INLINE: usize = 32 * 1024;
const BLOCK: usize = 128 * 1024;
const EXCERPT: usize = 4096;
const LINE_LIMIT: usize = 1024 * 1024;
const REDACTED: &str = "〔已隐藏可能含凭据的输出〕\n";

#[derive(Default)]
struct Pipe {
    line: Vec<u8>,
    too_long: bool,
    private_key: bool,
}

fn sensitive(line: &str) -> bool {
    [
        "authorization",
        "cookie:",
        "password",
        "passwd",
        "bearer ",
        "token=",
        "token:",
        "token\"",
        "token'",
        "token ",
        "api-key",
        "api_key",
        "apikey",
        "api key",
        "access_key",
        "secret",
        "ghp_",
        "gho_",
        "github_pat_",
        "xoxb-",
        "xoxp-",
        "private key",
    ]
    .iter()
    .any(|hint| line.contains(hint))
        || (line.contains("://") && line.contains('@'))
        || line.match_indices("sk-").any(|(i, _)| {
            (i == 0 || !line.as_bytes()[i - 1].is_ascii_alphanumeric()) && line.len() - i > 12
        })
}

impl Pipe {
    fn complete(&mut self, output: &mut String) {
        if self.too_long {
            output.push_str("〔单行超过 1 MiB，已省略〕\n");
            self.too_long = false;
        } else {
            let raw = String::from_utf8_lossy(&self.line);
            let lower = raw.to_ascii_lowercase();
            if lower.contains("-----begin ") && lower.contains("private key") {
                self.private_key = true;
            }
            if self.private_key || sensitive(&lower) {
                output.push_str(REDACTED);
            } else {
                output.extend(raw.chars().filter(|c| !c.is_control() || *c == '\t'));
                output.push('\n');
            }
            if lower.contains("-----end ") && lower.contains("private key") {
                self.private_key = false;
            }
        }
        self.line.clear();
    }

    fn consume(&mut self, mut bytes: &[u8], output: &mut String) {
        if bytes.is_empty() && (!self.line.is_empty() || self.too_long) {
            self.complete(output);
        }
        while !bytes.is_empty() {
            let end = bytes.iter().position(|ch| *ch == b'\n');
            let n = end.unwrap_or(bytes.len());
            if self.line.len() + n > LINE_LIMIT {
                self.too_long = true;
            }
            if !self.too_long {
                self.line.extend_from_slice(&bytes[..n]);
            }
            if end.is_none() {
                break;
            }
            self.complete(output);
            bytes = &bytes[n + 1..];
        }
    }
}

#[derive(Default)]
pub(super) struct Transcript {
    pending: String,
    tail: String,
    written: usize,
    log: Option<CheckLog>,
}

impl Transcript {
    pub fn note(&mut self, text: &str) {
        self.pending.push_str(text);
        self.pending.push('\n');
    }

    async fn flush(&mut self, files: &Files) -> Result<()> {
        let mut block = std::mem::take(&mut self.pending);
        let limit = MAX_ATTACHMENT as usize;
        let take = block.floor_char_boundary(limit.saturating_sub(self.written).min(block.len()));
        self.written = self.written.saturating_add(block.len());
        // 摘要永远反映最后输出，包括超过制品上限后仍要读取的退出状态。
        if block.len() >= EXCERPT {
            // 首字节落在多字节字符内时，宁可少几个字节，也不能从旧块拼接不相邻的内容。
            self.tail.clear();
            self.tail
                .push_str(&block[block.ceil_char_boundary(block.len() - EXCERPT)..]);
        } else {
            let drop = (self.tail.len() + block.len()).saturating_sub(EXCERPT);
            self.tail.drain(..self.tail.ceil_char_boundary(drop));
            self.tail.push_str(&block);
        }
        if take == 0 {
            return Ok(());
        }
        block.truncate(take);
        let files = files.clone();
        let last = self.log.take();
        self.log = Some(
            tokio::task::spawn_blocking(move || -> Result<_> {
                let mut log = match last {
                    Some(l) => l,
                    None => files.start_check_log()?,
                };
                log.append(&block)?;
                Ok(log)
            })
            .await
            .map_err(error)??,
        );
        Ok(())
    }

    pub async fn capture(
        &mut self,
        files: &Files,
        mut out: impl AsyncRead + Unpin,
        mut err: impl AsyncRead + Unpin,
    ) -> Result<()> {
        let mut a = Pipe::default();
        let mut b = Pipe::default();
        let mut ao = [0; 8192];
        let mut be = [0; 8192];
        let (mut stdout, mut stderr) = (true, true);
        while stdout || stderr {
            tokio::select! {
                n=out.read(&mut ao), if stdout => {
                    let n=n.map_err(error)?;
                    stdout=n>0;
                    a.consume(&ao[..n],&mut self.pending);
                }
                n=err.read(&mut be), if stderr => {
                    let n=n.map_err(error)?;
                    stderr=n>0;
                    b.consume(&be[..n],&mut self.pending);
                }
            }
            if self.pending.len() >= BLOCK {
                self.flush(files).await?;
            }
        }
        Ok(())
    }

    pub async fn finish(mut self, files: &Files) -> Result<(String, Option<FileRef>)> {
        if self.log.is_none() && self.pending.len() <= INLINE {
            if self.pending.ends_with('\n') {
                self.pending.pop();
            }
            return Ok((self.pending, None));
        }
        self.flush(files).await?;
        let log = self.log.ok_or_else(|| Fault::internal("缺少检查记录"))?;
        let reference = tokio::task::spawn_blocking(move || log.finish())
            .await
            .map_err(error)??;
        let label = if self.written > MAX_ATTACHMENT as usize {
            "检查记录超过 20 MiB，文件仅含开头部分。以下为最终输出"
        } else {
            "检查记录见 checks.log。以下为末尾输出"
        };
        Ok((format!("〔{label}〕\n{}", self.tail), Some(reference)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i9_masks_before_storing_across_chunks_and_multiline_output() {
        for size in [1, 2, 8, 127] {
            let mut pipe = Pipe::default();
            let mut text = String::new();
            let input = "good ✓\nAuthorization: redact-me\nHTTPS://a:redact-me@host\napi_key=redact-me\n\
                -----BEGIN PRIVATE KEY-----\nredact-me\n-----END PRIVATE KEY-----\n\
                another=ok\n密码检查：已通过\nnormal";
            for part in input.as_bytes().chunks(size) {
                pipe.consume(part, &mut text);
            }
            pipe.consume(&[], &mut text);
            assert!(!text.contains("redact-me"));
            assert!(text.starts_with("good ✓\n"));
            assert!(text.ends_with("another=ok\n密码检查：已通过\nnormal\n"));
            assert_eq!(text.matches(REDACTED).count(), 6);
        }
    }

    #[test]
    fn t7_never_buffers_an_unbounded_line() {
        let mut pipe = Pipe::default();
        let mut text = String::new();
        for _ in 0..200 {
            pipe.consume(&[b'X'; 8192], &mut text);
            assert!(pipe.line.len() <= LINE_LIMIT);
        }
        pipe.consume(b"\nfinal\n", &mut text);
        assert!(text.contains("已省略"));
        assert!(text.ends_with("\nfinal\n"));
        assert!(!text.contains('X'));
    }

    #[tokio::test]
    async fn i9_preview_is_a_contiguous_utf8_suffix_after_every_flush() {
        let dir = tempfile::tempdir().unwrap();
        let files = Files(dir.path().into());
        let mut t = Transcript::default();
        let mut complete = String::new();
        for block in [
            "old bytes\n".to_string(),
            "厚".repeat(EXCERPT),
            "end\n".to_string(),
            "🍂".repeat(EXCERPT / 4 + 1) + "a",
            "🍂".repeat(EXCERPT / 4 + 1) + "ab",
            "🍂".repeat(EXCERPT / 4 + 1) + "abc",
            "é".repeat(EXCERPT / 2) + "!",
            "z".repeat(EXCERPT),
            "x".repeat(EXCERPT - 1),
            "组e\u{301}\n".to_string(),
            String::new(),
        ] {
            complete.push_str(&block);
            t.pending.push_str(&block);
            t.flush(&files).await.unwrap();
            let start = complete.ceil_char_boundary(complete.len().saturating_sub(EXCERPT));
            assert_eq!(t.tail, &complete[start..]);
        }
    }

    #[tokio::test]
    async fn i9_limit_keeps_a_valid_prefix_as_well_as_final_status() {
        let dir = tempfile::tempdir().unwrap();
        let files = Files(dir.path().into());
        let mut t = Transcript::default();
        let value = "左".repeat(65536);
        for _ in 0..110 {
            t.note(&value);
            t.flush(&files).await.unwrap();
        }
        t.note("失败 91");
        let (summary, log) = t.finish(&files).await.unwrap();
        let reference = log.unwrap();
        assert!(summary.contains("仅含开头部分"));
        assert!(summary.ends_with("失败 91\n"));
        assert!(summary.len() < 8192);
        assert!(reference.size <= MAX_ATTACHMENT && reference.size > MAX_ATTACHMENT - 4);
        let path = files.path(&reference.sha256).unwrap();
        assert!(std::fs::read_to_string(path).unwrap().starts_with("左左"));
    }

    #[tokio::test]
    async fn t7_failure_to_publish_is_never_reported_as_success() {
        let dir = tempfile::tempdir().unwrap();
        let files = Files(dir.path().into());
        let mut t = Transcript::default();
        t.note(&"x".repeat(INLINE));
        std::fs::write(dir.path().join("attachments"), b"occupied").unwrap();
        let fault = t.finish(&files).await.unwrap_err();
        assert_eq!(fault.code, Code::Internal);
        assert!(fault.message.contains("制品"));
    }
}
