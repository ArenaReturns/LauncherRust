use anyhow::{Result, ensure};
use reqwest::blocking::{Client, ClientBuilder, RequestBuilder};
use serde::de::DeserializeOwned;
use std::{io::Read, time::Duration};

// Never treat invalid channel data or an access denial as an outage.
pub fn unavailable(error: &anyhow::Error) -> bool {
    error.downcast_ref::<reqwest::Error>().is_some_and(|e| {
        e.is_timeout()
            || e.is_connect()
            || e.status()
                .is_some_and(|s| s.is_server_error() || matches!(s.as_u16(), 408 | 429))
    })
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

pub fn json<T: DeserializeOwned>(request: RequestBuilder, limit: u64) -> Result<T> {
    let response = request.send()?.error_for_status()?;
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

    #[test]
    fn rejects_oversized_responses_even_without_a_content_length() {
        assert_eq!(bounded(&b"[]"[..], 2).unwrap(), b"[]");
        assert!(bounded(&b"[] "[..], 2).is_err());
    }
}
