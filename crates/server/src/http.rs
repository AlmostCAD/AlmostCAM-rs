//! The plain HTTP the page and the hub speak to the server, on 127.0.0.1 only: one
//! request per connection, answered HTTP/1.0 and closed, the way the classic server
//! answers. Standard library only.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

/// One request as read off the connection.
#[derive(Clone, Debug, Default)]
pub struct Request {
    pub method: String,
    /// The path as sent, query string included.
    pub target: String,
    pub version: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

/// What a request could not be read as.
#[derive(Debug)]
pub enum ReadError {
    /// The client closed or sent nothing.
    Closed,
    /// A request line or header the server does not read: status and message.
    Bad(u16, String),
}

const MAX_LINE: usize = 65_536;
const MAX_HEADERS: usize = 100;
/// The largest body read (the hub sends at most 16 MB).
pub const MAX_BODY: usize = 64 * 1024 * 1024;

fn read_line(r: &mut impl BufRead) -> Result<Option<String>, ReadError> {
    let mut buf = Vec::new();
    let n = r.by_ref().take(MAX_LINE as u64 + 1).read_until(b'\n', &mut buf).map_err(|_| ReadError::Closed)?;
    if n == 0 {
        return Ok(None);
    }
    if buf.len() > MAX_LINE {
        return Err(ReadError::Bad(414, "Request-URI Too Long".into()));
    }
    while matches!(buf.last(), Some(b'\n' | b'\r')) {
        buf.pop();
    }
    Ok(Some(String::from_utf8_lossy(&buf).into_owned()))
}

/// Read one request: the request line, the headers and a body of `Content-Length`
/// bytes (none on a GET).
pub fn read_request(stream: &mut impl Read) -> Result<Request, ReadError> {
    let mut r = BufReader::new(stream);
    let line = loop {
        match read_line(&mut r)? {
            None => return Err(ReadError::Closed),
            Some(l) if l.is_empty() => continue,
            Some(l) => break l,
        }
    };
    let words: Vec<&str> = line.split_whitespace().collect();
    let (method, target, version) = match words.as_slice() {
        [m, t, v] => (m.to_string(), t.to_string(), v.to_string()),
        [m, t] => (m.to_string(), t.to_string(), "HTTP/0.9".to_string()),
        _ => return Err(ReadError::Bad(400, format!("Bad request syntax ('{line}')"))),
    };
    if !version.starts_with("HTTP/") {
        return Err(ReadError::Bad(400, format!("Bad request version ('{version}')")));
    }
    let mut headers = Vec::new();
    while let Some(h) = read_line(&mut r)? {
        if h.is_empty() {
            break;
        }
        if headers.len() >= MAX_HEADERS {
            return Err(ReadError::Bad(431, "Too many headers".into()));
        }
        if let Some((k, v)) = h.split_once(':') {
            headers.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    let mut req = Request { method, target, version, headers, body: Vec::new() };
    if req.method != "GET" {
        let n: usize = req.header("Content-Length").and_then(|v| v.trim().parse().ok()).unwrap_or(0);
        if n > MAX_BODY {
            return Err(ReadError::Bad(413, "Request Entity Too Large".into()));
        }
        let mut body = vec![0u8; n];
        r.read_exact(&mut body).map_err(|_| ReadError::Closed)?;
        req.body = body;
    }
    Ok(req)
}

/// An answer: its status, content type, body and, for a download, the file's name.
#[derive(Clone, Debug, PartialEq)]
pub struct Response {
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
    pub filename: Option<String>,
}

/// The reason phrase of a status, as the classic server writes it.
pub fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        413 => "Request Entity Too Large",
        414 => "Request-URI Too Long",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        _ => "",
    }
}

/// The error page the classic server answers a method it does not take with (and a
/// request it cannot read), word for word.
pub fn error_page(status: u16, message: &str) -> Response {
    let explain = match status {
        400 => "Bad request syntax or unsupported method",
        413 => "Content larger than server will accept",
        414 => "URI is too long",
        431 => "Header fields are too large",
        501 => "Server does not support this operation",
        _ => "",
    };
    // html.escape(message, quote=False)
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let body = format!(
        "<!DOCTYPE HTML>\n<html lang=\"en\">\n    <head>\n        <meta charset=\"utf-8\">\n        <title>Error response</title>\n    </head>\n    <body>\n        <h1>Error response</h1>\n        <p>Error code: {status}</p>\n        <p>Message: {}.</p>\n        <p>Error code explanation: {status} - {explain}.</p>\n    </body>\n</html>\n",
        esc(message)
    );
    Response { status, content_type: "text/html;charset=utf-8".into(), body: body.into_bytes(), filename: None }
}

/// The current time as an HTTP date: "Mon, 30 Nov 2026 12:34:56 GMT".
pub fn http_date() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let (y, m, d) = civil(days);
    let wd = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"][days.rem_euclid(7) as usize];
    let mon = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][(m - 1) as usize];
    let s = secs.rem_euclid(86_400);
    format!("{wd}, {d:02} {mon} {y} {:02}:{:02}:{:02} GMT", s / 3600, s / 60 % 60, s % 60)
}

fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// The answer's bytes: status line, headers (content type, a download's file name,
/// length, no caching, the connection closed), body - none for a HEAD.
pub fn response_bytes(res: &Response, server: &str, head: bool) -> Vec<u8> {
    let mut h = format!("HTTP/1.0 {} {}\r\nServer: {server}\r\nDate: {}\r\nContent-Type: {}\r\n", res.status, reason(res.status), http_date(), res.content_type);
    if let Some(f) = &res.filename {
        h += &format!("Content-Disposition: attachment; filename=\"{f}\"\r\n");
    }
    h += &format!("Content-Length: {}\r\n", res.body.len());
    if res.content_type.starts_with("text/html;charset") {
        h += "Connection: close\r\n";
    } else {
        h += "Cache-Control: no-store\r\n";
    }
    h += "\r\n";
    let mut out = h.into_bytes();
    if !head {
        out.extend_from_slice(&res.body);
    }
    out
}

/// Serve one connection: read the request, answer it with `handle`, close.
pub fn serve_connection(mut stream: TcpStream, server: &str, handle: &dyn Fn(&Request) -> Response) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(120)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(120)));
    let (res, head) = match read_request(&mut stream) {
        Ok(req) => {
            let head = req.method == "HEAD";
            (handle(&req), head)
        }
        Err(ReadError::Closed) => return,
        Err(ReadError::Bad(s, m)) => (error_page(s, &m), false),
    };
    let _ = stream.write_all(&response_bytes(&res, server, head));
    let _ = stream.flush();
    let _ = stream.shutdown(std::net::Shutdown::Both);
}

/// A query string read the way the classic server reads it (`parse_qs`): `&`-separated
/// `name=value` pairs, `+` a space, `%xx` a byte (UTF-8, a bad sequence replaced), a
/// pair with no value left out; the values of each name in order.
pub fn parse_qs(q: &str) -> Vec<(String, String)> {
    q.split('&')
        .filter(|p| !p.is_empty())
        .filter_map(|p| {
            let (k, v) = p.split_once('=')?;
            let v = unquote_plus(v);
            if v.is_empty() {
                return None;
            }
            Some((unquote_plus(k), v))
        })
        .collect()
}

/// The first value of a name in a parsed query string.
pub fn q_first<'a>(q: &'a [(String, String)], name: &str) -> Option<&'a str> {
    q.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

fn unquote_plus(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                let hex = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
                match hex {
                    Some(v) => {
                        out.push(v);
                        i += 3;
                        continue;
                    }
                    None => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// (path, query) of a request target, the fragment dropped.
pub fn split_target(t: &str) -> (&str, &str) {
    let t = t.split('#').next().unwrap_or("");
    match t.split_once('?') {
        Some((p, q)) => (p, q),
        None => (t, ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_read_off_the_wire() {
        let raw = b"POST /api/blank?x=1 HTTP/1.1\r\nHost: 127.0.0.1\r\ncontent-length: 7\r\n\r\n{\"a\":1}trailing";
        let r = read_request(&mut &raw[..]).unwrap();
        assert_eq!((r.method.as_str(), r.target.as_str(), r.version.as_str()), ("POST", "/api/blank?x=1", "HTTP/1.1"));
        assert_eq!(r.header("Content-Length"), Some("7"));
        assert_eq!(r.body, b"{\"a\":1}");
        let g = read_request(&mut &b"GET / HTTP/1.0\r\n\r\n"[..]).unwrap();
        assert!(g.body.is_empty());
        assert!(matches!(read_request(&mut &b""[..]), Err(ReadError::Closed)));
        assert!(matches!(read_request(&mut &b"NONSENSE\r\n\r\n"[..]), Err(ReadError::Bad(400, _))));
    }

    #[test]
    fn query_strings_read_as_the_classic_server_reads_them() {
        let q = parse_qs("f=1001%2F1001-001.cnc&name=A+B&empty=&f=second&bad=%zz%41");
        assert_eq!(q_first(&q, "f"), Some("1001/1001-001.cnc"));
        assert_eq!(q_first(&q, "name"), Some("A B"));
        assert_eq!(q_first(&q, "empty"), None);
        assert_eq!(q_first(&q, "bad"), Some("%zzA"));
        assert_eq!(split_target("/api/download?f=a#frag"), ("/api/download", "f=a"));
    }

    #[test]
    fn dates_and_answers_are_written_as_http_wants() {
        assert_eq!(civil(20_787), (2026, 11, 30));
        let r = Response { status: 200, content_type: "application/json".into(), body: b"{}".to_vec(), filename: Some("a.cnc".into()) };
        let t = String::from_utf8(response_bytes(&r, "AlmostCAM/0", false)).unwrap();
        assert!(t.starts_with("HTTP/1.0 200 OK\r\nServer: AlmostCAM/0\r\nDate: "));
        assert!(t.contains("\r\nContent-Disposition: attachment; filename=\"a.cnc\"\r\nContent-Length: 2\r\nCache-Control: no-store\r\n\r\n{}"));
        let e = error_page(501, "Unsupported method ('PUT')");
        assert!(String::from_utf8(e.body).unwrap().contains("<p>Message: Unsupported method ('PUT').</p>"));
    }
}
