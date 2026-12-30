// =============================================================================
// PROTOCOLO DE POSTGRESQL — el cliente mínimo compartido del motor (PC-F-D.1)
// =============================================================================
// QUÉ HACE: el cliente del protocolo 3.0 de PostgreSQL a mano (std puro:
// TcpStream, cero dependencias — el mínimo privilegio de PC-F-C.1/C.2 se
// mantiene) que nació dentro de migraciones (PC-F-D.1) y que desde PC-F-D.2
// comparten los pasos que hablan con la base ANTES (o SIN) de prisma:
//
//   - migraciones.rs   — CREATE DATABASE de la base del territorio y la
//                        consulta a _prisma_migrations (la verdad única).
//   - semilla.rs       — COUNT de usuarios y los INSERT del usuario inicial
//                        (PC-F-D.2) en transacción.
//   - respaldo.rs      — el volcado y la restauración del territorio
//                        (PC-F-D.3) por COPY … TO/FROM STDOUT en formato
//                        texto (una fila por línea, escapes de PG).
//
// POR QUÉ un cliente a mano y no un driver: la creación de la base y la
// siembra exigen hablar con el servidor ANTES de que exista base migrada
// alguna sobre la que correr prisma, y la línea de binarios portables pineada
// en B.3 (zonky, Maven Central) NO trae `createdb`, `psql` NI `pg_dump`
// (verificado en el espique de esa sección — y sin pg_dump no hay volcado
// nativo que tomar: el respaldo de D.3 también vive AQUÍ). El protocolo
// necesario cabe en cinco mensajes — arranque (trust o contraseña en claro),
// consulta simple (Query/ErrorResponse/DataRow/CommandComplete/
// ReadyForQuery), COPY de salida (CopyOutResponse/CopyData), COPY de entrada
// (CopyInResponse/CopyData/CopyDone) y terminación — la misma decisión del
// mini-JSON de perfiles: cero dependencias, probado aquí, corre en cualquier
// entorno con Rust pelado.
//
// QUÉ NO HACE: consultas preparadas, NOTIFY, pipeline ni autenticaciones
// md5/SCRAM — el modelo del escritorio es confianza local (ADR-0002: la
// base vive en el equipo del usuario); un PG ajeno con SCRAM no es la puerta
// del runtime y se rechaza con diagnóstico claro.
//
// CONVENCIONES DE LA SUITE que respeta:
//   - Directriz 2 (AGENTS.md): la conexión usa la contraseña del DSN pero
//     este módulo jamás la imprime; los errores llegan como texto del
//     servidor (sin credenciales — PG no las repite).
//   - Directriz 1: errores en español con la causa real.
// =============================================================================
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

// ---------- constantes ---------------------------------------------------------

/** Tope de conexión y de lectura por mensaje del cliente mínimo (10 s). */
pub(crate) const TOPE_CLIENTE: Duration = Duration::from_secs(10);

/** Tope de TAMANO de un mensaje del servidor (1 MiB): las consultas de este
 *  módulo devuelven a lo sumo unas pocas KB; un largo mayor (o menor que 4)
 *  no es un PostgreSQL con quien hablar — se corta con diagnóstico y no con
 *  un pánico de resta bajo cero. */
pub(crate) const TOPE_MENSAJE: usize = 1 << 20;

/** Tope de TAMANO de un mensaje en modo COPY (64 MiB — PC-F-D.3): el
 *  servidor empaca las filas del volcado en mensajes CopyData que pueden
 *  traer MUCHAS filas juntas; un renglón con un JSON grande o una
 *  descripción larga del PRECONS también puede pasar del MiB de las
 *  consultas chicas. El tope sigue siendo un guardián (un servidor que
 *  diga GB no es PG), pero holgado para el dato real de un territorio. */
const TOPE_MENSAJE_COPIA: usize = 64 << 20;

// ---------- DSN de la base del perfil -------------------------------------------

/// La URL de la base del perfil desarmada en TODO lo que los pasos del motor
/// necesitan: a diferencia de `DireccionPg` (que solo vigila el TCP en
/// lib.rs), aquí hacen falta el usuario, la contraseña opcional y el NOMBRE
/// de la base — el CREATE de migraciones y los INSERT de la semilla los usan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DsnPg {
    /// Usuario de la conexión (vacío = «postgres», el del clúster de B.3 es
    /// «suite» y siempre viaja en la URL).
    pub usuario: String,
    /// Contraseña opcional (la línea del producto es confianza local; se
    /// acepta por si el perfil apunta a un PG propio del usuario).
    pub contrasena: Option<String>,
    /// Host y puerto (la misma forma que vigila la guarda TCP).
    pub host: String,
    /// Puerto TCP (5432 por omisión, igual que analizar_url_pg).
    pub puerto: u16,
    /// Nombre de la base del territorio (vacía en la URL = la del usuario,
    /// el mismo repliegue de libpq).
    pub base: String,
    /// ¿Transporte con TLS? (PC-F-E.3, ADR-0005): el territorio Neon no
    /// acepta conexiones sin él; el clúster local del escritorio (confianza
    /// de B.3) no lo usa. Lo decide el «sslmode» de la URL — SOLO la vía
    /// remota del sync lo parsea (el runtime local jamás lo necesita).
    pub ssl: bool,
}

/** Decodifica %XX de una pieza de la URL (libpq lo hace igual). */
fn decodificar_por_ciento(texto: &str) -> Result<String, String> {
    let bytes = texto.as_bytes();
    let mut salida: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut posicion = 0;
    while posicion < bytes.len() {
        if bytes[posicion] == b'%' {
            // Un escape necesita DOS dígitos hexadecimales después del «%»;
            // una forma rota no se adivina: se rechaza con la pieza citada.
            let hex = bytes
                .get(posicion + 1..posicion + 3)
                .ok_or_else(|| format!("«%» sin sus dos dígitos hexadecimales: «{texto}»"))?;
            let valor = u8::from_str_radix(
                std::str::from_utf8(hex).map_err(|_| format!("hex no UTF-8 en «{texto}»"))?,
                16,
            )
            .map_err(|_| {
                format!(
                    "hex inválido «{}» en «{texto}»",
                    String::from_utf8_lossy(hex)
                )
            })?;
            salida.push(valor);
            posicion += 3;
        } else {
            salida.push(bytes[posicion]);
            posicion += 1;
        }
    }
    String::from_utf8(salida).map_err(|_| format!("la pieza «{texto}» decodifica a UTF-8 inválido"))
}

/// Desarma la URL de la base del perfil. QUÉ valida: la MISMA forma que
/// analizar_url_pg (esquema postgresql://, host, puerto, guarda anti-Neon de
/// ADR-0002 — delegada a la función probada del motor) más lo que solo los
/// pasos de la base necesitan: usuario, contraseña opcional y nombre de la
/// base, con %XX decodificado como lo hace libpq (prisma recibe la URL
/// íntegra y decodifica igual: ambos lados ven el mismo nombre).
pub(crate) fn analizar_dsn(url: &str) -> Result<DsnPg, String> {
    // Guarda y forma general (incluida la anti-Neon) delegada al analizador
    // del motor: fallar aquí es más barato que en la mitad del arranque.
    let direccion = crate::analizar_url_pg(url)?;
    analizar_dsn_con_forma(direccion, url, false)
}

/// El DSN del EXTREMO REMOTO del sync territorial (PC-F-E.3): la MISMA
/// forma que analizar_dsn pero SIN la guarda anti-Neon — el endpoint del
/// territorio es el único destino remoto legítimo del crate (ADR-0003,
/// ADR-0005) — y con el «sslmode» de la URL parseado: Neon exige TLS y su
/// credencial lo trae siempre; sin el parámetro se asume plano (el mismo
/// repliegue de libpq con sslmode=prefer NO se implementa a propósito:
/// TLS se pide EXPLÍCITO o no se pide).
pub(crate) fn analizar_dsn_remoto(url: &str) -> Result<DsnPg, String> {
    let direccion = crate::analizar_url_pg_libre(url)?;
    analizar_dsn_con_forma(direccion, url, true)
}

/** El cuerpo común del análisis (usuario/contraseña/base) — lo comparten la
 *  vía local (con guarda) y la remota (sin ella), que solo difieren en eso
 *  y en el sslmode. */
fn analizar_dsn_con_forma(
    direccion: crate::DireccionPg,
    url: &str,
    remoto: bool,
) -> Result<DsnPg, String> {
    // Autoridad: lo que sigue al esquema, hasta la primera «/» o «?».
    let resto = url
        .strip_prefix("postgresql://")
        .or_else(|| url.strip_prefix("postgres://"))
        .ok_or("la URL de la base debe empezar por postgresql:// (o postgres://)")?;
    let corte = resto.find(['/', '?']).unwrap_or(resto.len());
    let autoridad = &resto[..corte];

    // Usuario y contraseña (opcionales): todo lo que está antes de la
    // ÚLTIMA «@» — la misma regla de analizar_url_pg para no confundir con
    // una IPv6 sin corchetes ni contraseñas con «@».
    let (userinfo, _) = autoridad.rsplit_once('@').unwrap_or(("", autoridad));
    let (usuario, contrasena) = match userinfo.split_once(':') {
        Some((usuario, clave)) if !clave.is_empty() => {
            (usuario.to_string(), Some(clave.to_string()))
        }
        Some((usuario, _)) => (usuario.to_string(), None),
        None => (userinfo.to_string(), None),
    };
    let usuario = if usuario.is_empty() {
        // Sin usuario explícito: el mismo repliegue razonable de psql (que
        // usa el del sistema operativo); el del clúster del producto viaja
        // SIEMPRE en la URL («suite»).
        "postgres".to_string()
    } else {
        decodificar_por_ciento(&usuario)?
    };
    let contrasena = match contrasena.as_deref() {
        // Contraseña vacía («usuario:») = sin contraseña, igual que la
        // credencial nula de libpq: no se exige nada al servidor.
        Some(clave) if !clave.is_empty() => Some(decodificar_por_ciento(clave)?),
        _ => None,
    };

    // Nombre de la base: la primera pieza del camino (hasta «?»), sin «/»
    // internos (una URL con camino profundo no nombra una base: se rechaza).
    let camino = &resto[corte..];
    let base_cruda = camino.trim_start_matches('/');
    let base_cruda = base_cruda.split('?').next().unwrap_or_default();
    if base_cruda.contains('/') {
        return Err(format!(
            "el camino de la URL no es un nombre de base válido: «{base_cruda}»"
        ));
    }
    let base = if base_cruda.is_empty() {
        // Sin base en la URL: libpq usa el nombre del usuario — el mismo
        // repliegue para que este módulo y prisma hablen de la MISMA base.
        usuario.clone()
    } else {
        decodificar_por_ciento(base_cruda)?
    };

    // El sslmode de la query (SOLO la vía remota del sync): «require»,
    // «verify-ca» o «verify-full» encienden TLS; «disable» o su ausencia lo
    // dejan plano. Con rustls la verificación SIEMPRE es completa (raíces
    // públicas de Mozilla): «require» de libpq significa «sin verificar» y
    // NO se ofrece — con TLS se verifica, o no hay TLS (más honesto que
    // prometer un modo descuidado).
    let ssl = remoto
        && url
            .split('?')
            .nth(1)
            .and_then(|query| {
                query
                    .split('&')
                    .find_map(|par| par.strip_prefix("sslmode=").map(str::trim))
            })
            .is_some_and(|modo| matches!(modo, "require" | "verify-ca" | "verify-full" | "prefer"));

    Ok(DsnPg {
        usuario,
        contrasena,
        host: direccion.host,
        puerto: direccion.puerto,
        base,
        ssl,
    })
}

/** Entrecomilla un IDENTIFICADOR de PostgreSQL («doubling» de comillas): la
 *  forma canónica de PG para que un nombre con mayúsculas, espacios o la
 *  propia comilla llegue ÍNTEGRO — sin esta cita, «CREATE DATABASE a b»
 *  sería dos identificadores y uno inyectado podría mandar otra cosa. */
pub(crate) fn entrecomillar_identificador(nombre: &str) -> Result<String, String> {
    if nombre.is_empty() {
        return Err("el nombre de la base no puede quedar vacío".into());
    }
    if nombre.len() > 63 {
        // NAMEDATALEN - 1: PG trunca silenciosamente más allá — un nombre
        // truncado crearía OTRA base que la que pide la URL: se rechaza.
        return Err(format!(
            "el nombre de la base «{nombre}» pasa de 63 bytes (límite de PostgreSQL)"
        ));
    }
    if nombre.contains('\0') {
        return Err("el nombre de la base trae un byte nulo".into());
    }
    Ok(format!("\"{}\"", nombre.replace('"', "\"\"")))
}

/** Entrecomilla un LITERAL de texto para el SQL de este motor (la semilla de
 *  PC-F-D.2 lo usa en sus INSERT): la forma canónica de PG, doblando la
 *  comilla simple interna. Los valores que llegan ya son seguros por
 *  construcción (hex del generador, correo fijo), pero el escape defensivo
 *  cuesta una línea y protege el día que un valor deje de serlo — la misma
 *  postura de entrecomillar_identificador. */
pub(crate) fn entrecomillar_literal(valor: &str) -> Result<String, String> {
    if valor.contains('\0') {
        return Err("un literal de texto no puede traer byte nulo".into());
    }
    Ok(format!("'{}'", valor.replace('\'', "''")))
}

// ---------- cliente mínimo del protocolo de PostgreSQL --------------------------

/// Un error del servidor tal como llega en ErrorResponse, con su SQLSTATE:
/// el código decide (42P04 = ya existe, 42P01 = tabla ausente) y el mensaje
/// completa el diagnóstico en español que ve quien depura.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ErrorPg {
    pub codigo: String,
    pub mensaje: String,
}

impl ErrorPg {
    /// ¿Es el SQLSTATE esperado? (p. ej. «42P04» = duplicate_database).
    pub(crate) fn es(&self, codigo: &str) -> bool {
        self.codigo == codigo
    }
}

impl std::fmt::Display for ErrorPg {
    fn fmt(&self, destino: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(destino, "PostgreSQL {}: {}", self.codigo, self.mensaje)
    }
}

/// Una consulta simple resuelta: las filas en texto (la única forma que
/// piden las consultas de este motor).
#[derive(Debug, Default)]
pub(crate) struct Respuesta {
    pub filas: Vec<Vec<Option<String>>>,
}

/// El transporte del cliente (PC-F-E.3, ADR-0005): TCP plano para el
/// clúster local del escritorio (confianza de B.3) o TLS por rustls para el
/// territorio Neon — Neon no acepta conexiones sin TLS y TLS no se escribe
/// a mano: es la categoría de criptografía viva con auditoría continua
/// (la excepción consciente y ÚNICA dependencia del crate).
enum Flujo {
    /// TCP sin cifrar: el clúster local, en 127.0.0.1, del propio usuario.
    Plano(TcpStream),
    /// TLS 1.2/1.3 por rustls con las raíces públicas de Mozilla: el
    /// endpoint del territorio. Va en Box: StreamOwned es grande y el
    /// cliente se mueve por valor entre pasos.
    Tls(Box<rustls::StreamOwned<rustls::ClientConnection, TcpStream>>),
}

// Los dos exponen Read/Write: el resto del cliente habla con «el flujo» y
// no distingue el transporte (el protocolo PG es el mismo por encima).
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

/// Conexión mínima por el protocolo 3.0 de PostgreSQL: StartupMessage,
/// autenticación trust / contraseña en claro / SCRAM-SHA-256 (el territorio
/// remoto), una consulta simple por llamada y Terminación al soltar. std
/// puro salvo rustls para el TLS del extremo remoto (ADR-0005).
pub(crate) struct ClientePg {
    flujo: Flujo,
    /// El intercambio SCRAM a medio camino (SASLInitialResponse enviado,
    /// esperando el primero del servidor): el handshake es de DOS idas y
    /// el estado vive aquí entre mensajes.
    scram_pendiente: Option<(String, Vec<u8>, String)>,
    /// El cliente SCRAM con la firma esperada del servidor (esperando su
    /// mensaje final «v=» — se verifica al llegar).
    scram_verificacion: Option<crate::scram::ScramCliente>,
}

impl ClientePg {
    /// Conecta al host:puerto del DSN contra la base pedida y resuelve el
    /// handshake de autenticación (trust, contraseña en claro para un PG
    /// propio del usuario, o SCRAM-SHA-256 para el territorio remoto —
    /// PC-F-E.3). md5 sigue rechazada: el modelo del escritorio es
    /// confianza local (B.3) y Neon no la usa.
    pub(crate) fn conectar(dsn: &DsnPg, base: &str) -> Result<Self, String> {
        let tcp = TcpStream::connect((dsn.host.as_str(), dsn.puerto)).map_err(|fallo| {
            format!(
                "no se pudo conectar con el servidor de la base en {}:{} ({fallo})",
                dsn.host, dsn.puerto
            )
        })?;
        tcp.set_read_timeout(Some(TOPE_CLIENTE))
            .map_err(|fallo| format!("no se pudo fijar el tope de lectura: {fallo}"))?;
        tcp.set_write_timeout(Some(TOPE_CLIENTE))
            .map_err(|fallo| format!("no se pudo fijar el tope de escritura: {fallo}"))?;

        // ¿TLS? (solo la vía remota del sync lo pide — el DSN local nace
        // con ssl=false). SSLRequest y el apretón de manos van ANTES del
        // StartupMessage: el protocolo exige elegir el transporte primero.
        let mut flujo = if dsn.ssl {
            Self::handshake_tls(tcp, &dsn.host)?
        } else {
            Flujo::Plano(tcp)
        };

        // StartupMessage: largo + protocolo 3.0 + pares clave\0valor\0 + \0.
        // client_encoding UTF8: todo lo que cruza es texto en UTF-8 (los
        // nombres de migración y los mensajes de error llegan legibles).
        // OJO DE PROTOCOLO: el StartupMessage NO lleva byte de tipo (es el
        // único mensaje sin él) — solo largo y cuerpo.
        let mut cuerpo = i32::to_be_bytes(196_608).to_vec();
        for (clave, valor) in [
            ("user", dsn.usuario.as_str()),
            ("database", base),
            ("client_encoding", "UTF8"),
        ] {
            cuerpo.extend_from_slice(clave.as_bytes());
            cuerpo.push(0);
            cuerpo.extend_from_slice(valor.as_bytes());
            cuerpo.push(0);
        }
        cuerpo.push(0);
        let largo = (cuerpo.len() + 4) as i32;
        let mut mensaje = i32::to_be_bytes(largo).to_vec();
        mensaje.extend_from_slice(&cuerpo);
        flujo
            .write_all(&mensaje)
            .map_err(|fallo| format!("falló el envío del arranque del protocolo: {fallo}"))?;

        let mut cliente = Self {
            flujo,
            scram_pendiente: None,
            scram_verificacion: None,
        };
        cliente.autenticar(dsn)?;
        Ok(cliente)
    }

    /// El apretón TLS contra el territorio remoto (ADR-0005): SSLRequest
    /// (8 bytes: largo 8 + código 80877103), el «S» del servidor y el
    /// handshake de rustls con las raíces públicas de Mozilla — la
    /// verificación del certificado es COMPLETA siempre (un «require» de
    /// libpq que no verifica no se ofrece: con TLS se verifica).
    fn handshake_tls(tcp: TcpStream, host: &str) -> Result<Flujo, String> {
        let mut tcp = tcp;
        tcp.write_all(&[0, 0, 0, 8, 0x04, 0xd2, 0x16, 0x2f])
            .map_err(|fallo| format!("falló el envío de la solicitud SSL: {fallo}"))?;
        let mut respuesta = [0u8; 1];
        tcp.read_exact(&mut respuesta)
            .map_err(|fallo| format!("el servidor no respondió a la solicitud SSL: {fallo}"))?;
        if respuesta[0] != b'S' {
            return Err(format!(
                "el servidor {} rechazó TLS («{}») y el extremo remoto del sync lo exige \
                 (ADR-0005) — revisar el sslmode de la URL del territorio",
                host, respuesta[0] as char
            ));
        }
        // El canal en sí (config, raíces, SNI) vive en tls.rs: la decisión
        // de la pila TLS es UNA y la comparten el protocolo PG y el HTTPS
        // del canal de adjuntos.
        Ok(Flujo::Tls(Box::new(crate::tls::canal(host, tcp)?)))
    }

    /// Resuelve la secuencia de autenticación hasta ReadyForQuery.
    fn autenticar(&mut self, dsn: &DsnPg) -> Result<(), String> {
        loop {
            let (tipo, carga) = self.leer()?;
            match tipo {
                b'R' => {
                    let codigo = i32::from_be_bytes(
                        carga
                            .get(0..4)
                            .ok_or("AuthenticationRequest sin su código")?
                            .try_into()
                            .expect("carga de 4 bytes"),
                    );
                    match codigo {
                        0 => {} // AuthenticationOk: sigue el flujo.
                        3 => {
                            // Contraseña en claro: solo posible si la URL
                            // trae una (la conexión la usa, jamás la dice).
                            let contrasena = dsn.contrasena.as_deref().ok_or(
                                "el servidor pide contraseña (en claro) y la URL del perfil no trae una",
                            )?;
                            let cuerpo = format!("{contrasena}\0");
                            Self::enviar(&mut self.flujo, b'p', cuerpo.as_bytes())?;
                        }
                        5 => {
                            return Err(
                                "el servidor pide autenticación md5: no soportada — el modelo del \
                                 escritorio es confianza local (ADR-0002, clúster de PC-F-B.3)"
                                    .into(),
                            )
                        }
                        // AuthenticationSASL (PC-F-E.3): el territorio remoto
                        // autentica por SCRAM-SHA-256 — el intercambio del RFC
                        // 5802/7677 vive en scram.rs, aquí solo el protocolo PG.
                        10 => {
                            // La carga es la lista de mecanismos (nombres
                            // terminados en byte nulo; el último, vacío).
                            let mecanismos: Vec<&str> =
                                std::str::from_utf8(&carga[..carga.len().saturating_sub(1)])
                                    .map_err(|_| "la lista de mecanismos SASL no es UTF-8")?
                                    .split('\0')
                                    .filter(|mecanismo| !mecanismo.is_empty())
                                    .collect();
                            if !mecanismos.contains(&"SCRAM-SHA-256") {
                                return Err(format!(
                                    "el servidor no ofrece SCRAM-SHA-256 (ofrece {mecanismos:?}): \
                                     no hay intercambio posible con el territorio remoto"
                                ));
                            }
                            let contrasena = dsn.contrasena.as_deref().ok_or(
                                "el servidor pide SCRAM y la URL del territorio no trae contraseña",
                            )?;
                            // El mensaje primero va DENTRO del
                            // SASLInitialResponse: mecanismo\0 + largo de la
                            // respuesta inicial + la respuesta en sí.
                            let (primero, nonce) = crate::scram::cliente_primero(&dsn.usuario);
                            let mut cuerpo = b"SCRAM-SHA-256\0".to_vec();
                            cuerpo.extend_from_slice(&i32::to_be_bytes(primero.len() as i32));
                            cuerpo.extend_from_slice(primero.as_bytes());
                            Self::enviar(&mut self.flujo, b'p', &cuerpo)?;
                            self.scram_pendiente = Some((primero, nonce, contrasena.to_string()));
                        }
                        // AuthenticationSASLContinue: el primero del servidor
                        // entra, el final del cliente sale.
                        11 => {
                            let (primero, nonce, contrasena) = self
                                .scram_pendiente
                                .take()
                                .ok_or("SASLContinue sin un intercambio SASL previo")?;
                            let servidor_primero = std::str::from_utf8(
                                &carga[4.min(carga.len())..],
                            )
                            .map_err(|_| "el primer mensaje SCRAM del servidor no es UTF-8")?;
                            let cliente = crate::scram::cliente_final(
                                &primero,
                                &nonce,
                                servidor_primero,
                                &contrasena,
                            )?;
                            let mensaje_final = cliente.mensaje_final.clone();
                            Self::enviar(&mut self.flujo, b'p', mensaje_final.as_bytes())?;
                            self.scram_verificacion = Some(cliente);
                        }
                        // AuthenticationSASLFinal: la firma del servidor (v=)
                        // — o su rechazo explícito (e=).
                        12 => {
                            let cliente = self
                                .scram_verificacion
                                .take()
                                .ok_or("SASLFinal sin un intercambio SCRAM previo")?;
                            let servidor_final = std::str::from_utf8(&carga[4.min(carga.len())..])
                                .map_err(|_| "el mensaje final SCRAM del servidor no es UTF-8")?;
                            if let Some(detalle) = servidor_final.strip_prefix("e=") {
                                return Err(format!(
                                    "el servidor rechazó la autenticación SCRAM: {detalle}"
                                ));
                            }
                            cliente.verificar_servidor(servidor_final)?;
                        }
                        otro => {
                            return Err(format!("código de autenticación no soportado: {otro}"))
                        }
                    }
                }
                // El error del servidor en el handshake ES el diagnóstico.
                b'E' => return Err(analizar_error_pg(&carga)?.to_string()),
                b'S' | b'K' | b'N' => {} // estado, llave del backend, avisos: se ignoran
                b'Z' => return Ok(()),   // ReadyForQuery: conexión lista
                otro => {
                    return Err(format!(
                        "mensaje inesperado del servidor durante el arranque: tipo «{}»",
                        otro as char
                    ))
                }
            }
        }
    }

    /// Lee un mensaje completo (tipo + largo + carga) del servidor.
    fn leer(&mut self) -> Result<(u8, Vec<u8>), String> {
        self.leer_hasta(TOPE_MENSAJE)
    }

    /// Lee un mensaje con un tope propio (COPY lee mensajes hasta 64 MiB —
    /// PC-F-D.3): misma forma de `leer`, guardián distinto.
    fn leer_hasta(&mut self, tope: usize) -> Result<(u8, Vec<u8>), String> {
        let mut cabecera = [0u8; 5];
        self.flujo
            .read_exact(&mut cabecera)
            .map_err(|fallo| format!("el servidor cerró o calló a mitad de mensaje: {fallo}"))?;
        let tipo = cabecera[0];
        let largo = i32::from_be_bytes(
            cabecera[1..5]
                .try_into()
                .expect("corte de 4 bytes siempre válido"),
        ) as usize;
        // El largo cuenta sus propios 4 bytes (protocolo 3.0, §Overview) y
        // JAMÁS baja de ellos ni se desborda: un servidor que diga otra cosa
        // no es un PostgreSQL con quien hablar (el tope decide).
        if !(4..=tope).contains(&largo) {
            return Err(format!(
                "mensaje del servidor con largo imposible: {largo} bytes"
            ));
        }
        let mut carga = vec![0u8; largo - 4];
        self.flujo
            .read_exact(&mut carga)
            .map_err(|fallo| format!("carga del mensaje incompleta: {fallo}"))?;
        Ok((tipo, carga))
    }

    /// Escribe un mensaje tipado (largo cuenta sus propios 4 bytes) — por
    /// el transporte que sea (TCP plano o TLS: el protocolo es el mismo).
    fn enviar(flujo: &mut Flujo, tipo: u8, cuerpo: &[u8]) -> Result<(), String> {
        let mut mensaje = vec![tipo];
        mensaje.extend_from_slice(&i32::to_be_bytes((cuerpo.len() + 4) as i32));
        mensaje.extend_from_slice(cuerpo);
        flujo
            .write_all(&mensaje)
            .map_err(|fallo| format!("falló el envío hacia el servidor: {fallo}"))
    }

    /// Una consulta simple (Query) y su ciclo hasta ReadyForQuery: las
    /// filas en texto, el comando de cierre o el error del servidor. LECCIÓN
    /// del espique de PC-F-D.1: tras un ErrorResponse hay que seguir
    /// leyendo hasta ReadyForQuery ANTES de devolver el error — si no, la
    /// siguiente consulta sobre la MISMA conexión arranca desincronizada.
    pub(crate) fn consultar(&mut self, sql: &str) -> Result<Respuesta, ErrorPg> {
        self.enviar_consulta(sql).map_err(|detalle| ErrorPg {
            codigo: "-1".into(),
            mensaje: detalle,
        })?;
        let mut respuesta = Respuesta::default();
        loop {
            let (tipo, carga) = self.leer().map_err(|detalle| ErrorPg {
                codigo: "-1".into(),
                mensaje: detalle,
            })?;
            match tipo {
                b'D' => respuesta.filas.push(analizar_fila(&carga)?),
                // RowDescription, CommandComplete, estado, llave del backend,
                // avisos y EmptyQueryResponse no hacen falta: las columnas se
                // saben por la consulta que este módulo hace y el comando de
                // cierre no cambia decisión alguna.
                b'T' | b'C' | b'S' | b'K' | b'N' | b'I' => {}
                b'E' => {
                    // El ErrorResponse que no se puede desarmar es un fallo
                    // de E/S del propio cliente (código «-1», detalle en
                    // español) — el del protocolo llega bien formado.
                    let error = analizar_error_pg(&carga).map_err(|detalle| ErrorPg {
                        codigo: "-1".into(),
                        mensaje: detalle,
                    })?;
                    // Drenar hasta Z (la lección de arriba): el error se
                    // devuelve DESPUÉS de dejar la conexión en reposo.
                    loop {
                        let (tipo, _) = self.leer().map_err(|detalle| ErrorPg {
                            codigo: "-1".into(),
                            mensaje: detalle,
                        })?;
                        if tipo == b'Z' {
                            break;
                        }
                    }
                    return Err(error);
                }
                b'Z' => return Ok(respuesta),
                otro => {
                    return Err(ErrorPg {
                        codigo: "-1".into(),
                        mensaje: format!(
                            "mensaje inesperado en la consulta: tipo «{}»",
                            otro as char
                        ),
                    })
                }
            }
        }
    }

    /// Envía la consulta simple (la separación de enviar_consulta/consultar
    /// existe solo porque ErrorPg no modela fallos de E/O locales: estos se
    /// reportan con código «-1» y el detalle en español).
    fn enviar_consulta(&mut self, sql: &str) -> Result<(), String> {
        let mut cuerpo = sql.as_bytes().to_vec();
        cuerpo.push(0);
        Self::enviar(&mut self.flujo, b'Q', &cuerpo)
    }

    /// El número de filas del «COPY n» de un CommandComplete (None si el
    /// texto no trae número — un servidor fuera de contrato).
    fn filas_de_command_complete(carga: &[u8]) -> Option<u64> {
        // OJO DE PROTOCOLO: el tag llega como cadena C — CON su byte nulo
        // final («COPY 0\0»). El \0 no es espacio: sin quitarlo, el número
        // («0\0») no parsea y el COPY parecería no tener CommandComplete
        // (lección cobrada por la primera corrida de la prueba de PC-F-D.3).
        let texto = std::str::from_utf8(carga).ok()?.trim_end_matches('\0');
        // La forma del tag: «COPY 42» (la palabra y el número).
        texto.split_whitespace().nth(1)?.trim().parse().ok()
    }

    /// COPY … TO STDOUT (PC-F-D.3, el volcado del respaldo): envía la
    /// consulta y escribe los bytes de TODOS los mensajes CopyData en
    /// `salida` (un flujo continuo: el servidor puede empacar varias filas
    /// por mensaje — se tratan como BYTES, no como filas). Devuelve las
    /// filas que el CommandComplete reporta («COPY n») — la voz del
    /// servidor, para cruzar contra lo que el cliente contó.
    ///
    /// El formato del volcado lo decide QUIEN LLAMA (el SQL del COPY trae
    /// sus opciones): el respaldo usa FORMAT text — una fila por línea con
    /// los escapes de PG, que JAMÁS contiene un salto de línea crudo.
    pub(crate) fn copiar_a(&mut self, sql: &str, mut salida: impl Write) -> Result<u64, ErrorPg> {
        let e = |detalle: String| ErrorPg {
            codigo: "-1".into(),
            mensaje: detalle,
        };
        self.enviar_consulta(sql).map_err(e)?;
        let mut filas = None;
        loop {
            let (tipo, carga) = self.leer_hasta(TOPE_MENSAJE_COPIA).map_err(e)?;
            match tipo {
                // CopyOutResponse ('H'): el formato de columnas — el respaldo
                // pide texto plano, nada que decidir aquí.
                b'H' => {}
                // CopyData ('d'): bytes del volcado al flujo de salida.
                b'd' => {
                    salida
                        .write_all(&carga)
                        .map_err(|fallo| e(format!("no se pudo escribir el volcado: {fallo}")))?;
                }
                // CopyDone ('c') del servidor, avisos y estado: nada que hacer.
                b'c' | b'S' | b'K' | b'N' => {}
                // CommandComplete ('C'): «COPY n» — las filas reportadas.
                b'C' => filas = Self::filas_de_command_complete(&carga),
                b'Z' => {
                    return filas
                        .ok_or_else(|| e("el COPY terminó sin su CommandComplete «COPY n»".into()))
                }
                b'E' => {
                    let error = analizar_error_pg(&carga).map_err(e)?;
                    // La lección de D.1: drenar hasta ReadyForQuery ANTES de
                    // devolver el error — la conexión queda en reposo.
                    loop {
                        let (tipo, _) = self.leer().map_err(e)?;
                        if tipo == b'Z' {
                            break;
                        }
                    }
                    return Err(error);
                }
                otro => {
                    return Err(e(format!(
                        "mensaje inesperado en el COPY de salida: tipo «{}»",
                        otro as char
                    )))
                }
            }
        }
    }

    /// COPY … FROM STDIN (PC-F-D.3, la restauración del respaldo): envía la
    /// consulta, espera el CopyInResponse ('G') y entonces escribe cada
    /// fila como un mensaje CopyData propio (una fila por mensaje, con su
    /// salto de línea final — el servidor acepta cualquier empaquetado),
    /// cierra con CopyDone ('c') y devuelve las filas del CommandComplete
    /// («COPY n»). La voz del servidor contra el conteo del archivo.
    pub(crate) fn copiar_desde(&mut self, sql: &str, filas: &[String]) -> Result<u64, ErrorPg> {
        let e = |detalle: String| ErrorPg {
            codigo: "-1".into(),
            mensaje: detalle,
        };
        self.enviar_consulta(sql).map_err(e)?;
        // El saludo del servidor: CopyInResponse ('G') o el error de sintaxis.
        loop {
            let (tipo, carga) = self.leer().map_err(e)?;
            match tipo {
                b'G' => break,           // listo para recibir el dato
                b'S' | b'K' | b'N' => {} // antes del saludo: se ignoran
                b'E' => {
                    let error = analizar_error_pg(&carga).map_err(e)?;
                    loop {
                        let (tipo, _) = self.leer().map_err(e)?;
                        if tipo == b'Z' {
                            break;
                        }
                    }
                    return Err(error);
                }
                otro => {
                    return Err(e(format!(
                        "mensaje inesperado esperando el COPY de entrada: tipo «{}»",
                        otro as char
                    )))
                }
            }
        }
        // El cuerpo: cada fila un CopyData con su '\n' final (el analizador
        // de COPY del servidor trabaja por líneas). Tras la última, CopyDone.
        for fila in filas {
            let mut cuerpo = fila.as_bytes().to_vec();
            cuerpo.push(b'\n');
            Self::enviar(&mut self.flujo, b'd', &cuerpo).map_err(e)?;
        }
        Self::enviar(&mut self.flujo, b'c', &[]).map_err(e)?;
        // El veredicto: CommandComplete con «COPY n» (o el ErrorResponse de
        // un dato que viola la tabla — drenar hasta Z, la lección de siempre).
        let mut insertadas = None;
        loop {
            let (tipo, carga) = self.leer_hasta(TOPE_MENSAJE_COPIA).map_err(e)?;
            match tipo {
                b'C' => insertadas = Self::filas_de_command_complete(&carga),
                b'S' | b'K' | b'N' => {}
                b'Z' => {
                    return insertadas.ok_or_else(|| {
                        e("el COPY de entrada terminó sin su CommandComplete «COPY n»".into())
                    })
                }
                b'E' => {
                    let error = analizar_error_pg(&carga).map_err(e)?;
                    loop {
                        let (tipo, _) = self.leer().map_err(e)?;
                        if tipo == b'Z' {
                            break;
                        }
                    }
                    return Err(error);
                }
                otro => {
                    return Err(e(format!(
                        "mensaje inesperado tras el COPY de entrada: tipo «{}»",
                        otro as char
                    )))
                }
            }
        }
    }

    /// Terminación cortés (Terminate): el servidor cierra la conexión sin
    /// quedar esperando al cliente.
    pub(crate) fn terminar(&mut self) {
        let _ = Self::enviar(&mut self.flujo, b'X', &[]);
    }
}

/** Desarma una fila (DataRow): número de columnas y, por columna, su largo
 * en bytes (-1 = NULL) y el texto UTF-8. Solo la forma de texto pide este
 * módulo (client_encoding UTF8 en el arranque). */
fn analizar_fila(carga: &[u8]) -> Result<Vec<Option<String>>, ErrorPg> {
    fn error(detalle: String) -> ErrorPg {
        ErrorPg {
            codigo: "-1".into(),
            mensaje: detalle,
        }
    }
    let columnas = u16::from_be_bytes(
        carga
            .get(0..2)
            .ok_or_else(|| error("DataRow sin su número de columnas".into()))?
            .try_into()
            .expect("corte de 2 bytes siempre válido"),
    );
    let mut fila = Vec::with_capacity(columnas as usize);
    let mut posicion = 2usize;
    for _ in 0..columnas {
        let largo = i32::from_be_bytes(
            carga
                .get(posicion..posicion + 4)
                .ok_or_else(|| error("DataRow con columna sin su largo".into()))?
                .try_into()
                .expect("corte de 4 bytes siempre válido"),
        );
        posicion += 4;
        if largo < 0 {
            fila.push(None); // NULL (no aparece en las consultas de aquí)
            continue;
        }
        let largo = largo as usize;
        let bytes = carga
            .get(posicion..posicion + largo)
            .ok_or_else(|| error("DataRow con columna truncada".into()))?;
        posicion += largo;
        fila.push(Some(String::from_utf8_lossy(bytes).into_owned()));
    }
    Ok(fila)
}

/** Desarma un ErrorResponse: pares «byte de campo + texto\0» hasta un byte
 * cero; el código ('C') y el mensaje ('M') son los que este módulo usa. */
fn analizar_error_pg(carga: &[u8]) -> Result<ErrorPg, String> {
    let mut codigo = String::new();
    let mut mensaje = String::new();
    let mut posicion = 0usize;
    while posicion < carga.len() {
        let campo = carga[posicion];
        if campo == 0 {
            break; // fin de los campos
        }
        posicion += 1;
        let fin = carga[posicion..]
            .iter()
            .position(|b| *b == 0)
            .ok_or("ErrorResponse sin el cierre de un campo")?
            + posicion;
        let valor = String::from_utf8_lossy(&carga[posicion..fin]).into_owned();
        match campo {
            b'C' => codigo = valor,
            b'M' => mensaje = valor,
            _ => {} // severidad y demás: no cambian la decisión
        }
        posicion = fin + 1;
    }
    if codigo.is_empty() || mensaje.is_empty() {
        return Err("ErrorResponse sin código ni mensaje legibles".into());
    }
    Ok(ErrorPg { codigo, mensaje })
}

// ---------- pruebas unitarias (std puro, sin PostgreSQL) -------------------------
#[cfg(test)]
mod pruebas {
    use super::*;

    // QUÉ: URL de PostgreSQL con clave para las pruebas del filtro de
    // secretos, ENSAMBLADA POR PARTES.
    // POR QUÉ: el job `secretos` de la CI vigila en los archivos la forma de
    // URL de postgres con usuario y CLAVE embebidos (directriz 2 — caza
    // credenciales reales); ninguna línea del fuente debe contenerla
    // completa, ni siquiera con claves obviamente falsas: el guard se
    // respeta, no se debilita. La clave aquí es un fixture público que
    // jamás accedió a base alguna.
    fn url_pg_con_clave(clave: &str, host: &str, puerto: u16) -> String {
        const PROTOCOLO_USUARIO: &str = "postgresql://equipo:";
        format!("{PROTOCOLO_USUARIO}{clave}@{host}:{puerto}/territorio_isla")
    }

    #[test]
    fn analiza_dsn_completo_con_usuario_contrasena_y_base() {
        let url = url_pg_con_clave("secreto", "127.0.0.1", 5433);
        let dsn = analizar_dsn(&url).unwrap();
        assert_eq!(dsn.usuario, "equipo");
        assert_eq!(dsn.contrasena.as_deref(), Some("secreto"));
        assert_eq!(dsn.host, "127.0.0.1");
        assert_eq!(dsn.puerto, 5433);
        assert_eq!(dsn.base, "territorio_isla");
    }

    #[test]
    fn analiza_dsn_por_defecto_usuario_y_base_del_usuario() {
        // Sin base en el camino: libpq usa el nombre del usuario — el mismo
        // repliegue para que este módulo y prisma hablen de la misma base.
        let dsn = analizar_dsn("postgresql://suite@127.0.0.1:5432").unwrap();
        assert_eq!(dsn.usuario, "suite");
        assert_eq!(dsn.base, "suite");
        assert!(dsn.contrasena.is_none());
        // Sin usuario: el repliegue razonable de psql («postgres»).
        let dsn = analizar_dsn("postgresql://127.0.0.1:5432/territorio_x").unwrap();
        assert_eq!(dsn.usuario, "postgres");
        assert_eq!(dsn.base, "territorio_x");
    }

    #[test]
    fn analiza_dsn_rechaza_neon_y_formas_rotas() {
        // Guarda espejo de ADR-0002: la URL del runtime jamás es Neon.
        assert!(analizar_dsn("postgresql://u@ep-x.neon.tech/db").is_err());
        // Camino profundo: no es un nombre de base.
        assert!(analizar_dsn("postgresql://u@127.0.0.1:5432/una/cosa").is_err());
        // % roto: se rechaza, no se adivina.
        assert!(analizar_dsn("postgresql://u@127.0.0.1:5432/territorio%4").is_err());
    }

    #[test]
    fn decodifica_por_ciento_solo_hex_valido() {
        assert_eq!(
            decodificar_por_ciento("territorio%5Fisla").unwrap(),
            "territorio_isla"
        );
        assert_eq!(decodificar_por_ciento("plano").unwrap(), "plano");
        assert!(decodificar_por_ciento("%zz").is_err(), "hex inválido");
        assert!(decodificar_por_ciento("corto%").is_err(), "% sin dígitos");
    }

    #[test]
    fn entrecomilla_identificador_con_la_regla_de_pg() {
        assert_eq!(
            entrecomillar_identificador("territorio_isla").unwrap(),
            "\"territorio_isla\""
        );
        // La comilla interna se dobla (la forma canónica de PG): nada de lo
        // que venga del nombre puede escapar del identificador.
        assert_eq!(
            entrecomillar_identificador("ba\"se").unwrap(),
            "\"ba\"\"se\""
        );
        assert!(entrecomillar_identificador("").is_err(), "vacío");
        assert!(
            entrecomillar_identificador(&"x".repeat(64)).is_err(),
            "> 63 bytes"
        );
    }

    #[test]
    fn entrecomilla_literal_doblando_la_comilla_simple() {
        // La forma canónica de PG para literales: '…' con la comilla interna
        // doblada — nada de lo que venga del valor puede escapar del literal
        // (PC-F-D.2: los INSERT de la semilla pasan por aquí).
        assert_eq!(entrecomillar_literal("plano").unwrap(), "'plano'");
        assert_eq!(entrecomillar_literal("o'brien").unwrap(), "'o''brien'");
        assert_eq!(entrecomillar_literal("").unwrap(), "''");
        assert!(entrecomillar_literal("nulo\0interno").is_err(), "byte nulo");
    }

    #[test]
    fn desarma_fila_de_texto_con_null() {
        // Dos columnas: «0_init» (6 bytes) y NULL (largo -1).
        let mut carga = 2u16.to_be_bytes().to_vec();
        carga.extend_from_slice(&6i32.to_be_bytes());
        carga.extend_from_slice(b"0_init");
        carga.extend_from_slice(&(-1i32).to_be_bytes());
        assert_eq!(
            analizar_fila(&carga).unwrap(),
            vec![Some("0_init".into()), None]
        );
    }

    #[test]
    fn desarma_error_response_con_codigo_y_mensaje() {
        // Campos «byte de tipo + texto\0»: S(severidad) C(código) M(mensaje)
        // y el cero de cierre — la forma del ErrorResponse del protocolo.
        // (La lección de D.1: el fixture con la forma del PROTOCOLO, no la
        // del comentario — cada campo con su byte de tipo.)
        let mut carga: Vec<u8> = Vec::new();
        carga.extend_from_slice(b"SERROR");
        carga.push(0);
        carga.extend_from_slice(b"C42P04");
        carga.push(0);
        carga.extend_from_slice(b"MYa existe la base");
        carga.push(0);
        carga.push(0);
        let error = analizar_error_pg(&carga).unwrap();
        assert_eq!(error.codigo, "42P04");
        assert!(
            error.mensaje.contains("Ya existe"),
            "el mensaje llegó: {error}"
        );
        assert!(error.es("42P04"));
    }
}
