// =============================================================================
// AYUDAS COMPARTIDAS DE LAS PRUEBAS DE INTEGRACIÓN — PC-F-C.2
// =============================================================================
// QUÉ: utilidades de bajo nivel para las pruebas de la orquestación (std
// pelado, como el motor): raíz del repo, directorios temporales, puerto
// libre, sondeo HTTP a mano, localización de binarios de PostgreSQL y el
// clúster efímero con limpieza garantizada (Drop).
// POR QUÉ módulo compartido y no duplicado: contrato-sidecar.rs y
// ciclo-vida.rs viven como binarios de prueba separados (cargo compila cada
// tests/*.rs aparte) y comparten exactamente estas piezas — el humo de B.2
// tomó la decisión inversa (duplicar para congelar evidencia); aquí las dos
// pruebas son de ESTA sección y evolucionan juntas.
// CONVENCIONES: mismos patrones que los humos de B.2/B.4/B.5 (orden de
// búsqueda de PG, initdb con confianza local en 127.0.0.1, pg_ctl con -w),
// mensajes en español (directriz 1).
// =============================================================================
#![allow(dead_code)] // cada binario de pruebas usa el subconjunto que necesita

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// Raíz del repositorio (donde viven suite.pin.json, sidecar/, dist/ y
/// .vendor/): dos niveles arriba del crate de orquestación.
pub fn raiz_repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("no se pudo resolver la raíz del repo desde el crate de orquestación")
}

/// Directorio temporal propio (temp + prefijo + pid + nanos): las pruebas no
/// tocan configuración ni archivos reales de quien corre.
pub fn directorio_temporal(prefijo: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("el reloj del sistema anda antes de 1970")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("{prefijo}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("no se pudo crear el directorio temporal de la prueba");
    dir
}

/// Puerto TCP libre en 127.0.0.1 (mismo mecanismo del sidecar: enlaza al 0,
/// anota el puerto y suelta — carrera mínima aceptada en 127.0.0.1).
pub fn puerto_libre() -> u16 {
    let oyente = TcpListener::bind("127.0.0.1:0").expect("no se pudo pedir un puerto libre");
    oyente
        .local_addr()
        .expect("sin dirección del oyente")
        .port()
}

/// Sondeo HTTP de /gestion/api/health SIN cliente alguno (std puro): abre el
/// TCP, escribe el GET a mano y devuelve el código de estado de la primera
/// línea. Es la verificación propia de «suite servida» de las pruebas —
/// independiente de la línea SIDECAR_LISTO que ya certificó el sidecar.
pub fn estado_salud(puerto: u16) -> Option<u16> {
    let mut flujo = TcpStream::connect(("127.0.0.1", puerto)).ok()?;
    flujo.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    flujo
        .write_all(
            b"GET /gestion/api/health HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
        )
        .ok()?;
    let mut respuesta = String::new();
    flujo.read_to_string(&mut respuesta).ok()?;
    // «HTTP/1.1 200 OK» → segunda palabra = código.
    respuesta.split_whitespace().nth(1)?.parse().ok()
}

/// ¿El puerto sigue aceptando conexiones? (ciclo de vida: tras el cierre
/// limpio NO debe aceptar — el runtime murió completo, sin huérfanos).
pub fn puerto_acepta(puerto: u16) -> bool {
    TcpStream::connect(("127.0.0.1", puerto)).is_ok()
}

// ---------- HTTP a mano (PC-F-D.2: el ingreso de la semilla, verificado) --------

/// Una respuesta HTTP mínima: estado, cabeceras tal cual llegaron y cuerpo.
/// std puro — el mismo espíritu de `estado_salud`, con lo que la prueba de
/// la semilla necesita para INGRESAR (POST + cookies), no solo sondear.
pub struct RespuestaHttp {
    /// Código de estado de la primera línea («HTTP/1.1 200 OK» → 200).
    pub estado: u16,
    /// Cabeceras tal cual llegaron (una por línea, sin el «\r\n»).
    pub cabeceras: Vec<String>,
    /// El cuerpo de la respuesta como texto (UTF-8 con pérdida).
    pub cuerpo: String,
}

impl RespuestaHttp {
    /// Las cabeceras Set-Cookie (las que fija la respuesta), con su valor
    /// hasta el primer «;» — el frasco mínimo de la prueba: Better Auth fija
    /// la cookie de sesión aquí y la prueba la devuelve en el próximo pedido.
    pub fn cookies(&self) -> Vec<String> {
        self.cabeceras
            .iter()
            .filter(|linea| linea.to_ascii_lowercase().starts_with("set-cookie:"))
            .map(|linea| linea.split_once(':').unwrap().1.trim().to_string())
            .map(|galleta| galleta.split(';').next().unwrap_or_default().to_string())
            .collect()
    }

    /// El valor de una cabecera por nombre (primera aparición, sin registro).
    pub fn cabecera(&self, nombre: &str) -> Option<String> {
        self.cabeceras
            .iter()
            .find(|linea| {
                linea
                    .split_once(':')
                    .is_some_and(|(clave, _)| clave.trim().eq_ignore_ascii_case(nombre))
            })
            .and_then(|linea| linea.split_once(':'))
            .map(|(_, valor)| valor.trim().to_string())
    }
}

/// Un pedido HTTP/1.1 a mano contra 127.0.0.1:<puerto>: método, camino,
/// cabeceras extra y cuerpo opcional — `Connection: close` fijo para que la
/// lectura termine con el cierre del servidor (los pedidos de las pruebas
/// son chicos y el servidor del artefacto honra el close).
pub fn pedido_http(
    puerto: u16,
    metodo: &str,
    camino: &str,
    cabeceras: &[(&str, &str)],
    cuerpo: Option<&str>,
) -> Option<RespuestaHttp> {
    let respuesta = pedido_http_bytes(
        puerto,
        metodo,
        camino,
        cabeceras,
        cuerpo.map(|texto| texto.as_bytes().to_vec()),
    )?;
    // El cuerpo como texto con pérdida: los pedidos de texto (JSON, HTML)
    // no pierden nada; los binarios usan la respuesta de la variante.
    Some(RespuestaHttp {
        estado: respuesta.estado,
        cabeceras: respuesta.cabeceras,
        cuerpo: String::from_utf8_lossy(&respuesta.cuerpo).into_owned(),
    })
}

/// La respuesta con el cuerpo como BYTES crudos (PC-F-D.4: los adjuntos
/// son binarios — subir un JPEG y verificar que lo servido es BYTE A BYTE
/// lo subido exige la forma cruda, sin la pérdida del texto).
pub struct RespuestaHttpBytes {
    /// Código de estado de la primera línea («HTTP/1.1 200 OK» → 200).
    pub estado: u16,
    /// Cabeceras tal cual llegaron (una por línea, sin el «\r\n»).
    pub cabeceras: Vec<String>,
    /// El cuerpo de la respuesta, bytes crudos.
    pub cuerpo: Vec<u8>,
}

/// Decodifica la codificación por BLOQUES de HTTP/1.1 (RFC 9112 §7.1):
/// «<tamaño-hex>\r\n<tamaño bytes>\r\n…0\r\n\r\n» → los bytes de carga.
/// POR QUÉ (lección de PC-F-D.4): el servidor del artefacto responde los
/// ADJUNTOS con «Transfer-Encoding: chunked» (sin Content-Length) — la
/// WebView lo decodifica sola, el cliente a mano tiene que hacerlo él.
/// Binaria y segura: el tamaño del bloque se lee ANTES de los bytes, así
/// un «\r\n» DENTRO del contenido jamás confunde el encuadre. La extensión
/// de tamaño («;ext=…», rara vez usada) se ignora como manda la RFC.
fn decodificar_bloques(cru: &[u8]) -> Vec<u8> {
    let mut cuerpo = Vec::new();
    let mut pos = 0;
    while let Some(fin) = cru[pos..].windows(2).position(|v| v == b"\r\n") {
        let linea = String::from_utf8_lossy(&cru[pos..pos + fin]).into_owned();
        // El tamaño en hexagonal; «;» separa extensiones que no interesan.
        let tamaño =
            usize::from_str_radix(linea.split(';').next().unwrap_or("0").trim(), 16).unwrap_or(0);
        pos += fin + 2; // salta la línea de tamaño (con su «\r\n»).
        if tamaño == 0 {
            break; // bloque final: lo que sigue son remolques, no cuerpo.
        }
        let fin_bloque = (pos + tamaño).min(cru.len());
        cuerpo.extend_from_slice(&cru[pos..fin_bloque]);
        pos = fin_bloque + 2; // salta el «\r\n» que cierra el bloque.
    }
    cuerpo
}

/// El pedido HTTP con cuerpo BINARIO (multipart con archivos, verificación
/// de bytes servidos): misma forma que `pedido_http`, el cuerpo es un
/// arreglo de bytes y la respuesta llega cruda.
pub fn pedido_http_bytes(
    puerto: u16,
    metodo: &str,
    camino: &str,
    cabeceras: &[(&str, &str)],
    cuerpo: Option<Vec<u8>>,
) -> Option<RespuestaHttpBytes> {
    let mut flujo = TcpStream::connect(("127.0.0.1", puerto)).ok()?;
    flujo.set_read_timeout(Some(Duration::from_secs(10))).ok()?;
    let mut pedido =
        format!("{metodo} {camino} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n");
    for (clave, valor) in cabeceras {
        pedido.push_str(&format!("{clave}: {valor}\r\n"));
    }
    if let Some(cuerpo) = &cuerpo {
        pedido.push_str(&format!("Content-Length: {}\r\n", cuerpo.len()));
    }
    pedido.push_str("\r\n");
    let mut crudo = pedido.into_bytes();
    if let Some(cuerpo) = cuerpo {
        crudo.extend_from_slice(&cuerpo);
    }
    flujo.write_all(&crudo).ok()?;
    let mut respuesta = Vec::new();
    flujo.read_to_end(&mut respuesta).ok()?;
    // Cabeza y cuerpo: el primer «\r\n\r\n» los separa.
    let corte = respuesta.windows(4).position(|v| v == b"\r\n\r\n")?;
    let cabeza = String::from_utf8_lossy(&respuesta[..corte]).into_owned();
    let mut lineas = cabeza.split("\r\n");
    let estado = lineas.next()?.split_whitespace().nth(1)?.parse().ok()?;
    let cabeceras: Vec<String> = lineas.map(|linea| linea.to_string()).collect();
    // ¿Vino por bloques? El cuerpo crudo trae el ENCUADRE y hay que
    // decodificarlo (arriba el porqué) — si no, son los bytes finales.
    let por_bloques = cabeceras.iter().any(|linea| {
        linea.split_once(':').is_some_and(|(clave, valor)| {
            clave.trim().eq_ignore_ascii_case("transfer-encoding")
                && valor.trim().eq_ignore_ascii_case("chunked")
        })
    });
    let cuerpo_final = if por_bloques {
        decodificar_bloques(&respuesta[corte + 4..])
    } else {
        respuesta[corte + 4..].to_vec()
    };
    Some(RespuestaHttpBytes {
        estado,
        cabeceras,
        cuerpo: cuerpo_final,
    })
}

// ---------- PostgreSQL local (mismo orden de búsqueda que los humos de B) ------

/// PostgreSQL localizado: en el PATH o en una carpeta concreta.
#[derive(Debug, Clone)]
pub struct Postgres {
    /// Carpeta de binarios (None = están en el PATH tal cual).
    dir: Option<PathBuf>,
}

impl Postgres {
    /// Comando de un binario de PostgreSQL (initdb, pg_ctl, …).
    pub fn comando(&self, nombre: &str) -> Command {
        match &self.dir {
            Some(dir) => Command::new(dir.join(nombre)),
            None => Command::new(nombre),
        }
    }
}

/// Localiza binarios de PostgreSQL con el MISMO orden de los humos de
/// B.2/B.4/B.5: `PG_BINARIOS` > `PATH` > `/usr/lib/postgresql/*` >
/// `~/herramientas/pg*/bin`. None si no hay ninguno (la prueba lo reporta).
pub fn localizar_postgres() -> Option<Postgres> {
    if let Ok(dir) = std::env::var("PG_BINARIOS") {
        if Path::new(&dir).join("initdb").is_file() {
            return Some(Postgres {
                dir: Some(PathBuf::from(dir)),
            });
        }
    }
    if Command::new("initdb").arg("--version").output().is_ok() {
        return Some(Postgres { dir: None });
    }
    let mut candidatos: Vec<PathBuf> = Vec::new();
    let casa = std::env::var("HOME").unwrap_or_default();
    for base in [
        "/usr/lib/postgresql".to_string(),
        format!("{casa}/.herramientas"),
    ] {
        let Ok(entradas) = std::fs::read_dir(&base) else {
            continue;
        };
        for entrada in entradas.flatten() {
            let bin = entrada.path().join("bin");
            if bin.join("initdb").is_file() {
                candidatos.push(bin);
            }
        }
    }
    candidatos.sort();
    candidatos.pop().map(|dir| Postgres { dir: Some(dir) })
}

// ---------- clúster efímero (patrón de los humos, con Drop) ---------------------

/// Clúster PostgreSQL efímero para una prueba completa: initdb en un temporal
/// (confianza local, solo 127.0.0.1), pg_ctl start con puerto dinámico y
/// limpieza TOTAL al soltarlo (stop inmediato + borrar el clúster) — aunque
/// la prueba reviente (Drop).
pub struct ClusterEfimero {
    /// Carpeta del clúster (la borra el Drop).
    pub dir: PathBuf,
    /// Puerto TCP donde escucha (solo 127.0.0.1).
    pub puerto: u16,
    /// Binarios con los que nació (para el stop del Drop).
    postgres: Postgres,
}

impl ClusterEfimero {
    /// Crea y arranca el clúster; falla con el diagnóstico de initdb/pg_ctl.
    pub fn nuevo(postgres: &Postgres) -> std::io::Result<Self> {
        let dir = directorio_temporal("orquestacion-pg");
        let dir_texto = dir.to_str().expect("ruta temporal UTF-8").to_string();
        let puerto = puerto_libre();

        let initdb = postgres
            .comando("initdb")
            .args([
                "-D",
                &dir_texto,
                "-U",
                "suite",
                "--auth=trust",
                "-E",
                "UTF8",
            ])
            .output()?;
        if !initdb.status.success() {
            return Err(std::io::Error::other(format!(
                "initdb falló: {}",
                String::from_utf8_lossy(&initdb.stderr)
            )));
        }

        // Misma forma que los humos: puerto dinámico, escucha solo en
        // 127.0.0.1, sockets unix dentro del propio clúster, espera activa.
        //
        // TRAMPA DE DAEMON (lección de esta sesión): pg_ctl start DAEMONIZA al
        // servidor postgres, que hereda los descriptores de pg_ctl — con
        // `.output()` (tuberías) la lectura esperaría un EOF que el demonio
        // jamás cierra y la prueba colgaría para siempre. Los humos de Node lo
        // esquivan con stdio «ignore»; aquí: stdio nulo + el registro del
        // servidor a un archivo con `-l` (el diagnóstico de un arranque fallido
        // se lee del archivo, no de la tubería).
        let opciones = format!(
            "-p {puerto} -c listen_addresses=127.0.0.1 -c unix_socket_directories={dir_texto}"
        );
        let bitacora = dir.join("pg-ctl.log");
        let bitacora_texto = bitacora.to_str().expect("ruta temporal UTF-8").to_string();
        let inicio = postgres
            .comando("pg_ctl")
            .args([
                "-D",
                &dir_texto,
                "-l",
                &bitacora_texto,
                "-o",
                &opciones,
                "-w",
                "-t",
                "30",
                "start",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()?;
        if !inicio.success() {
            let bitacora_pg = std::fs::read_to_string(&bitacora).unwrap_or_default();
            return Err(std::io::Error::other(format!(
                "pg_ctl start falló ({}): {bitacora_pg}",
                inicio.code().unwrap_or(-1)
            )));
        }

        Ok(Self {
            dir,
            puerto,
            postgres: postgres.clone(),
        })
    }

    /// URL de la base para la prueba: SIN «neon.tech» (la condición exacta
    /// que selecciona la rama PrismaPg por TCP del original — ADR-0002),
    /// sin contraseña (confianza local del clúster efímero).
    pub fn url(&self) -> String {
        format!("postgresql://suite@127.0.0.1:{}/postgres", self.puerto)
    }

    /// URL de la base de un TERRITORIO concreto de este clúster: la forma de
    /// perfiles.json desde PC-F-C.3 (una base POR territorio — ADR-0003),
    /// sin contraseña (confianza local). La base NO hace falta que exista
    /// todavía: la crea el paso de preparación del motor (PC-F-D.1) — así la
    /// prueban las pruebas de migraciones del primer arranque por perfil.
    pub fn url_con_base(&self, base: &str) -> String {
        format!("postgresql://suite@127.0.0.1:{}/{base}", self.puerto)
    }

    /// Un binario de ESTE clúster (pg_ctl de nuevo, p. ej.): la prueba de
    /// PC-F-E.3 para y rearma el clúster «remoto» para simular la red
    /// intermitente — mismo clúster, mismos datos, disponibilidad cortada.
    pub fn comando(&self, nombre: &str) -> std::process::Command {
        self.postgres.comando(nombre)
    }

    /// Las opciones de arranque del clúster (las MISMAS con que nació):
    /// rearrear tras una parada de prueba usa exactamente esta forma.
    pub fn opciones_arranque(&self) -> String {
        format!(
            "-p {} -c listen_addresses=127.0.0.1 -c unix_socket_directories={}",
            self.puerto,
            self.dir.to_string_lossy()
        )
    }
}

impl Drop for ClusterEfimero {
    fn drop(&mut self) {
        // Parada inmediata (es un clúster de prueba: nada que flushear con
        // cortesía) y borrado del clúster completo — el temporal no sobrevive.
        // stdio nulo por la misma trampa de daemon del arranque: no dar al
        // demonio ninguna tubería que sostener.
        let _ = self
            .postgres
            .comando("pg_ctl")
            .args([
                "-D",
                self.dir.to_str().unwrap_or_default(),
                "-m",
                "immediate",
                "stop",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

// ---------- piezas de las pruebas de adjuntos y sync (D.4/E.3) --------------------

/** Un JPEG mínimo y DETERMINISTA: SOI + APP0/JFIF + carga útil fija + EOI —
 *  un sobre bien formado cuyos bytes exactos se comparan de ida y vuelta
 *  (subida → disco → servicio) sin depender de codificador alguno. */
pub fn jpeg_prueba() -> Vec<u8> {
    let mut bytes = vec![
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x01, 0x01, 0x00,
        0x48, 0x00, 0x48, 0x00, 0x00,
    ];
    // Carga útil reconocible (la comparación byte a byte no pasa por
    // casualidad): una escalera fija de 16 bytes.
    bytes.extend_from_slice(&[
        0xC0, 0xFF, 0xEE, 0xBA, 0xBE, 0x00, 0x0F, 0xA5, 0x5A, 0x99, 0x12, 0x34, 0x56, 0x78, 0x9A,
        0xBC,
    ]);
    bytes.extend_from_slice(&[0xFF, 0xD9]); // EOI
    bytes
}

/** Arma un cuerpo multipart/form-data a mano (std puro): un archivo con su
 *  nombre y tipo, y los campos de texto que la ruta pida. */
pub fn multipart(borde: &str, archivo: (&str, &str, &[u8]), campos: &[(&str, &str)]) -> Vec<u8> {
    let mut cuerpo = Vec::new();
    cuerpo.extend_from_slice(format!("--{borde}\r\n").as_bytes());
    cuerpo.extend_from_slice(
        format!(
            "Content-Disposition: form-data; name=\"archivo\"; filename=\"{}\"\r\n",
            archivo.0
        )
        .as_bytes(),
    );
    cuerpo.extend_from_slice(format!("Content-Type: {}\r\n\r\n", archivo.1).as_bytes());
    cuerpo.extend_from_slice(archivo.2);
    cuerpo.extend_from_slice(b"\r\n");
    for (nombre, valor) in campos {
        cuerpo.extend_from_slice(format!("--{borde}\r\n").as_bytes());
        cuerpo.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{nombre}\"\r\n\r\n").as_bytes(),
        );
        cuerpo.extend_from_slice(valor.as_bytes());
        cuerpo.extend_from_slice(b"\r\n");
    }
    cuerpo.extend_from_slice(format!("--{borde}--\r\n").as_bytes());
    cuerpo
}

/** Extrae el valor de una clave textual de un JSON chato de respuesta (sin
 *  parser: la clave con su valor entre comillas basta — la misma forma que
 *  las rutas del pin devuelven). */
pub fn valor_de_json(texto: &str, clave: &str) -> Option<String> {
    let marca = format!("\"{clave}\":\"");
    let inicio = texto.find(&marca)? + marca.len();
    let fin = texto[inicio..].find('"')? + inicio;
    Some(texto[inicio..fin].to_string())
}
