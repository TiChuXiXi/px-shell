//! Read a bounded range. A UTF-8 code point and a CRLF pair belong to the
//! page on which they start, even when their last bytes cross an edge.
use anyhow::{Context, Result, ensure};
use russh_sftp::client::SftpSession;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use unicode_width::UnicodeWidthChar;

pub const EDIT_LIMIT: u64 = 128 * 1024;
pub const PAGE_SIZE: u64 = 64 * 1024;
const PREVIEW_LIMIT: u64 = 1 << 30;
const OVERLAP: u64 = 4;

pub struct Preview {
    pub total: u64,
    pub text: String,
    pub rows: Vec<String>,
}

pub fn count(total: u64) -> u64 {
    total.div_ceil(PAGE_SIZE).max(1)
}

pub async fn read(ftp: &SftpSession, name: &str, page: u64) -> Result<Preview> {
    let mut file = ftp.open(name).await?;
    let total = file
        .metadata()
        .await?
        .size
        .context("服务器未返回文件大小，请下载后查看")?;
    ensure!(total <= PREVIEW_LIMIT, "文件超过 1 GiB，请下载后查看");
    ensure!(page < count(total), "远端文件大小已变化，请重新打开");
    let start = page * PAGE_SIZE;
    let end = (start + PAGE_SIZE).min(total);
    let base = start.saturating_sub(OVERLAP);
    let mut buffer = vec![0; ((end + OVERLAP).min(total) - base) as usize];
    file.seek(std::io::SeekFrom::Start(base)).await?;
    file.read_exact(&mut buffer)
        .await
        .context("无法读取完整页面，请刷新文件")?;
    let text = decode(&buffer, (start - base) as usize, (end - base) as usize)?;
    let rows = wrap(&text);
    Ok(Preview { total, text, rows })
}

fn decode(buf: &[u8], start: usize, end: usize) -> Result<String> {
    let boundary = |mut i: usize| {
        if i > 0 && i < buf.len() {
            if buf[i - 1] == b'\r' && buf[i] == b'\n' {
                return i + 1;
            }
            for _ in 0..3 {
                if !buf.get(i).is_some_and(|b| b & 0xc0 == 0x80) {
                    break;
                }
                i += 1;
            }
        }
        i
    };
    let bytes = &buf[boundary(start)..boundary(end)];
    ensure!(!bytes.contains(&0), "本页含二进制数据，请下载后查看");
    Ok(std::str::from_utf8(bytes)
        .context("本页不是 UTF-8 文本，请下载后查看")?
        .to_owned())
}

fn wrap(text: &str) -> Vec<String> {
    let mut rows = Vec::new();
    for line in text.lines() {
        let mut width = 0;
        let mut row = String::new();
        for c in line.chars() {
            let n = if c == '\t' { 4 } else { c.width().unwrap_or(1) };
            if width + n > 96 || row.len() >= 512 {
                rows.push(std::mem::take(&mut row));
                width = 0;
            }
            if c == '\t' {
                row.push_str("    ")
            } else if c.is_control() {
                row.push('·')
            } else {
                row.push(c)
            }
            width += n;
        }
        rows.push(row);
    }
    if rows.is_empty() {
        rows.push(String::new())
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boundaries() {
        let text = "A天空🌍\r\nB";
        let b = text.as_bytes();
        for i in 1..b.len() {
            let first = decode(b, 0, i).unwrap();
            let second = decode(b, i, b.len()).unwrap();
            assert!(!first.ends_with('\r'));
            assert_eq!(first + &second, text)
        }
        assert!(decode(b"\0", 0, 1).is_err());
        assert!(decode(&[0xff], 0, 1).is_err());
        assert_eq!(count(1 << 30), 16384);
        assert_eq!(count(0), 1);
        assert_eq!(wrap(&"字".repeat(88)).len(), 2);
        assert_eq!(wrap(&"\u{0300}".repeat(65536)).len(), 256);
    }
}
