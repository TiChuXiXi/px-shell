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
    pub rows: Vec<Line>,
    pub first_byte: u64,
    pub columns: usize,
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
    let first_byte = base + boundary(&buffer, (start - base) as usize) as u64;
    let rows = wrap(&text, first_byte, 96);
    Ok(Preview {
        total,
        text,
        rows,
        first_byte,
        columns: 96,
    })
}

fn boundary(buf: &[u8], mut i: usize) -> usize {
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
}
fn decode(buf: &[u8], start: usize, end: usize) -> Result<String> {
    let bytes = &buf[boundary(buf, start)..boundary(buf, end)];
    ensure!(!bytes.contains(&0), "本页含二进制数据，请下载后查看");
    Ok(std::str::from_utf8(bytes)
        .context("本页不是 UTF-8 文本，请下载后查看")?
        .to_owned())
}

pub struct Line {
    pub offset: u64,
    pub text: String,
}
impl Preview {
    pub fn layout(&mut self, columns: usize) {
        if columns != self.columns {
            self.rows = wrap(&self.text, self.first_byte, columns);
            self.columns = columns;
        }
    }
    pub fn row_at(&self, offset: u64) -> usize {
        self.rows
            .partition_point(|r| r.offset <= offset)
            .saturating_sub(1)
    }
}
fn wrap(text: &str, base: u64, columns: usize) -> Vec<Line> {
    let mut rows = Vec::new();
    let mut offset = base;
    for raw in text.split_inclusive('\n') {
        let line = raw.trim_end_matches(['\n', '\r']);
        let mut width = 0;
        let mut row = String::new();
        let mut start = offset;
        for (idx, c) in line.char_indices() {
            let n = if c == '\t' { 4 } else { c.width().unwrap_or(1) };
            if width + n > columns || row.len() >= 512 {
                rows.push(Line {
                    offset: start,
                    text: std::mem::take(&mut row),
                });
                width = 0;
                start = offset + idx as u64;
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
        rows.push(Line {
            offset: start,
            text: row,
        });
        offset += raw.len() as u64;
    }
    if rows.is_empty() {
        rows.push(Line {
            offset: base,
            text: String::new(),
        })
    }
    rows
}

#[derive(Debug, Clone)]
pub struct Search {
    pub id: u64,
    pub path: String,
    pub query: String,
    pub start: u64,
}
pub struct Found {
    pub offset: u64,
    pub excerpt: String,
}
#[derive(Default)]
pub struct Batch {
    pub hits: Vec<Found>,
    pub read: u64,
    pub total: u64,
    pub done: bool,
    pub next: Option<u64>,
}

const LIMIT: usize = 1000;
const BLOCK: usize = 128 * 1024;
async fn block(
    file: &mut russh_sftp::client::fs::File,
    start: u64,
    total: u64,
    overlap: usize,
) -> Result<Vec<u8>> {
    if start >= total {
        return Ok(Vec::new());
    }
    let len = (total - start).min((BLOCK + overlap) as u64) as usize;
    file.seek(std::io::SeekFrom::Start(start)).await?;
    let mut bytes = vec![0; len];
    file.read_exact(&mut bytes)
        .await
        .context("读取中断，文件可能已变更")?;
    Ok(bytes)
}

// Search raw UTF-8 bytes. Each block owns starts in [0, BLOCK), with enough
// lookahead to match text that crosses either an SFTP read or a page edge.
pub async fn scan(ftp: &SftpSession, request: Search, link: &crate::remote::Link) -> Result<()> {
    use crate::remote::Event;
    let Search {
        id,
        path,
        query,
        start,
    } = request;
    ensure!(
        !query.is_empty() && query.len() <= 4096,
        "搜索关键词需为 1–4096 字节"
    );
    let mut a = ftp.open(&path).await?;
    let total = a.metadata().await?.size.context("无法获取文件大小")?;
    ensure!(
        total <= PREVIEW_LIMIT && start <= total,
        "文件大小已变化或超过 1 GiB"
    );
    let mut b = ftp.open(&path).await?;
    let mut c = ftp.open(&path).await?;
    let mut d = ftp.open(&path).await?;
    let find = memchr::memmem::Finder::new(query.as_bytes());
    let mut batch = Batch {
        total,
        ..Default::default()
    };
    let mut n = 0;
    let mut at = start;
    let mut next_match = start;
    let mut last = std::time::Instant::now();
    let stride = BLOCK as u64;
    while at < total {
        let overlap = query.len().max(100);
        let blocks = tokio::try_join!(
            block(&mut a, at, total, overlap),
            block(&mut b, at + stride, total, overlap),
            block(&mut c, at + stride * 2, total, overlap),
            block(&mut d, at + stride * 3, total, overlap)
        )?;
        for bytes in [blocks.0, blocks.1, blocks.2, blocks.3] {
            let skip = next_match.saturating_sub(at) as usize;
            for i in find
                .find_iter(&bytes[skip..])
                .map(|i| i + skip)
                .take_while(|i| *i < BLOCK)
            {
                let offset = at + i as u64;
                next_match = offset + query.len() as u64;
                let context = String::from_utf8_lossy(&bytes[i..(i + 100).min(bytes.len())]);
                let excerpt = context
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .trim_end_matches('�')
                    .replace('\t', " ");
                batch.hits.push(Found { offset, excerpt });
                n += 1;
                if n == LIMIT {
                    let next = offset + query.len() as u64;
                    batch.next = (next < total).then_some(next);
                    batch.read = next;
                    batch.done = true;
                    link.send(Event::Matches(id, Ok(batch))).await;
                    return Ok(());
                }
            }
            at += stride;
            if at >= total {
                break;
            }
        }
        if at < total && (last.elapsed().as_millis() > 180 || !batch.hits.is_empty() && n <= 10) {
            batch.read = at;
            link.send(Event::Matches(id, Ok(batch))).await;
            batch = Batch {
                total,
                ..Default::default()
            };
            last = std::time::Instant::now()
        }
    }
    batch.read = total;
    batch.done = true;
    link.send(Event::Matches(id, Ok(batch))).await;
    Ok(())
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
        assert_eq!(wrap(&"字".repeat(88), 0, 96).len(), 2);
        assert_eq!(wrap(&"\u{0300}".repeat(65536), 0, 96).len(), 256);
    }
}
