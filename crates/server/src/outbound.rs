//! HTTP(S) to others: the public server list, the squad lobby, updates, where a player is.
//!
//! The certificates trusted are Mozilla's, built into the game, and the system's on top.
//! The system's alone are not enough: a fresh Windows fetches root certificates only when
//! Windows itself first needs one, and some Linux systems keep theirs where nothing looks
//! or have none, and then every HTTPS call failed and the server list stayed empty.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

fn tls() -> Arc<rustls::ClientConfig> {
    static TLS: OnceLock<Arc<rustls::ClientConfig>> = OnceLock::new();
    TLS.get_or_init(|| {
        let mut roots = rustls::RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        // (whatever of the system's can be read: none is no reason to fail)
        if let Ok(certs) = rustls_native_certs::load_native_certs() {
            let _ = roots.add_parsable_certificates(certs);
        }
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .expect("TLS versions")
            .with_root_certificates(roots)
            .with_no_client_auth();
        Arc::new(config)
    })
    .clone()
}

/// An HTTP client that gives up after `timeout` (connecting and reading each).
pub fn agent(timeout: Duration) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .tls_config(tls())
        .timeout_connect(timeout)
        .timeout_read(timeout)
        .try_proxy_from_env(true)
        .user_agent(&format!(
            "toon-warfare/{}",
            toon_shared::consts::GAME_VERSION
        ))
        .build()
}

/// What went wrong, in a few words a player understands (Ukrainian or English).
pub fn why(e: &ureq::Error) -> String {
    use toon_shared::lang::t;
    match e {
        ureq::Error::Status(code, _) => {
            format!("{} {code}", t("сервер відповів", "the server answered"))
        }
        ureq::Error::Transport(tr) => {
            let text = tr.to_string();
            let low = text.to_lowercase();
            let kind = if low.contains("certificate")
                || low.contains("tls")
                || low.contains("handshake")
            {
                t("помилка TLS (сертифікат)", "a TLS (certificate) error")
            } else if low.contains("dns") || low.contains("resolve") || low.contains("lookup") {
                t(
                    "не знайдено адресу (DNS)",
                    "the address was not found (DNS)",
                )
            } else if low.contains("timed out") || low.contains("timeout") {
                t(
                    "сервер не відповів вчасно",
                    "the server did not answer in time",
                )
            } else if low.contains("refused") {
                t("з'єднання відхилено", "the connection was refused")
            } else {
                t("немає зв'язку", "no connection")
            };
            format!("{kind}: {text}")
        }
    }
}

#[cfg(test)]
mod tests {
    /// Mozilla's roots are there whatever the system has.
    #[test]
    fn the_built_in_roots_are_trusted() {
        assert!(webpki_roots::TLS_SERVER_ROOTS.len() > 100);
        let _ = super::tls();
    }
}
