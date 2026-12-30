// =============================================================================
// TLS — el canal rustls compartido (PC-F-E.3, ADR-0005)
// =============================================================================
// QUÉ HACE: construye el canal TLS de cliente (rustls, TLS 1.2/1.3, raíces
// públicas de Mozilla, sin certificado de cliente) sobre un TcpStream ya
// conectado. Lo consumen DOS transportes: el protocolo PostgreSQL del
// territorio remoto (protocolo_pg — tras su SSLRequest) y el HTTPS del
// canal de adjuntos (http).
//
// POR QUÉ un módulo y no dos copias: la configuración es UNA decisión (la
// pila TLS de ADR-0005: rustls con ring — ver el porqué en el manifiesto
// de Cargo) y las dos puertas la comparten; el certificado del territorio
// Neon se verifica COMPLETO contra las raíces públicas (con TLS se
// verifica, o no hay TLS — sin modo «require» descuidado).
// =============================================================================
use std::net::TcpStream;

/** El canal TLS listo para leer y escribir: rustls sobre el TcpStream. */
pub(crate) fn canal(
    host: &str,
    tcp: TcpStream,
) -> Result<rustls::StreamOwned<rustls::ClientConnection, TcpStream>, String> {
    let raices = rustls::RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    // El proveedor criptográfico EXPLÍCITO (ring): aws-lc-rs exigiría cmake
    // (ni este entorno ni muchos usuarios lo garantizan) y Neon NO exige
    // los algoritmos post-cuánticos que solo aws-lc trae — la marca de
    // deprecado del default_provider se asume a propósito (documentada).
    #[allow(deprecated)] // ring cubre el perfil de Neon (ver arriba)
    let config = rustls::ClientConfig::builder_with_provider(std::sync::Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|fallo| format!("rustls no aceptó las versiones de TLS: {fallo}"))?
    .with_root_certificates(raices)
    .with_no_client_auth();
    let nombre = rustls::pki_types::ServerName::try_from(host.to_string())
        .map_err(|_| format!("el host «{host}» no es un nombre de servidor TLS válido"))?;
    let conexion = rustls::ClientConnection::new(std::sync::Arc::new(config), nombre)
        .map_err(|fallo| format!("no se pudo iniciar el cliente TLS: {fallo}"))?;
    Ok(rustls::StreamOwned::new(conexion, tcp))
}
