//! Quick Look 的媒体流服务：给 <audio>/<video> 提供可拖动的 Range 读取。
//!
//! 纯标准库实现，绑定 127.0.0.1 的随机端口，URL 里带一次性 token。
//! 不引入 asset 协议（那需要联网拉 http-range），离线构建依然可用。

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn b64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for c in data.chunks(3) {
        let b0 = c[0];
        let b1 = *c.get(1).unwrap_or(&0);
        let b2 = *c.get(2).unwrap_or(&0);
        out.push(B64[(b0 >> 2) as usize] as char);
        out.push(B64[(((b0 & 3) << 4) | (b1 >> 4)) as usize] as char);
        out.push(if c.len() > 1 { B64[(((b1 & 15) << 2) | (b2 >> 6)) as usize] as char } else { '=' });
        out.push(if c.len() > 2 { B64[(b2 & 63) as usize] as char } else { '=' });
    }
    out
}

fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let mut rev = [255u8; 256];
    for (i, &c) in B64.iter().enumerate() {
        rev[c as usize] = i as u8;
    }
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut acc = 0u32;
    let mut bits = 0u32;
    for &c in s.as_bytes() {
        if c == b'=' { break; }
        let v = rev[c as usize];
        if v == 255 { return None; }
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1u32 << bits) - 1;
        }
    }
    Some(out)
}

struct StreamServer {
    port: u16,
    token: String,
}

static SERVER: OnceLock<StreamServer> = OnceLock::new();

pub fn start() {
    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(l) => l,
        Err(e) => {
            eprintln!("媒体流服务启动失败：{e}");
            return;
        }
    };
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let token = format!("{:x}{:x}", nanos, std::process::id());
    let _ = SERVER.set(StreamServer { port, token: token.clone() });
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let token = token.clone();
            std::thread::spawn(move || serve(stream, &token));
        }
    });
}

#[tauri::command]
pub fn media_url(path: String) -> Result<String, String> {
    let s = SERVER.get().ok_or_else(|| "媒体服务还没准备好".to_string())?;
    Ok(format!(
        "http://127.0.0.1:{}/{}/{}",
        s.port,
        s.token,
        b64_encode(path.as_bytes())
    ))
}

fn short(stream: &mut TcpStream, status: &str) {
    let msg = format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    let _ = stream.write_all(msg.as_bytes());
}

fn parse_range(value: &str, total: u64) -> Option<(u64, u64)> {
    let spec = value.trim().strip_prefix("bytes=")?;
    let (a, b) = spec.split_once('-')?;
    let start = if a.is_empty() { 0 } else { a.parse().ok()? };
    let end = if b.is_empty() {
        total.saturating_sub(1)
    } else {
        b.parse().ok()?
    };
    if start > end || start >= total {
        return None;
    }
    Some((start, end.min(total - 1)))
}

fn content_type(path: &std::path::Path) -> &'static str {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "mp3" | "m3a" => "audio/mpeg",
        "wav" => "audio/wav",
        "m4a" | "m4b" => "audio/mp4",
        "aac" => "audio/aac",
        "ogg" | "oga" => "audio/ogg",
        "flac" => "audio/flac",
        "wma" => "audio/x-ms-wma",
        "opus" => "audio/opus",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "wmv" => "video/x-ms-wmv",
        "mpeg" | "mpg" => "video/mpeg",
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "txt" | "md" => "text/plain; charset=utf-8",
        "json" => "application/json",
        _ => "application/octet-stream",
    }
}

fn response_header(
    partial: bool,
    path: &std::path::Path,
    len: u64,
    start: u64,
    end: u64,
    total: u64,
) -> String {
    let extra = if partial {
        format!("Content-Range: bytes {start}-{end}/{total}\r\n")
    } else {
        String::new()
    };
    format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\n{}Accept-Ranges: bytes\r\nConnection: close\r\n\r\n",
        if partial { "206 Partial Content" } else { "200 OK" },
        content_type(path),
        len,
        extra
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_roundtrip() {
        let raw = r"C:\Users\测试\音乐\周杰伦 - 稻香.mp3".as_bytes();
        let enc = b64_encode(raw);
        assert_eq!(b64_decode(&enc).unwrap(), raw);
    }

    #[test]
    fn range() {
        assert_eq!(parse_range("bytes=0-99", 1000), Some((0, 99)));
        assert_eq!(parse_range("bytes=500-", 1000), Some((500, 999)));
        assert_eq!(parse_range("bytes=9999-", 1000), None);
    }

    #[test]
    fn response_headers() {
        let full = response_header(
            false,
            std::path::Path::new("a.mp3"),
            1000,
            0,
            999,
            1000,
        );
        assert!(full.starts_with("HTTP/1.1 200 OK"));
        assert!(full.contains("Content-Type: audio/mpeg"));
        assert!(full.contains("Accept-Ranges: bytes"));

        let partial = response_header(
            true,
            std::path::Path::new("a.mp4"),
            10,
            10,
            19,
            1000,
        );
        assert!(partial.starts_with("HTTP/1.1 206 Partial Content"));
        assert!(partial.contains("Content-Range: bytes 10-19/1000"));
        assert!(partial.contains("Content-Length: 10"));
    }
}

fn serve(mut stream: TcpStream, token: &str) {
    let mut buf = [0u8; 8192];
    let n = match stream.read(&mut buf) {
        Ok(n) if n > 0 => n,
        _ => return,
    };
    let req = String::from_utf8_lossy(&buf[..n]);
    let first = req.lines().next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("");
    let uri = parts.next().unwrap_or("");
    if method != "GET" && method != "HEAD" {
        short(&mut stream, "405 Method Not Allowed");
        return;
    }
    let rest = uri.trim_start_matches('/');
    let (tok, payload) = match rest.split_once('/') {
        Some(x) => x,
        None => { short(&mut stream, "400 Bad Request"); return; }
    };
    if tok != token {
        short(&mut stream, "403 Forbidden");
        return;
    }
    let path = match b64_decode(payload).and_then(|b| String::from_utf8(b).ok()) {
        Some(p) => std::path::PathBuf::from(p),
        None => { short(&mut stream, "400 Bad Request"); return; }
    };
    let file = match File::open(&path) {
        Ok(f) => f,
        Err(_) => { short(&mut stream, "404 Not Found"); return; }
    };
    let total = file.metadata().map(|m| m.len()).unwrap_or(0);
    let range = req.lines().find(|l| l.to_ascii_lowercase().starts_with("range:"));

    let (start, end, partial) = match range {
        Some(line) => {
            let value = line.split_once(':').map(|x| x.1.trim()).unwrap_or("");
            match parse_range(value, total) {
                Some(x) => (x.0, x.1, true),
                None => {
                    let msg = format!(
                        "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    );
                    let _ = stream.write_all(msg.as_bytes());
                    return;
                }
            }
        }
        None => (0u64, total.saturating_sub(1), false),
    };

    let len = end - start + 1;
    let header = response_header(partial, &path, len, start, end, total);
    let _ = stream.write_all(header.as_bytes());
    if method == "HEAD" {
        return;
    }

    let mut file = file;
    if file.seek(SeekFrom::Start(start)).is_err() {
        return;
    }
    let mut remaining = len;
    let mut chunk = [0u8; 64 * 1024];
    while remaining > 0 {
        let want = (remaining as usize).min(chunk.len());
        let got = match file.read(&mut chunk[..want]) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => break,
        };
        if stream.write_all(&chunk[..got]).is_err() {
            break;
        }
        remaining -= got as u64;
    }
}
