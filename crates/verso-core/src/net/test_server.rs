//! A tiny HTTP server on 127.0.0.1 for tests of anything that fetches, in
//! this crate and in the apps (through `test-support`).

use super::*;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

/// What the test server does with a request for a path.
#[derive(Clone)]
pub enum Reply {
    Ok(Vec<u8>),
    /// Like `Ok`, compressed.
    Gzip(Vec<u8>),
    Status(u16),
    Redirect(String),
    /// Sends headers promising `len` bytes, then stalls.
    Stall(usize),
    /// Never answers.
    Silent,
    /// Like `Ok`, and answers `Range: bytes=N-` with 206.
    Ranged(Vec<u8>),
    /// Promises the whole body, sends the first `n` bytes (of the part
    /// asked for, honouring ranges) and closes the connection.
    Cut(Vec<u8>, usize),
    /// A status with extra header lines (each ending in `\r\n`) and a body.
    Answer(u16, String, Vec<u8>),
    /// Like `Ok`, but chunked: no `Content-Length` to stop on early.
    Chunked(Vec<u8>),
    /// Sends headers and the first `to` bytes (as one chunk), then
    /// waits on the gate before sending the rest: a test can act
    /// while the body is mid-stream.
    Gated(Vec<u8>, usize, Arc<Gate>),
}

/// A one-shot gate for a [`Reply::Gated`]: `wait` blocks until
/// `open` is called.
pub struct Gate {
    open: std::sync::Mutex<bool>,
    cond: std::sync::Condvar,
}

impl Gate {
    pub fn new() -> Arc<Self> {
        Arc::new(Self { open: Mutex::new(false), cond: std::sync::Condvar::new() })
    }

    pub fn wait(&self) {
        let mut open = self.open.lock().unwrap();
        while !*open {
            open = self.cond.wait(open).unwrap();
        }
    }

    pub fn open(&self) {
        let mut open = self.open.lock().unwrap();
        *open = true;
        self.cond.notify_all();
    }
}

/// A request as the test server got it.
#[derive(Clone, Debug, Default)]
pub struct Request {
    pub method: String,
    /// With the query, as sent.
    pub path: String,
    pub user_agent: String,
    pub authorization: String,
    pub accept_encoding: String,
    pub content_type: String,
    /// Every header, its name in lowercase.
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Request {
    /// A decoded parameter of the query or the posted form.
    pub fn param(&self, name: &str) -> Option<String> {
        let query = self.path.split_once('?').map_or("", |(_, q)| q);
        let mut pairs = query.split('&').chain(self.body.split('&')).filter_map(|p| p.split_once('='));
        pairs.find(|(n, _)| *n == name).map(|(_, value)| decode_component(value).unwrap())
    }

    /// A header's value, by its lowercase name.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n == name).map(|(_, value)| value.as_str())
    }
}

/// Percent-decodes a query or form component (`+` is a space).
fn decode_component(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

type Handler = dyn Fn(&Request) -> Reply + Send + Sync;

/// A tiny HTTP/1.1 server on 127.0.0.1 for tests. It records every
/// request.
pub struct Server {
    pub base: String,
    pub requests: Arc<Mutex<Vec<Request>>>,
    /// Each request's path and Range header, if it had one.
    pub ranges: Arc<RangeLog>,
}

type RangeLog = Mutex<Vec<(String, Option<String>)>>;

impl Server {
    pub fn start(routes: Vec<(&str, Reply)>) -> Self {
        let routes: Vec<(String, Reply)> = routes.into_iter().map(|(p, r)| (p.to_string(), r)).collect();
        Self::answering(move |request| {
            routes.iter().find(|(p, _)| *p == request.path).map_or(Reply::Status(404), |(_, r)| r.clone())
        })
    }

    /// A server that works out each reply from the request.
    pub fn answering(handler: impl Fn(&Request) -> Reply + Send + Sync + 'static) -> Self {
        let handler: Arc<Handler> = Arc::new(handler);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let ranges = Arc::new(Mutex::new(Vec::new()));
        let (log, range_log) = (requests.clone(), ranges.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { break };
                let handler = handler.clone();
                let (log, range_log) = (log.clone(), range_log.clone());
                std::thread::spawn(move || serve(stream, &*handler, &log, &range_log));
            }
        });
        Self { base, requests, ranges }
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    pub fn paths(&self) -> Vec<String> {
        self.requests.lock().unwrap().iter().map(|r| r.path.clone()).collect()
    }

    pub fn request(&self, index: usize) -> Request {
        self.requests.lock().unwrap()[index].clone()
    }
}

fn serve(mut stream: TcpStream, handler: &Handler, log: &Mutex<Vec<Request>>, ranges: &RangeLog) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return;
    }
    let mut words = line.split_whitespace().map(str::to_string);
    let mut request = Request { method: words.next().unwrap_or_default(), ..Request::default() };
    request.path = words.next().unwrap_or_default();
    let mut range = None;
    let mut length = 0;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).unwrap_or(0) == 0 || header == "\r\n" {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            let value = value.trim().to_string();
            request.headers.push((name.to_ascii_lowercase(), value.clone()));
            match name.to_ascii_lowercase().as_str() {
                "user-agent" => request.user_agent = value,
                "authorization" => request.authorization = value,
                "accept-encoding" => request.accept_encoding = value,
                "content-type" => request.content_type = value,
                "content-length" => length = value.parse().unwrap(),
                "range" => range = Some(value),
                _ => {}
            }
        }
    }
    let mut body = vec![0; length];
    if reader.read_exact(&mut body).is_err() {
        return;
    }
    request.body = String::from_utf8(body).unwrap();
    ranges.lock().unwrap().push((request.path.clone(), range.clone()));
    log.lock().unwrap().push(request.clone());
    // The offset a `bytes=N-` range asks for.
    let from = range.as_deref().and_then(|r| r.strip_prefix("bytes=")?.strip_suffix('-')?.parse::<usize>().ok());
    let reply = handler(&request);
    let head = |status: &str, extra: &str, len: usize| {
        format!("HTTP/1.1 {status}\r\nContent-Length: {len}\r\nConnection: close\r\n{extra}\r\n")
    };
    let _ = match reply {
        Reply::Ok(body) => {
            stream.write_all(head("200 OK", "", body.len()).as_bytes()).and_then(|()| stream.write_all(&body))
        }
        Reply::Chunked(body) => stream
            .write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n")
            .and_then(|()| {
                body.chunks(16 * 1024)
                    .map(|chunk| {
                        stream
                            .write_all(format!("{:x}\r\n", chunk.len()).as_bytes())
                            .and_then(|()| stream.write_all(chunk))
                            .and_then(|()| stream.write_all(b"\r\n"))
                    })
                    .collect::<Result<Vec<_>, _>>()
                    .and_then(|_| stream.write_all(b"0\r\n\r\n"))
            }),
        Reply::Gated(body, to, gate) => {
            let first = &body[..to.min(body.len())];
            let rest = &body[first.len()..];
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n")
                .and_then(|()| stream.write_all(format!("{:x}\r\n", first.len()).as_bytes()))
                .and_then(|()| stream.write_all(first))
                .and_then(|()| stream.write_all(b"\r\n"))
                .map(|()| gate.wait())
                .and_then(|()| stream.write_all(format!("{:x}\r\n", rest.len()).as_bytes()))
                .and_then(|()| stream.write_all(rest))
                .and_then(|()| stream.write_all(b"\r\n0\r\n\r\n"))
        }
        Reply::Gzip(body) => {
            let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(&body).unwrap();
            let body = encoder.finish().unwrap();
            let header = head("200 OK", "Content-Encoding: gzip\r\n", body.len());
            stream.write_all(header.as_bytes()).and_then(|()| stream.write_all(&body))
        }
        Reply::Status(code) => stream.write_all(head(&format!("{code} Error"), "", 0).as_bytes()),
        Reply::Answer(code, extra, body) => stream
            .write_all(head(&format!("{code} Answer"), &extra, body.len()).as_bytes())
            .and_then(|()| stream.write_all(&body)),
        Reply::Redirect(to) => stream.write_all(head("302 Found", &format!("Location: {to}\r\n"), 0).as_bytes()),
        Reply::Stall(len) => {
            let _ = stream.write_all(head("200 OK", "", len).as_bytes()).and_then(|()| stream.write_all(b"x"));
            std::thread::sleep(Duration::from_secs(5));
            Ok(())
        }
        Reply::Silent => {
            std::thread::sleep(Duration::from_secs(5));
            Ok(())
        }
        Reply::Ranged(body) | Reply::Cut(body, _) if from.is_some_and(|n| n >= body.len()) => {
            let extra = format!("Content-Range: bytes */{}\r\n", body.len());
            stream.write_all(head("416 Range Not Satisfiable", &extra, 0).as_bytes())
        }
        Reply::Ranged(ref body) | Reply::Cut(ref body, _) => {
            let start = from.unwrap_or(0);
            let part = &body[start..];
            let send = match reply {
                Reply::Cut(_, n) => &part[..n.min(part.len())],
                _ => part,
            };
            let header = match from {
                Some(n) => {
                    let extra = format!("Content-Range: bytes {n}-{}/{}\r\n", body.len() - 1, body.len());
                    head("206 Partial Content", &extra, part.len())
                }
                None => head("200 OK", "", part.len()),
            };
            stream.write_all(header.as_bytes()).and_then(|()| stream.write_all(send))
        }
    };
}
