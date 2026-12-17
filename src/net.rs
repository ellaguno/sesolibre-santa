//! Descarga de una dirección. En Mac va con el cifrado del sistema (Security);
//! en los demás, con rustls.

use std::time::Duration;

use anyhow::{Context, Result};

pub fn get(url: &str, limit: u64) -> Result<Vec<u8>> {
    let config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(25)));
    #[cfg(target_os = "macos")]
    let config = config.tls_config(
        ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build(),
    );
    let agent: ureq::Agent = config.build().into();
    Ok(agent.get(url).call().with_context(|| url.to_string())?.body_mut().with_config().limit(limit).read_to_vec()?)
}
