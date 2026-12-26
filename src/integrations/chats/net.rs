//! What the chat readers share: an HTTPS GET or POST that runs off the
//! engine's thread, and a secure WebSocket.

use super::super::ws;
use std::io::Read;
use std::time::Duration;
use tokio::io::{ReadHalf, WriteHalf};
use tokio::net::TcpStream;
use tokio_native_tls::TlsStream;

/// The sites read here serve their pages to browsers: look like one.
pub const BROWSER: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
                           (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
/// Plain name for the sites that refuse a browser name in lower-case
/// headers (ureq sends every header name lower-case; Cloudflare spots it).
pub const APP: &str = concat!("InstantClone/", env!("CARGO_PKG_VERSION"));
const HTTP_TIMEOUT: Duration = Duration::from_secs(20);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

pub type Reader = ReadHalf<TlsStream<TcpStream>>;
pub type Writer = WriteHalf<TlsStream<TcpStream>>;

/// An answer: its status, body and the headers asked for by name.
pub struct Answer {
    pub status: u16,
    pub body: Vec<u8>,
    pub headers: Vec<String>,
}

impl Answer {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// One HTTPS request. `body` makes it a JSON POST. Reading stops at
/// `limit` bytes, or as soon as `enough` says the body read so far holds
/// what the caller needs (YouTube's pages are megabytes long).
pub struct Request {
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Option<String>,
    pub limit: usize,
    pub enough: Option<fn(&[u8]) -> bool>,
    /// Response headers to hand back, by name.
    pub keep: &'static [&'static str],
}

impl Request {
    pub fn new(url: String, limit: usize) -> Request {
        Request {
            url,
            headers: vec![("User-Agent", BROWSER.to_string())],
            body: None,
            limit,
            enough: None,
            keep: &[],
        }
    }

    /// Add a header, or replace one of the same name.
    pub fn header(mut self, name: &'static str, value: &str) -> Request {
        self.headers
            .retain(|(old, _)| !old.eq_ignore_ascii_case(name));
        self.headers.push((name, value.to_string()));
        self
    }

    pub async fn send(self, peer: &'static str) -> Result<Answer, String> {
        tokio::task::spawn_blocking(move || self.send_now(peer))
            .await
            .map_err(|_| format!("couldn't reach {peer}"))?
    }

    fn send_now(self, peer: &str) -> Result<Answer, String> {
        // One client for every chat: YouTube polls every few seconds, and
        // its kept-alive connection skips a TLS handshake each time.
        static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
        let agent = AGENT.get_or_init(|| crate::https::https_agent_with_timeout(HTTP_TIMEOUT));
        let reached = match &self.body {
            Some(body) => {
                let mut request = agent
                    .post(&self.url)
                    .header("Content-Type", "application/json");
                for (name, value) in &self.headers {
                    request = request.header(*name, value);
                }
                request.send(body.as_str())
            }
            None => {
                let mut request = agent.get(&self.url);
                for (name, value) in &self.headers {
                    request = request.header(*name, value);
                }
                request.call()
            }
        };
        let mut resp = reached.map_err(|e| format!("couldn't reach {peer}: {e}"))?;
        let headers = self
            .keep
            .iter()
            .map(|name| {
                resp.headers()
                    .get(*name)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("")
                    .to_string()
            })
            .collect();
        let status = resp.status().as_u16();
        let mut reader = resp
            .body_mut()
            .with_config()
            .limit(self.limit as u64)
            .reader();
        let mut body = Vec::new();
        let mut chunk = [0u8; 16 * 1024];
        loop {
            let n = reader
                .read(&mut chunk)
                .map_err(|e| format!("lost {peer}: {e}"))?;
            body.extend_from_slice(&chunk[..n]);
            if n == 0 || self.enough.is_some_and(|enough| enough(&body)) {
                break;
            }
        }
        Ok(Answer {
            status,
            body,
            headers,
        })
    }
}

/// Open `url` (`wss://host/path?query`) with extra handshake `headers`
/// (whole `Name: value\r\n` lines).
pub async fn open_wss(url: &str, headers: &str, peer: &str) -> Result<(Reader, Writer), String> {
    let rest = url
        .strip_prefix("wss://")
        .ok_or_else(|| format!("{peer} gave an address that isn't secure"))?;
    let (host, path) = match rest.find('/') {
        Some(at) => (&rest[..at], &rest[at..]),
        None => (rest, "/"),
    };
    let tcp = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect((host, 443)))
        .await
        .map_err(|_| format!("{peer} didn't answer"))?
        .map_err(|e| format!("couldn't reach {peer}: {e}"))?;
    let connector = native_tls::TlsConnector::new().map_err(|e| e.to_string())?;
    let tls = tokio::time::timeout(CONNECT_TIMEOUT, async {
        let mut tls = tokio_native_tls::TlsConnector::from(connector)
            .connect(host, tcp)
            .await
            .map_err(|e| format!("couldn't reach {peer} securely: {e}"))?;
        ws::handshake_with(&mut tls, (host, path), headers, peer).await?;
        Ok::<_, String>(tls)
    })
    .await
    .map_err(|_| format!("{peer} didn't finish connecting"))??;
    Ok(tokio::io::split(tls))
}

/// The few entities a page's title is written with: a channel's name, an
/// overlay's.
pub fn html_unescape(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        // Last, so a written-out "&amp;lt;" stays the "&lt;" it says.
        .replace("&amp;", "&")
}

/// `s` made safe for a URL's query.
pub fn query_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The text between `start` and the next `end` after it, in `haystack`.
pub fn between<'a>(haystack: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let from = haystack.find(start)? + start.len();
    let len = haystack[from..].find(end)?;
    Some(&haystack[from..from + len])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_values_and_page_scraps_read_right() {
        assert_eq!(query_escape("a b/c"), "a%20b%2Fc");
        assert_eq!(between("x \"k\":\"v\" y", "\"k\":\"", "\""), Some("v"));
        assert_eq!(between("nothing", "a", "b"), None);
        assert_eq!(html_unescape("Tom &amp; &#39;J&#39;"), "Tom & 'J'");
        assert_eq!(html_unescape("&amp;lt;"), "&lt;");
    }
}
