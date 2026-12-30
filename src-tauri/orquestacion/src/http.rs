// =============================================================================
// HTTP — el cliente mínimo del canal de adjuntos (PC-F-E.3)
// =============================================================================
// QUÉ HACE: UN pedido HTTP/1.1 (método, URL, cabeceras, cuerpo opcional) con
// la respuesta como (estado, bytes) — lo justo para la subida multipart del
// canal de adjuntos a Cloudinary. Conoce los DOS transportes: http:// plano
// (el extremo de PRUEBA de la aceptación, que vive en 127.0.0.1) y https://
// por rustls (Cloudinary real — tls.rs, la pila de ADR-0005).
//
// POR QUÉ a mano y no un crate HTTP: el motor sigue siendo mínimo (una sola
// familia externa: la pila TLS); un pedido con Connection: close, lectura a
// EOF y decodificación de bloques son ~120 líneas — mismo espíritu que el
// HTTP de las pruebas (tests/comun), con el cuerpo crudo para el multipart
// binario de la subida.
// =============================================================================

use std::io::{Read, Write};
use std::net::TcpStream;

/// La respuesta mínima: código de estado y cuerpo crudo.
pub(crate) struct RespuestaHttp {
    pub estado: u16,
    pub cuerpo: Vec<u8>,
}

/** Un destino desarmado de su URL: esquema, host, puerto y camino. */
struct Destino {
    https: bool,
    host: String,
    puerto: u16,
    camino: String,
}

/** Desarma la URL del extremo (http o https, con puerto opcional). */
fn destino(url: &str) -> Result<Destino, String> {
    let (https, resto) = url
        .strip_prefix("https://")
        .map(|resto| (true, resto))
        .or_else(|| url.strip_prefix("http://").map(|resto| (false, resto)))
        .ok_or("la URL del extremo de adjuntos debe empezar por http:// o https://")?;
    let corte = resto.find('/').unwrap_or(resto.len());
    let autoridad = &resto[..corte];
    let camino = if corte == resto.len() {
        "/".to_string()
    } else {
        resto[corte..].to_string()
    };
    let (host, puerto) = match autoridad.rsplit_once(':') {
        // Un «:» en IPv6 sin corchetes ya lo rechaza la forma de la URL del
        // perfil; con corchetes, la última «:» es el puerto.
        Some((host, puerto)) if !host.contains(']') || host.ends_with(']') => (
            host.to_string(),
            puerto
                .parse()
                .map_err(|_| format!("puerto inválido en «{url}»"))?,
        ),
        _ => (
            autoridad
                .trim_start_matches('[')
                .trim_end_matches(']')
                .to_string(),
            if https { 443 } else { 80 },
        ),
    };
    if host.is_empty() {
        return Err("la URL del extremo de adjuntos no trae host".into());
    }
    Ok(Destino {
        https,
        host,
        puerto,
        camino,
    })
}

/** Un pedido HTTP/1.1 con `Connection: close` (lectura a EOF — el mismo
 *  contrato del HTTP de las pruebas) y decodificación de bloques si el
 *  servidor responde por `Transfer-Encoding: chunked`. */
pub(crate) fn pedir(
    metodo: &str,
    url: &str,
    cabeceras: &[(&str, &str)],
    cuerpo: Option<&[u8]>,
) -> Result<RespuestaHttp, String> {
    let d = destino(url)?;
    let tcp = TcpStream::connect((d.host.as_str(), d.puerto))
        .map_err(|fallo| format!("no se pudo conectar con {}:{} ({fallo})", d.host, d.puerto))?;
    tcp.set_read_timeout(Some(std::time::Duration::from_secs(30)))
        .map_err(|fallo| format!("no se pudo fijar el tope de lectura: {fallo}"))?;
    tcp.set_write_timeout(Some(std::time::Duration::from_secs(30)))
        .map_err(|fallo| format!("no se pudo fijar el tope de escritura: {fallo}"))?;

    // El flujo: TLS (https real) o plano (el extremo de prueba local).
    enum Flujo {
        Plano(TcpStream),
        Tls(Box<rustls::StreamOwned<rustls::ClientConnection, TcpStream>>),
    }
    impl Read for Flujo {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            match self {
                Flujo::Plano(flujo) => flujo.read(buffer),
                Flujo::Tls(flujo) => flujo.read(buffer),
            }
        }
    }
    impl Write for Flujo {
        fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
            match self {
                Flujo::Plano(flujo) => flujo.write(buffer),
                Flujo::Tls(flujo) => flujo.write(buffer),
            }
        }
        fn flush(&mut self) -> std::io::Result<()> {
            match self {
                Flujo::Plano(flujo) => flujo.flush(),
                Flujo::Tls(flujo) => flujo.flush(),
            }
        }
    }
    let mut flujo = if d.https {
        Flujo::Tls(Box::new(crate::tls::canal(&d.host, tcp)?))
    } else {
        Flujo::Plano(tcp)
    };

    let mut pedido = format!(
        "{metodo} {} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n",
        d.camino, d.host
    );
    for (clave, valor) in cabeceras {
        pedido.push_str(&format!("{clave}: {valor}\r\n"));
    }
    if let Some(cuerpo) = cuerpo {
        pedido.push_str(&format!("Content-Length: {}\r\n", cuerpo.len()));
    }
    pedido.push_str("\r\n");
    let mut crudo = pedido.into_bytes();
    if let Some(cuerpo) = cuerpo {
        crudo.extend_from_slice(cuerpo);
    }
    flujo
        .write_all(&crudo)
        .map_err(|fallo| format!("falló el envío hacia el extremo de adjuntos: {fallo}"))?;

    let mut respuesta = Vec::new();
    flujo
        .read_to_end(&mut respuesta)
        .map_err(|fallo| format!("el extremo de adjuntos cerró a mitad de respuesta: {fallo}"))?;
    let corte = respuesta
        .windows(4)
        .position(|v| v == b"\r\n\r\n")
        .ok_or("la respuesta del extremo de adjuntos no trae cabeceras completas")?;
    let cabeza = String::from_utf8_lossy(&respuesta[..corte]).into_owned();
    let mut lineas = cabeza.split("\r\n");
    let estado = lineas
        .next()
        .and_then(|linea| linea.split_whitespace().nth(1))
        .and_then(|codigo| codigo.parse().ok())
        .ok_or("la respuesta del extremo no trae un código de estado legible")?;
    let cabeceras: Vec<String> = lineas.map(|linea| linea.to_string()).collect();
    let por_bloques = cabeceras.iter().any(|linea| {
        linea.split_once(':').is_some_and(|(clave, valor)| {
            clave.trim().eq_ignore_ascii_case("transfer-encoding")
                && valor.trim().eq_ignore_ascii_case("chunked")
        })
    });
    let cuerpo = if por_bloques {
        decodificar_bloques(&respuesta[corte + 4..])
    } else {
        respuesta[corte + 4..].to_vec()
    };
    Ok(RespuestaHttp { estado, cuerpo })
}

/** Decodifica la codificación por bloques de HTTP/1.1 — la misma pieza de
 *  las pruebas de adjuntos (D.4): el tamaño del bloque se lee ANTES de los
 *  bytes, así un «\r\n» DENTRO del contenido jamás confunde el encuadre. */
fn decodificar_bloques(cru: &[u8]) -> Vec<u8> {
    let mut cuerpo = Vec::new();
    let mut pos = 0;
    while let Some(fin) = cru[pos..].windows(2).position(|v| v == b"\r\n") {
        let linea = String::from_utf8_lossy(&cru[pos..pos + fin]).into_owned();
        let tamaño =
            usize::from_str_radix(linea.split(';').next().unwrap_or("0").trim(), 16).unwrap_or(0);
        pos += fin + 2;
        if tamaño == 0 {
            break;
        }
        let fin_bloque = (pos + tamaño).min(cru.len());
        cuerpo.extend_from_slice(&cru[pos..fin_bloque]);
        pos = fin_bloque + 2;
    }
    cuerpo
}

/** Arma un cuerpo multipart/form-data a mano: campos de texto y UN archivo
 *  binario con su nombre y tipo (la forma que la subida de Cloudinary lee —
 *  y el mismo formato que la prueba de adjuntos de D.4 ya ejercitó contra
 *  la ruta local del pin). */
pub(crate) fn multipart(
    borde: &str,
    campos: &[(&str, &str)],
    archivo: (&str, &str, &[u8]),
) -> Vec<u8> {
    let mut cuerpo = Vec::new();
    for (nombre, valor) in campos {
        cuerpo.extend_from_slice(format!("--{borde}\r\n").as_bytes());
        cuerpo.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{nombre}\"\r\n\r\n").as_bytes(),
        );
        cuerpo.extend_from_slice(valor.as_bytes());
        cuerpo.extend_from_slice(b"\r\n");
    }
    cuerpo.extend_from_slice(format!("--{borde}\r\n").as_bytes());
    cuerpo.extend_from_slice(
        format!(
            "Content-Disposition: form-data; name=\"file\"; filename=\"{}\"\r\n",
            archivo.0
        )
        .as_bytes(),
    );
    cuerpo.extend_from_slice(format!("Content-Type: {}\r\n\r\n", archivo.1).as_bytes());
    cuerpo.extend_from_slice(archivo.2);
    cuerpo.extend_from_slice(b"\r\n");
    cuerpo.extend_from_slice(format!("--{borde}--\r\n").as_bytes());
    cuerpo
}
