//! Local HTTP proxy for provider streams.
//!
//! Media servers such as googlevideo grant each stream URL a limited byte quota
//! per TCP connection and reject reused/multiplexed connections, so provider
//! URLs are played through this loopback proxy: it fetches 1 MiB chunks on
//! demand over HTTP/1.1 (fresh connection per chunk), supports random-access
//! Range requests for instant seeking without downloading intermediate chunks,
//! deduplicates concurrent fetches for the same chunk, and preserves the
//! upstream `Content-Type`.
//!
//! URLs live only in memory (never on disk, never in the frontend) and the
//! listener is bound strictly to `127.0.0.1`.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Duration;

use crate::error::{AppError, ErrorCode};

/// Upstream range size per request (1 MiB). Large enough to minimize round
/// trips while staying inside per-connection quotas.
const CHUNK_BYTES: u64 = 1_048_576;
/// Retries per chunk on transient upstream read/connect errors.
const MAX_CHUNK_RETRIES: usize = 3;
/// Maximum lightweight stream URL registrations kept so queued collections don't evict active URLs.
const MAX_REGISTERED_URLS: usize = 64;
/// Maximum active stream sources retaining audio chunk buffers in RAM (2 x 12 MiB = 24 MiB ceiling).
const MAX_ACTIVE_SOURCES: usize = 2;
/// Per-stream in-memory chunk buffer ceiling (12 MiB; ~10-12 min of Opus audio).
const MAX_SOURCE_CACHED_BYTES: u64 = 12 * 1024 * 1024;
/// Hard per-stream offset cap (256 MiB, matching AGENTS.md guardrails).
const MAX_STREAM_BYTES: u64 = 256 * 1024 * 1024;
const USER_AGENT: &str = "Muse/0.1.0 (desktop music player)";

struct ProxyState {
    port: u16,
    urls: Mutex<HashMap<u64, String>>,
    url_order: Mutex<VecDeque<u64>>,
    sources: Mutex<HashMap<u64, Arc<Source>>>,
    source_order: Mutex<VecDeque<u64>>,
    next_id: AtomicU64,
}

static PROXY: OnceLock<Option<ProxyState>> = OnceLock::new();
static HTTP_CLIENT: OnceLock<Option<reqwest::blocking::Client>> = OnceLock::new();

fn http_client() -> Result<&'static reqwest::blocking::Client, std::io::Error> {
    HTTP_CLIENT
        .get_or_init(|| {
            reqwest::blocking::Client::builder()
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(60))
                // Media servers enforce a byte quota per TCP connection and reject
                // later ranges on a reused/multiplexed connection.
                .http1_only()
                .pool_max_idle_per_host(0)
                .user_agent(USER_AGENT)
                .build()
                .ok()
        })
        .as_ref()
        .ok_or_else(|| std::io::Error::other("HTTP client unavailable"))
}

fn proxy() -> Option<&'static ProxyState> {
    PROXY.get_or_init(start).as_ref()
}

fn start() -> Option<ProxyState> {
    let listener = TcpListener::bind("127.0.0.1:0").ok()?;
    let port = listener.local_addr().ok()?.port();
    std::thread::Builder::new()
        .name("spot-stream-proxy".into())
        .spawn(move || accept_loop(listener))
        .ok()?;
    Some(ProxyState {
        port,
        urls: Mutex::new(HashMap::new()),
        url_order: Mutex::new(VecDeque::new()),
        sources: Mutex::new(HashMap::new()),
        source_order: Mutex::new(VecDeque::new()),
        next_id: AtomicU64::new(1),
    })
}

/// Registers `url` and returns a loopback URL mpv can play.
pub fn playable_url(url: &str) -> Result<String, AppError> {
    let proxy = proxy()
        .ok_or_else(|| AppError::new(ErrorCode::AudioDevice, "Stream proxy could not start"))?;
    let id = proxy.next_id.fetch_add(1, Ordering::Relaxed);
    {
        let mut urls = lock(&proxy.urls);
        urls.insert(id, url.to_string());
    }
    {
        let mut order = lock(&proxy.url_order);
        order.push_back(id);
        while order.len() > MAX_REGISTERED_URLS {
            if let Some(evict_id) = order.pop_front() {
                lock(&proxy.urls).remove(&evict_id);
                lock(&proxy.sources).remove(&evict_id);
                lock(&proxy.source_order).retain(|&sid| sid != evict_id);
            }
        }
    }
    Ok(format!("http://127.0.0.1:{}/stream/{id}", proxy.port))
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn accept_loop(listener: TcpListener) {
    for connection in listener.incoming() {
        let Ok(stream) = connection else { continue };
        let _ = std::thread::Builder::new()
            .name("spot-stream-proxy-conn".into())
            .spawn(move || serve(stream));
    }
}

fn serve(mut client: TcpStream) {
    let Some(request) = read_request(&mut client) else {
        return;
    };
    let Some(id) = request
        .path
        .strip_prefix("/stream/")
        .and_then(|rest| rest.parse::<u64>().ok())
    else {
        let _ = respond_status(&mut client, "404 Not Found");
        return;
    };
    let Some(source) = get_source(id) else {
        let _ = respond_status(&mut client, "404 Not Found");
        return;
    };
    if let Err(err) = stream_media(&mut client, &source, request.is_head, request.range) {
        eprintln!("stream_proxy id={id} range={:?} error={err}", request.range);
    }
}

/// One shared upstream source per registered URL with random-access chunk
/// caching so seeks fetch only the target range without waiting on earlier bytes.
fn get_source(id: u64) -> Option<Arc<Source>> {
    let proxy = proxy()?;
    let url = lock(&proxy.urls).get(&id).cloned()?;
    let source = {
        let mut sources = lock(&proxy.sources);
        Arc::clone(sources.entry(id).or_insert_with(|| {
            Arc::new(Source {
                url,
                inner: Mutex::new(SourceState {
                    chunks: HashMap::new(),
                    chunk_order: VecDeque::new(),
                    cached_bytes: 0,
                    in_flight: HashSet::new(),
                    forbidden: false,
                    total: None,
                    content_type: None,
                }),
                wake: Condvar::new(),
            })
        }))
    };
    {
        let mut order = lock(&proxy.source_order);
        order.retain(|&sid| sid != id);
        order.push_back(id);
        while order.len() > MAX_ACTIVE_SOURCES {
            if let Some(evict_id) = order.pop_front() {
                lock(&proxy.sources).remove(&evict_id);
            }
        }
    }
    Some(source)
}

struct Source {
    url: String,
    inner: Mutex<SourceState>,
    wake: Condvar,
}

struct SourceState {
    /// Cached chunks keyed by `offset / CHUNK_BYTES`. Each value holds the bytes
    /// starting at `chunk_idx * CHUNK_BYTES`.
    chunks: HashMap<u64, Vec<u8>>,
    /// Insertion order for bounded LRU chunk eviction (chunk 0 is preserved for container headers).
    chunk_order: VecDeque<u64>,
    cached_bytes: u64,
    /// Chunk indices currently being fetched by a worker thread.
    in_flight: HashSet<u64>,
    /// Set when upstream explicitly rejects the stream URL with HTTP 403 so we
    /// stop hammering upstream and let mpv fail cleanly instead of looping.
    forbidden: bool,
    total: Option<u64>,
    content_type: Option<String>,
}

impl Source {
    /// Ensures chunk 0 has been fetched so `total` and `content_type` are known
    /// before HTTP response headers are written.
    fn ensure_started(&self) -> std::io::Result<(Option<u64>, String)> {
        self.ensure_chunk(0)?;
        let guard = lock(&self.inner);
        let ct = guard
            .content_type
            .clone()
            .unwrap_or_else(|| "application/octet-stream".to_string());
        Ok((guard.total, ct))
    }

    /// Reads up to `len` bytes starting at `offset`, fetching only the chunk
    /// containing `offset` on demand (empty vec at EOF).
    fn read(&self, offset: u64, len: usize) -> std::io::Result<Vec<u8>> {
        if len == 0 {
            return Ok(Vec::new());
        }
        let chunk_idx = offset / CHUNK_BYTES;
        let inner_offset = (offset % CHUNK_BYTES) as usize;
        self.ensure_chunk(chunk_idx)?;
        let guard = lock(&self.inner);
        if let Some(total) = guard.total
            && offset >= total
        {
            return Ok(Vec::new());
        }
        let Some(chunk) = guard.chunks.get(&chunk_idx) else {
            return Ok(Vec::new());
        };
        if inner_offset >= chunk.len() {
            return Ok(Vec::new());
        }
        let end = (inner_offset + len).min(chunk.len());
        Ok(chunk[inner_offset..end].to_vec())
    }

    /// Ensures `chunk_idx` is cached in memory. Concurrent callers for the same
    /// chunk wait on the condvar while callers for other chunks proceed in parallel.
    fn ensure_chunk(&self, chunk_idx: u64) -> std::io::Result<()> {
        loop {
            let mut guard = lock(&self.inner);
            if guard.chunks.contains_key(&chunk_idx) {
                return Ok(());
            }
            if guard.forbidden {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "upstream returned HTTP 403",
                ));
            }
            if let Some(total) = guard.total
                && chunk_idx * CHUNK_BYTES >= total
            {
                return Ok(());
            }
            if guard.in_flight.contains(&chunk_idx) {
                let _guard = self
                    .wake
                    .wait(guard)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                continue;
            }
            let total = guard.total;
            guard.in_flight.insert(chunk_idx);
            drop(guard);

            let result = self.fetch_chunk(chunk_idx, total);
            let mut guard = lock(&self.inner);
            guard.in_flight.remove(&chunk_idx);
            match result {
                Ok((body, parsed_total, content_type)) => {
                    if guard.total.is_none() {
                        guard.total = parsed_total;
                    }
                    if guard.content_type.is_none() {
                        guard.content_type = content_type;
                    }
                    let new_size = body.len() as u64;
                    if !guard.chunks.contains_key(&chunk_idx) {
                        // Evict oldest non-header chunks to stay under MAX_SOURCE_CACHED_BYTES.
                        while guard.cached_bytes + new_size > MAX_SOURCE_CACHED_BYTES {
                            let Some(oldest) = guard.chunk_order.pop_front() else {
                                break;
                            };
                            if let Some(removed) = guard.chunks.remove(&oldest) {
                                guard.cached_bytes =
                                    guard.cached_bytes.saturating_sub(removed.len() as u64);
                            }
                        }
                        guard.cached_bytes += new_size;
                        guard.chunks.insert(chunk_idx, body);
                        if chunk_idx != 0 {
                            guard.chunk_order.push_back(chunk_idx);
                        }
                    }
                    self.wake.notify_all();
                    return Ok(());
                }
                Err(err) => {
                    if err.kind() == std::io::ErrorKind::PermissionDenied {
                        // Upstream explicitly rejected this URL (403); stop retrying.
                        guard.forbidden = true;
                    }
                    self.wake.notify_all();
                    return Err(err);
                }
            }
        }
    }

    /// Downloads one full `CHUNK_BYTES` window (looping over short 206 responses
    /// when servers throttle per-request size) with small transient-error retries.
    fn fetch_chunk(
        &self,
        chunk_idx: u64,
        known_total: Option<u64>,
    ) -> std::io::Result<(Vec<u8>, Option<u64>, Option<String>)> {
        let chunk_start = chunk_idx * CHUNK_BYTES;
        if chunk_start >= MAX_STREAM_BYTES {
            return Err(std::io::Error::other(
                "stream exceeded 256 MiB in-memory limit",
            ));
        }
        let chunk_end = match known_total {
            Some(t) if t > chunk_start => (chunk_start + CHUNK_BYTES - 1).min(t - 1),
            Some(_) => return Ok((Vec::new(), known_total, None)),
            None => chunk_start + CHUNK_BYTES - 1,
        };
        let target_len = (chunk_end - chunk_start + 1) as usize;

        let client = http_client()?;
        let mut buf = Vec::with_capacity(target_len.min(CHUNK_BYTES as usize));
        let mut parsed_total = known_total;
        let mut content_type: Option<String> = None;
        let mut retries = 0usize;

        while buf.len() < target_len {
            let req_start = chunk_start + buf.len() as u64;
            let req_end = match parsed_total {
                Some(t) if t > req_start => chunk_end.min(t - 1),
                Some(_) => break,
                None => chunk_end,
            };
            let fetched = (|| {
                let response = client
                    .get(&self.url)
                    .header(
                        reqwest::header::RANGE,
                        format!("bytes={req_start}-{req_end}"),
                    )
                    .header(reqwest::header::CONNECTION, "close")
                    .send()
                    .map_err(|_| std::io::Error::other("upstream request failed"))?;
                let status = response.status();
                if status == reqwest::StatusCode::RANGE_NOT_SATISFIABLE {
                    return Ok((Vec::new(), None, None, true));
                }
                if status == reqwest::StatusCode::FORBIDDEN {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        "upstream returned HTTP 403",
                    ));
                }
                if !status.is_success() {
                    return Err(std::io::Error::other(format!(
                        "upstream returned HTTP {}",
                        status.as_u16()
                    )));
                }
                let ct = response
                    .headers()
                    .get(reqwest::header::CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    .map(|ct| ct.split(';').next().unwrap_or(ct).trim().to_string())
                    .filter(|ct| !ct.is_empty());
                let total = response
                    .headers()
                    .get(reqwest::header::CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok())
                    .and_then(parse_content_range)
                    .map(|(_, t)| t);
                let is_partial = status == reqwest::StatusCode::PARTIAL_CONTENT;
                let body = response
                    .bytes()
                    .map_err(|_| std::io::Error::other("upstream body read failed"))?;
                let is_eof = !is_partial || body.is_empty();
                Ok((body.to_vec(), total, ct, is_eof))
            })();

            match fetched {
                Ok((body, total, ct, is_eof)) => {
                    if parsed_total.is_none() {
                        parsed_total = total;
                    }
                    if content_type.is_none() {
                        content_type = ct;
                    }
                    buf.extend_from_slice(&body);
                    if is_eof {
                        if parsed_total.is_none() {
                            parsed_total = Some(chunk_start + buf.len() as u64);
                        }
                        break;
                    }
                    if let Some(t) = parsed_total
                        && chunk_start + buf.len() as u64 >= t
                    {
                        break;
                    }
                    retries = 0;
                }
                Err(err) => {
                    // Never retry HTTP 403 — hammering a rejected URL worsens rate limits.
                    if err.kind() == std::io::ErrorKind::PermissionDenied
                        || retries >= MAX_CHUNK_RETRIES
                    {
                        return Err(err);
                    }
                    retries += 1;
                }
            }
        }

        Ok((buf, parsed_total, content_type))
    }
}

#[derive(Default)]
struct Request {
    path: String,
    is_head: bool,
    range: Option<(u64, Option<u64>)>,
}

fn read_request(client: &mut TcpStream) -> Option<Request> {
    client
        .set_read_timeout(Some(Duration::from_secs(10)))
        .ok()?;
    let mut reader = BufReader::new(client.try_clone().ok()?);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut parts = line.split_whitespace();
    let method = parts.next()?;
    let is_head = method.eq_ignore_ascii_case("HEAD");
    let path = parts.next()?.to_string();

    let mut range = None;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).ok()? == 0 {
            break;
        }
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':')
            && name.trim().eq_ignore_ascii_case("range")
        {
            range = parse_range(value.trim());
        }
    }
    Some(Request {
        path,
        is_head,
        range,
    })
}

/// Parses `bytes=start-[end]`; only the first range is honoured.
fn parse_range(value: &str) -> Option<(u64, Option<u64>)> {
    let spec = value.strip_prefix("bytes=")?;
    let first = spec.split(',').next()?;
    let (start, end) = first.split_once('-')?;
    let start: u64 = start.trim().parse().ok()?;
    let end = end.trim();
    let end = if end.is_empty() {
        None
    } else {
        Some(end.parse().ok()?)
    };
    Some((start, end.filter(|end| *end >= start)))
}

fn stream_media(
    client: &mut TcpStream,
    source: &Source,
    is_head: bool,
    range: Option<(u64, Option<u64>)>,
) -> std::io::Result<()> {
    let (total, content_type) = source.ensure_started()?;

    let (start, end) = match (range, total) {
        (Some((start, Some(end))), Some(total)) if total > 0 => (start, end.min(total - 1)),
        (Some((start, None)), Some(total)) if total > 0 => (start, total - 1),
        (Some((start, Some(end))), _) => (start, end),
        (Some((start, None)), _) => (start, u64::MAX),
        (None, Some(total)) if total > 0 => (0, total - 1),
        (None, _) => (0, u64::MAX),
    };

    if let Some(total) = total
        && total > 0
        && start >= total
    {
        return respond_status(client, "416 Range Not Satisfiable");
    }

    // Verify the starting chunk is actually available before committing to a
    // 206/200 header. Returning 502 on upstream 403 makes mpv report a real
    // playback error instead of treating a dropped socket as EOF and skipping tracks.
    if !is_head && let Err(err) = source.ensure_chunk(start / CHUNK_BYTES) {
        let status = if err.kind() == std::io::ErrorKind::PermissionDenied {
            "403 Forbidden"
        } else {
            "502 Bad Gateway"
        };
        let _ = respond_status(client, status);
        return Err(err);
    }

    let status = match (range.is_some(), total) {
        (true, Some(total)) if total > 0 => {
            format!("206 Partial Content\r\nContent-Range: bytes {start}-{end}/{total}")
        }
        _ => "200 OK".to_string(),
    };
    let mut head =
        format!("HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nAccept-Ranges: bytes\r\n");
    if end != u64::MAX {
        head.push_str(&format!("Content-Length: {}\r\n", end - start + 1));
    }
    head.push_str("Connection: close\r\n\r\n");
    client.write_all(head.as_bytes())?;
    if is_head {
        return client.flush();
    }

    let mut position = start;
    while position <= end {
        let remaining = if end == u64::MAX {
            CHUNK_BYTES as usize
        } else {
            (end - position + 1).min(CHUNK_BYTES) as usize
        };
        let body = source.read(position, remaining)?;
        if body.is_empty() {
            break;
        }
        if client.write_all(&body).is_err() {
            break;
        }
        position += body.len() as u64;
    }
    client.flush()
}

/// Parses `bytes start-end/total`.
fn parse_content_range(value: &str) -> Option<(u64, u64)> {
    let rest = value.strip_prefix("bytes ")?;
    let (range, total) = rest.split_once('/')?;
    let (start, _end) = range.split_once('-')?;
    Some((start.parse().ok()?, total.parse().ok()?))
}

fn respond_status(client: &mut TcpStream, status: &str) -> std::io::Result<()> {
    client.write_all(
        format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_open_and_bounded_ranges() {
        assert_eq!(parse_range("bytes=0-"), Some((0, None)));
        assert_eq!(parse_range("bytes=1024-2047"), Some((1024, Some(2047))));
        assert_eq!(parse_range("bytes=10-5"), Some((10, None)));
        assert_eq!(parse_range("items=0-1"), None);
    }

    #[test]
    fn parses_content_range() {
        assert_eq!(
            parse_content_range("bytes 0-1048575/4250167"),
            Some((0, 4250167))
        );
        assert_eq!(parse_content_range("garbage"), None);
    }

    #[test]
    fn registers_distinct_proxy_urls() {
        let first = playable_url("https://example.com/a").unwrap();
        let second = playable_url("https://example.com/b").unwrap();
        assert!(first.starts_with("http://127.0.0.1:"));
        assert_ne!(first, second);
    }

    #[test]
    fn random_access_seek_skips_middle_chunks() {
        let total = (CHUNK_BYTES * 3 + 128) as usize;
        let payload: Vec<u8> = (0..total).map(|i| (i % 251) as u8).collect();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let requests = Arc::new(Mutex::new(Vec::<u64>::new()));
        let req_log = Arc::clone(&requests);
        let server_payload = payload.clone();

        std::thread::spawn(move || {
            for stream in listener.incoming().take(4).flatten() {
                let mut stream = stream;
                let Some(req) = read_request(&mut stream) else {
                    continue;
                };
                let (start, end) = match req.range {
                    Some((s, Some(e))) => (s as usize, (e as usize).min(server_payload.len() - 1)),
                    Some((s, None)) => (s as usize, server_payload.len() - 1),
                    None => (0, server_payload.len() - 1),
                };
                lock(&req_log).push(start as u64);
                let slice = &server_payload[start..=end];
                let head = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/webm\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    server_payload.len(),
                    slice.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(slice);
            }
        });

        let source = Source {
            url: format!("http://127.0.0.1:{port}/audio"),
            inner: Mutex::new(SourceState {
                chunks: HashMap::new(),
                chunk_order: VecDeque::new(),
                cached_bytes: 0,
                in_flight: HashSet::new(),
                forbidden: false,
                total: None,
                content_type: None,
            }),
            wake: Condvar::new(),
        };

        assert_eq!(source.ensure_started().unwrap().0, Some(total as u64));
        // Jump straight to chunk 3 without downloading chunks 1 and 2.
        let tail_offset = CHUNK_BYTES * 3 + 10;
        let tail = source.read(tail_offset, 32).unwrap();
        assert_eq!(
            &tail[..],
            &payload[tail_offset as usize..tail_offset as usize + 32]
        );
        let seen = lock(&requests).clone();
        assert_eq!(seen, vec![0, CHUNK_BYTES * 3]);
    }

    #[test]
    fn forbidden_upstream_is_not_retried_and_returns_403_status() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let hits = Arc::new(AtomicU64::new(0));
        let hits_srv = Arc::clone(&hits);

        std::thread::spawn(move || {
            for stream in listener.incoming().take(4).flatten() {
                let mut stream = stream;
                let Some(req) = read_request(&mut stream) else {
                    continue;
                };
                let n = hits_srv.fetch_add(1, Ordering::SeqCst);
                if req.range.map(|(s, _)| s) == Some(0) && n == 0 {
                    let body = vec![0u8; CHUNK_BYTES as usize];
                    let head = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/mp4\r\nContent-Range: bytes 0-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        CHUNK_BYTES - 1,
                        CHUNK_BYTES * 2,
                        body.len()
                    );
                    let _ = stream.write_all(head.as_bytes());
                    let _ = stream.write_all(&body);
                } else {
                    let _ = respond_status(&mut stream, "403 Forbidden");
                }
            }
        });

        let proxy_url = playable_url(&format!("http://127.0.0.1:{port}/forbid")).unwrap();
        let client = reqwest::blocking::Client::new();
        // Prime chunk 0
        let r0 = client
            .get(&proxy_url)
            .header(reqwest::header::RANGE, "bytes=0-15")
            .send()
            .unwrap();
        assert_eq!(r0.status().as_u16(), 206);

        // Request chunk 1 -> upstream returns 403 once, proxy returns 403 immediately (no retries)
        let r1 = client
            .get(&proxy_url)
            .header(reqwest::header::RANGE, format!("bytes={CHUNK_BYTES}-"))
            .send()
            .unwrap();
        assert_eq!(r1.status().as_u16(), 403);
        // Second attempt short-circuits via `forbidden` flag without hitting upstream again
        let r2 = client
            .get(&proxy_url)
            .header(reqwest::header::RANGE, format!("bytes={CHUNK_BYTES}-"))
            .send()
            .unwrap();
        assert_eq!(r2.status().as_u16(), 403);
        assert_eq!(hits.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn mpv_seeks_cleanly_over_loopback_proxy() {
        // 15 s stereo 44.1 kHz 16-bit PCM WAV (~2.65 MB, spans 3 chunks)
        let sample_rate = 44_100u32;
        let channels = 2u16;
        let bits = 16u16;
        let num_samples = sample_rate * 15;
        let data_len = num_samples * channels as u32 * (bits / 8) as u32;
        let mut wav = Vec::with_capacity(44 + data_len as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_len).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&channels.to_le_bytes());
        wav.extend_from_slice(&sample_rate.to_le_bytes());
        wav.extend_from_slice(&(sample_rate * channels as u32 * 2).to_le_bytes());
        wav.extend_from_slice(&(channels * 2).to_le_bytes());
        wav.extend_from_slice(&bits.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_len.to_le_bytes());
        wav.resize(44 + data_len as usize, 0);

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let payload = Arc::new(wav);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let payload = Arc::clone(&payload);
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let Some(req) = read_request(&mut stream) else {
                        return;
                    };
                    let (start, end) = match req.range {
                        Some((s, Some(e))) => (s as usize, (e as usize).min(payload.len() - 1)),
                        Some((s, None)) => (s as usize, payload.len() - 1),
                        None => (0, payload.len() - 1),
                    };
                    eprintln!(
                        "UPSTREAM range={:?} -> {start}-{end}/{}",
                        req.range,
                        payload.len()
                    );
                    let slice = &payload[start..=end];
                    let head = format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/wav\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        payload.len(),
                        slice.len()
                    );
                    let _ = stream.write_all(head.as_bytes());
                    let _ = stream.write_all(slice);
                });
            }
        });

        let proxy_url = playable_url(&format!("http://127.0.0.1:{port}/test.wav")).unwrap();
        let handle = unsafe { libmpv_sys::mpv_create() };
        assert!(!handle.is_null());
        let set = |name: &str, value: &str| {
            let n = std::ffi::CString::new(name).unwrap();
            let v = std::ffi::CString::new(value).unwrap();
            assert_eq!(
                unsafe { libmpv_sys::mpv_set_option_string(handle, n.as_ptr(), v.as_ptr()) },
                0
            );
        };
        set("audio-display", "no");
        set("video", "no");
        set("vo", "null");
        set("ao", "null");
        set("idle", "yes");
        set("pause", "yes");
        assert_eq!(unsafe { libmpv_sys::mpv_initialize(handle) }, 0);
        let cmd = |args: &[&str]| {
            let cargs: Vec<std::ffi::CString> = args
                .iter()
                .map(|a| std::ffi::CString::new(*a).unwrap())
                .collect();
            let mut ptrs: Vec<*const std::os::raw::c_char> =
                cargs.iter().map(|c| c.as_ptr()).collect();
            ptrs.push(std::ptr::null());
            unsafe { libmpv_sys::mpv_command(handle, ptrs.as_mut_ptr()) }
        };
        let get_f64 = |name: &str| -> Option<f64> {
            let n = std::ffi::CString::new(name).unwrap();
            let mut v = 0.0_f64;
            let s = unsafe {
                libmpv_sys::mpv_get_property(
                    handle,
                    n.as_ptr(),
                    libmpv_sys::mpv_format_MPV_FORMAT_DOUBLE,
                    (&raw mut v).cast(),
                )
            };
            (s == 0).then_some(v)
        };
        let get_str = |name: &str| -> Option<String> {
            let n = std::ffi::CString::new(name).unwrap();
            let raw = unsafe { libmpv_sys::mpv_get_property_string(handle, n.as_ptr()) };
            if raw.is_null() {
                return None;
            }
            let text = unsafe { std::ffi::CStr::from_ptr(raw) }
                .to_string_lossy()
                .into_owned();
            unsafe { libmpv_sys::mpv_free(raw.cast()) };
            Some(text)
        };

        assert_eq!(cmd(&["loadfile", &proxy_url, "replace"]), 0);
        let pause_n = std::ffi::CString::new("pause").unwrap();
        let pause_v = std::ffi::CString::new("no").unwrap();
        unsafe { libmpv_sys::mpv_set_property_string(handle, pause_n.as_ptr(), pause_v.as_ptr()) };

        let mut loaded = false;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            let ev = unsafe { &*libmpv_sys::mpv_wait_event(handle, 0.02) };
            if ev.event_id == libmpv_sys::mpv_event_id_MPV_EVENT_FILE_LOADED {
                loaded = true;
                break;
            }
        }
        assert!(loaded, "mpv did not load proxy stream");
        eprintln!(
            "LOADED duration={:?} seekable={:?} pos={:?}",
            get_f64("duration"),
            get_str("seekable"),
            get_f64("time-pos")
        );

        std::thread::sleep(std::time::Duration::from_millis(300));
        eprintln!("BEFORE SEEK pos={:?}", get_f64("time-pos"));
        assert_eq!(cmd(&["seek", "10", "absolute+exact"]), 0);

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut max_pos = 0.0_f64;
        let mut saw_eof = false;
        while std::time::Instant::now() < deadline {
            let ev = unsafe { &*libmpv_sys::mpv_wait_event(handle, 0.05) };
            if ev.event_id == libmpv_sys::mpv_event_id_MPV_EVENT_END_FILE {
                let end = unsafe { &*ev.data.cast::<libmpv_sys::mpv_event_end_file>() };
                eprintln!("END_FILE reason={} error={}", end.reason, end.error);
                saw_eof = true;
                break;
            }
            if let Some(p) = get_f64("time-pos") {
                max_pos = max_pos.max(p);
                if p >= 9.5 {
                    eprintln!("SEEK OK pos={p}");
                    break;
                }
            }
        }
        unsafe { libmpv_sys::mpv_terminate_destroy(handle) };
        assert!(!saw_eof, "mpv hit EOF after seek!");
        assert!(
            max_pos >= 9.5,
            "mpv did not reach seek target, max_pos={max_pos}"
        );
    }

    /// End-to-end through the real app path: InnerTube resolves the track,
    /// the proxy serves it, mpv plays it.
    #[test]
    #[ignore = "needs network and the YouTube Music provider"]
    fn real_provider_track_plays() {
        let url = crate::providers::youtube_music::stream_url("4NRXx6U8ABQ").unwrap();
        let proxy_url = playable_url(&url).unwrap();

        let handle = unsafe { libmpv_sys::mpv_create() };
        assert!(!handle.is_null());
        assert_eq!(unsafe { libmpv_sys::mpv_initialize(handle) }, 0);
        let set = |name: &str, value: &str| {
            let n = std::ffi::CString::new(name).unwrap();
            let v = std::ffi::CString::new(value).unwrap();
            assert_eq!(
                unsafe { libmpv_sys::mpv_set_property_string(handle, n.as_ptr(), v.as_ptr()) },
                0
            );
        };
        set("audio-display", "no");
        set("video", "no");
        set("pause", "no");
        let command = std::ffi::CString::new("loadfile").unwrap();
        let target = std::ffi::CString::new(proxy_url.as_bytes()).unwrap();
        let mode = std::ffi::CString::new("replace").unwrap();
        let mut args = [
            command.as_ptr(),
            target.as_ptr(),
            mode.as_ptr(),
            std::ptr::null(),
        ];
        assert_eq!(
            unsafe { libmpv_sys::mpv_command(handle, args.as_mut_ptr()) },
            0
        );

        let name = std::ffi::CString::new("time-pos").unwrap();
        let dur_name = std::ffi::CString::new("duration").unwrap();
        let seek_name = std::ffi::CString::new("seekable").unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        let mut position = 0.0_f64;
        while std::time::Instant::now() < deadline {
            let mut value = 0.0_f64;
            let status = unsafe {
                libmpv_sys::mpv_get_property(
                    handle,
                    name.as_ptr(),
                    libmpv_sys::mpv_format_MPV_FORMAT_DOUBLE,
                    (&raw mut value).cast(),
                )
            };
            if status == 0 && value > 2.0 {
                position = value;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        let mut dur = 0.0_f64;
        unsafe {
            libmpv_sys::mpv_get_property(
                handle,
                dur_name.as_ptr(),
                libmpv_sys::mpv_format_MPV_FORMAT_DOUBLE,
                (&raw mut dur).cast(),
            );
        }
        let seekable_raw =
            unsafe { libmpv_sys::mpv_get_property_string(handle, seek_name.as_ptr()) };
        let seekable = if seekable_raw.is_null() {
            "null".to_string()
        } else {
            let s = unsafe { std::ffi::CStr::from_ptr(seekable_raw) }
                .to_string_lossy()
                .into_owned();
            unsafe { libmpv_sys::mpv_free(seekable_raw.cast()) };
            s
        };
        eprintln!("REAL BEFORE SEEK pos={position} dur={dur} seekable={seekable}");

        let mut after_pos = 0.0_f64;
        for seek_target in ["90", "220", "30", "250"] {
            let s_cmd = std::ffi::CString::new("seek").unwrap();
            let s_arg = std::ffi::CString::new(seek_target).unwrap();
            let s_mode = std::ffi::CString::new("absolute+exact").unwrap();
            let mut s_args = [
                s_cmd.as_ptr(),
                s_arg.as_ptr(),
                s_mode.as_ptr(),
                std::ptr::null(),
            ];
            let s_status = unsafe { libmpv_sys::mpv_command(handle, s_args.as_mut_ptr()) };
            eprintln!("REAL SEEK -> {seek_target} status={s_status}");

            let want: f64 = seek_target.parse().unwrap();
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(12);
            let mut hit = false;
            while std::time::Instant::now() < deadline {
                let ev = unsafe { &*libmpv_sys::mpv_wait_event(handle, 0.2) };
                if ev.event_id == libmpv_sys::mpv_event_id_MPV_EVENT_END_FILE {
                    let end = unsafe { &*ev.data.cast::<libmpv_sys::mpv_event_end_file>() };
                    eprintln!(
                        "REAL END_FILE reason={} error={} during seek->{seek_target}",
                        end.reason, end.error
                    );
                    break;
                }
                let mut value = 0.0_f64;
                let status = unsafe {
                    libmpv_sys::mpv_get_property(
                        handle,
                        name.as_ptr(),
                        libmpv_sys::mpv_format_MPV_FORMAT_DOUBLE,
                        (&raw mut value).cast(),
                    )
                };
                if status == 0 {
                    after_pos = value;
                    eprintln!("REAL POS={value:.2} (want {want})");
                    if (value - want).abs() <= 2.0 {
                        hit = true;
                        break;
                    }
                }
            }
            assert!(hit, "seek to {seek_target} failed, last pos={after_pos}");
            std::thread::sleep(std::time::Duration::from_millis(800));
            let mut value = 0.0_f64;
            let status = unsafe {
                libmpv_sys::mpv_get_property(
                    handle,
                    name.as_ptr(),
                    libmpv_sys::mpv_format_MPV_FORMAT_DOUBLE,
                    (&raw mut value).cast(),
                )
            };
            eprintln!("REAL AFTER WAIT 800ms: status={status} pos={value:.2}");
        }
        unsafe { libmpv_sys::mpv_terminate_destroy(handle) };
        assert!(position > 2.0, "provider track did not play: {position}");
        assert!(after_pos >= 88.0, "real track seek failed: {after_pos}");
    }
}
