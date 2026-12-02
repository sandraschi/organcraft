//! Plain HTTPS downloads for the catalogues and the LLM providers: one agent, timeouts, a size
//! cap, and a User-Agent that says who is asking.

use crate::CoreError;
use std::sync::OnceLock;
use std::time::Duration;

pub const USER_AGENT: &str = concat!(
    "OrganCraft/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/sandraschi/organcraft)"
);

/// Largest download we accept (a zipped MIDI set or a catalogue page is far smaller).
pub const MAX_BYTES: u64 = 32 * 1024 * 1024;

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .http_status_as_error(true)
            .build()
            .into()
    })
}

fn net_error(url: &str, e: impl std::fmt::Display) -> CoreError {
    CoreError::Control(format!("download of {url} failed: {e}"))
}

fn check(url: &str) -> Result<(), CoreError> {
    if url.starts_with("https://") || url.starts_with("http://") {
        Ok(())
    } else {
        Err(CoreError::BadParams(format!("not a web address: {url}")))
    }
}

pub fn get_bytes(url: &str) -> Result<Vec<u8>, CoreError> {
    check(url)?;
    let mut resp = agent()
        .get(url)
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| net_error(url, e))?;
    resp.body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .map_err(|e| net_error(url, e))
}

pub fn get_text(url: &str) -> Result<String, CoreError> {
    let bytes = get_bytes(url)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_addresses_are_fetched() {
        assert!(matches!(
            get_bytes("file:///etc/passwd"),
            Err(CoreError::BadParams(_))
        ));
        assert!(matches!(
            get_bytes("C:\\x.mid"),
            Err(CoreError::BadParams(_))
        ));
    }
}
