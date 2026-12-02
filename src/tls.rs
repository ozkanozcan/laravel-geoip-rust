/// Install the `ring` TLS provider once, as laravel-rust does, unless the application already did.
pub(crate) fn install() {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
}
