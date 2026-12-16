use crate::diagnostics;
use anyhow::{Result, ensure};
use reqwest::blocking::{Client, ClientBuilder, RequestBuilder};
use serde::de::DeserializeOwned;
use std::{
    io::Read,
    net::{IpAddr, Ipv4Addr},
    sync::{
        LazyLock, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

// Never treat invalid channel data or an access denial as an outage.
pub fn unavailable(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<reqwest::Error>()
        .is_some_and(|e| retryable(e) || e.status() == Some(reqwest::StatusCode::TOO_MANY_REQUESTS))
}

pub fn connection_failed(error: &reqwest::Error) -> bool {
    error.is_timeout() || error.is_connect()
}

fn retryable(error: &reqwest::Error) -> bool {
    connection_failed(error)
        || error
            .status()
            .is_some_and(|s| s.is_server_error() || s == reqwest::StatusCode::REQUEST_TIMEOUT)
}

pub fn client() -> ClientBuilder {
    Client::builder()
        // Only the loopback CDN in unit tests uses plain HTTP.
        .https_only(!cfg!(test))
        .connect_timeout(Duration::from_secs(8))
        // Blocking reads have their own timeout. A large file can take longer
        // as long as it keeps arriving, even on a slow connection.
        .timeout(Duration::from_secs(20))
        .user_agent(concat!("ArenaReturnsLauncher/", env!("CARGO_PKG_VERSION")))
}

// Only the launcher and game share this CDN. News and Twitch keep system defaults.
pub static CDN: LazyLock<Cdn> = LazyLock::new(Cdn::default);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Ipv4,
    Auto,
}

impl Route {
    // Binding the unspecified v4 address filters DNS candidates without hardcoding
    // a CDN address, changing the TLS hostname or disabling the system proxy.
    pub fn bind(self) -> Option<IpAddr> {
        match self {
            Self::Ipv4 => Some(Ipv4Addr::UNSPECIFIED.into()),
            Self::Auto => None,
        }
    }

    fn client(self) -> ClientBuilder {
        client().local_address(self.bind())
    }

    pub fn other(self) -> Self {
        match self {
            Self::Ipv4 => Self::Auto,
            Self::Auto => Self::Ipv4,
        }
    }
}

#[derive(Default)]
pub struct Cdn {
    auto_first: AtomicBool,
    ipv4: OnceLock<Client>,
    auto: OnceLock<Client>,
}

impl Cdn {
    pub fn preferred(&self) -> Route {
        if self.auto_first.load(Ordering::Relaxed) {
            Route::Auto
        } else {
            Route::Ipv4
        }
    }

    // Only a successful fallback changes the preference. A concurrent transfer
    // finishing on the old connection must not undo the switch.
    pub fn remember(&self, first: Route, successful: Route) {
        let auto = successful == Route::Auto;
        if first != successful && self.auto_first.swap(auto, Ordering::Relaxed) != auto {
            diagnostics::info(format!("cdn.route switched={successful:?}"));
        }
    }

    pub fn get(&self, route: Route, url: &str) -> reqwest::Result<RequestBuilder> {
        let pool = match route {
            Route::Ipv4 => &self.ipv4,
            Route::Auto => &self.auto,
        };
        if let Some(client) = pool.get() {
            return Ok(client.get(url));
        }
        let client = route.client().build()?;
        Ok(pool.get_or_init(|| client).get(url))
    }

    // Only retry idempotent CDN reads. Invalid JSON, denied access and rate limits
    // must not trigger another request.
    pub fn json<T: DeserializeOwned>(
        &self,
        url: &str,
        operation: &str,
        timeout: Duration,
        limit: u64,
    ) -> Result<T> {
        let fetch = |route: Route, attempt| -> reqwest::Result<_> {
            let start = Instant::now();
            let result = self
                .get(route, url)?
                .timeout(timeout)
                .send()
                .and_then(|r| r.error_for_status());
            let elapsed = start.elapsed().as_millis();
            match &result {
                Ok(response) => {
                    let family = match response.remote_addr() {
                        Some(addr) if addr.is_ipv4() => "v4",
                        Some(_) => "v6",
                        None => "unknown",
                    };
                    diagnostics::info(format_args!(
                        "{operation} route={route:?} attempt={attempt} elapsed_ms={elapsed} ip_family={family}"
                    ));
                }
                Err(error) => diagnostics::error(
                    operation,
                    format_args!(
                        "route={route:?} attempt={attempt} elapsed_ms={elapsed} timeout={} connect={} status={:?}",
                        error.is_timeout(),
                        error.is_connect(),
                        error.status()
                    ),
                ),
            }
            result
        };
        let first = self.preferred();
        match fetch(first, 1) {
            Err(e) if retryable(&e) => {
                let retry = if connection_failed(&e) {
                    first.other()
                } else {
                    first
                };
                std::thread::sleep(Duration::from_millis(150));
                let data = decode(fetch(retry, 2)?, limit)?;
                self.remember(first, retry);
                Ok(data)
            }
            response => decode(response?, limit),
        }
    }
}

pub fn json<T: DeserializeOwned>(request: RequestBuilder, limit: u64) -> Result<T> {
    decode(request.send()?.error_for_status()?, limit)
}

fn decode<T: DeserializeOwned>(response: reqwest::blocking::Response, limit: u64) -> Result<T> {
    ensure!(response.status().is_success(), "Réponse HTTP inattendue");
    let bytes = bounded(response, limit)?;
    Ok(serde_json::from_slice(&bytes)?)
}

fn bounded(source: impl Read, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    source.take(limit + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= limit, "Réponse JSON trop volumineuse");
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
    };

    fn reply(server: &TcpListener, status: &str, body: &str) {
        let (mut socket, _) = server.accept().unwrap();
        for line in BufReader::new(&socket).lines() {
            if line.unwrap().is_empty() {
                break;
            }
        }
        write!(
            socket,
            "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
    }

    #[test]
    fn prefers_ipv4_with_ipv6_first_in_dns_and_falls_back_on_ipv6_only() -> Result<()> {
        let v4 = TcpListener::bind("127.0.0.1:0")?;
        let v6 = TcpListener::bind("[::1]:0")?;
        let dual = [v6.local_addr()?, v4.local_addr()?];
        let pool = |route: Route| {
            route
                .client()
                .no_proxy()
                .resolve_to_addrs("dual.test", &dual)
                .resolve("v6.test", dual[0])
                .build()
        };
        let cdn = Cdn {
            ipv4: OnceLock::from(pool(Route::Ipv4)?),
            auto: OnceLock::from(pool(Route::Auto)?),
            ..Cdn::default()
        };
        std::thread::spawn(move || reply(&v4, "200 OK", "4"));
        std::thread::spawn(move || reply(&v6, "200 OK", "6"));
        let fetch = |url| cdn.json::<u32>(url, "test", Duration::from_secs(2), 64);
        assert_eq!(fetch("http://dual.test/")?, 4);
        assert_eq!(cdn.preferred(), Route::Ipv4);
        assert_eq!(fetch("http://v6.test/")?, 6);
        assert_eq!(cdn.preferred(), Route::Auto);
        cdn.remember(Route::Ipv4, Route::Ipv4);
        assert_eq!(cdn.preferred(), Route::Auto);
        assert_eq!(Cdn::default().preferred(), Route::Ipv4);
        Ok(())
    }

    #[test]
    fn retries_a_timeout_once_but_never_retries_refused_or_invalid_data() -> Result<()> {
        let server = TcpListener::bind("127.0.0.1:0")?;
        let url = format!("http://{}/production.json", server.local_addr()?);
        let worker = std::thread::spawn(move || {
            // Hold the first connection open without answering it.
            let (_stalled, _) = server.accept().unwrap();
            for (status, body) in [
                ("200 OK", "42"),
                ("403 Forbidden", ""),
                ("429 Too Many Requests", ""),
                ("200 OK", "bad"),
                ("503 Unavailable", ""),
                ("503 Unavailable", ""),
                ("200 OK", "99"),
            ] {
                reply(&server, status, body);
            }
        });
        let cdn = Cdn::default();
        let fetch = || cdn.json::<u32>(&url, "test", Duration::from_millis(500), 64);
        assert_eq!(fetch()?, 42);
        assert_eq!(cdn.preferred(), Route::Auto);
        for expected in [403, 429] {
            let error = fetch().unwrap_err().downcast::<reqwest::Error>()?;
            assert_eq!(error.status().unwrap().as_u16(), expected);
        }
        assert!(fetch().unwrap_err().is::<serde_json::Error>());
        let error = fetch().unwrap_err();
        assert!(unavailable(&error));
        assert_eq!(crate::error_code(&error), "service");
        assert_eq!(fetch()?, 99);
        assert_eq!(cdn.preferred(), Route::Auto);
        worker.join().unwrap();
        Ok(())
    }

    #[test]
    fn rejects_oversized_responses_even_without_a_content_length() {
        assert_eq!(bounded(&b"[]"[..], 2).unwrap(), b"[]");
        assert!(bounded(&b"[] "[..], 2).is_err());
    }
}
