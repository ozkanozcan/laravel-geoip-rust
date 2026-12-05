/// Install the `ring` TLS provider once, as laravel-rust does, unless the application already did.
pub(crate) fn install() {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        // rustls deprecates the ring provider (no post-quantum key exchange), but the
        // alternative compiles aws-lc's C sources, which laravel-rust avoids too.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
}
