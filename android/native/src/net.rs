//! Where every web request starts. Android's own list of certificates can only be asked through
//! Java, so the app brings Mozilla's list.

use reqwest::blocking::{Client, ClientBuilder};

#[cfg(target_os = "android")]
pub fn client() -> ClientBuilder {
    use reqwest::Certificate;
    use std::sync::OnceLock;
    static ROOTS: OnceLock<Vec<Certificate>> = OnceLock::new();
    let roots = ROOTS.get_or_init(|| {
        // Plain ring: the services she talks to need nothing newer.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        webpki_root_certs::TLS_SERVER_ROOT_CERTS.iter().filter_map(|c| Certificate::from_der(c).ok()).collect()
    });
    Client::builder().tls_certs_only(roots.iter().cloned())
}

/// For the preview and the tests on a PC.
#[cfg(not(target_os = "android"))]
pub fn client() -> ClientBuilder {
    Client::builder()
}
