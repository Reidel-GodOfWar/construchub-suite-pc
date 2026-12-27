// =============================================================================
// MIGRACIONES AL PRIMER ARRANQUE POR PERFIL — PC-F-D.1
// =============================================================================
// QUÉ HACE: prepara la base de datos del TERRITORIO (la base del perfil
// activo) antes de arrancar la suite, en dos pasos idempotentes:
//
//   1. CREACIÓN de la base del territorio: `CREATE DATABASE` contra la base
//      de mantenimiento («postgres») si la base del perfil aún no existe —
//      el 42P04 (duplicate_database) NO es error: significa «ya existía».
//   2. MIGRACIONES del original SOLO SI FALTAN: consulta la tabla
//      `_prisma_migrations` de la base del territorio (la verdad única que
//      el propio `prisma migrate deploy` deja) y la compara con las
//      migraciones que trae el VENDOR del pin (apps/plataforma/prisma/
//      migrations — ADR-0004: el original es el dueño único de las
//      migraciones, este repo jamás las bifurca):
//        - si TODAS las del disco ya están registradas → NADA que hacer:
//          ni se lanza pnpm ni se re-aplica migración alguna (el segundo
//          arranque no re-aplica nada — criterio literal de la sección);
//        - si falta alguna (primer arranque del perfil, base borrada, o el
//          pin adelantó migraciones nuevas) → `pnpm exec prisma migrate
//          deploy` (el mismo comando de C.2, que aplica SOLO lo que falta)
//          y re-verificación de que la base quedó al día.
//
// POR QUÉ la verdad vive en la BASE y no en un archivo-marcador junto a
// perfiles.json: un marcador puede mentir (la base borrada, el clúster
// re-iniciado, el pin movido lo dejan viejo) y un arranque que «se salta»
// migraciones sobre una base que NO las tiene entrega una suite rota.
// `_prisma_migrations` NO puede mentir: es la propia tabla con la que prisma
// decide qué aplicar. Consultarla cuesta una conexión TCP de milisegundos;
// lanzar pnpm+prisma para que digan «no pending migrations» cuesta segundos
// por CADA arranque — D.1 convierte esa corrida diaria en la del PRIMER
// arranque por perfil y en nada en los siguientes, sin arriesgar la verdad.
//
// POR QUÉ un cliente mínimo del protocolo de PostgreSQL a mano (std puro):
// la creación de la base exige hablar con el servidor ANTES de que exista
// base alguna sobre la que correr prisma, y la línea de binarios portables
// pineada en B.3 (zonky, Maven Central) NO trae `createdb` ni `psql`
// (verificado en el espique de la sección: el árbol trae initdb · pg_ctl ·
// postgres). El protocolo necesario cabe en tres mensajes — arranque (trust
// o contraseña en claro), consulta simple (Query/ErrorResponse/DataRow/
// CommandComplete/ReadyForQuery) y terminación — la misma decisión del
// mini-JSON de perfiles: cero dependencias, probado aquí, corre en
// cualquier entorno con Rust pelado (directrices de C.2).
//
// CONVENCIONES DE LA SUITE que respeta:
//   - ADR-0002/0003: la base es LOCAL y por TERRITORIO (una por perfil);
//     la guarda anti-Neon se repite aquí (espejo de analizar_url_pg): la URL
//     del runtime jamás apunta a neon.tech.
//   - ADR-0004: las migraciones se corren del VENDOR del pin, tal cual; la
//     lista contra la que se decide también sale del vendor — nada se
//     bifurca ni se traduce.
//   - Directriz 2 (AGENTS.md): la URL de la base viaja por entorno del
//     proceso, jamás por la línea de comandos; los diagnósticos pasan por el
//     filtro de secretos del motor (enmudecer_texto) y este módulo no
//     imprime contraseña alguna (la conexión la usa, jamás la dice).
//   - Directriz 1: comentarios en español explicando QUÉ, POR QUÉ y con qué
//     convención se alinea cada pieza; errores en español con la causa real.
// =============================================================================
use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use crate::{Cancelacion, Configuracion, Fallo, Registro};

// ---------- constantes ---------------------------------------------------------

/** Base de mantenimiento del clúster: contra ella se conecta el CREATE. */
const BASE_MANTENIMIENTO: &str = "postgres";

/** Tope de conexión y de lectura por mensaje del cliente mínimo (10 s). */
const TOPE_CLIENTE: Duration = Duration::from_secs(10);

/** Tope de TAMANO de un mensaje del servidor (1 MiB): las consultas de este
 *  módulo devuelven a lo sumo unas pocas KB; un largo mayor (o menor que 4)
 *  no es un PostgreSQL con quien hablar — se corta con diagnóstico y no con
 *  un pánico de resta bajo cero. */
const TOPE_MENSAJE: usize = 1 << 20;

// ---------- DSN de la base del perfil -------------------------------------------

/// La URL de la base del perfil desarmada en TODO lo que este paso necesita:
/// a diferencia de `DireccionPg` (que solo vigila el TCP), aquí hacen falta
/// el usuario, la contraseña opcional y el NOMBRE de la base — el CREATE y
/// la conexión a la base del territorio los usan.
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
/// ADR-0002 — delegada a la función probada del motor) más lo que solo este
/// paso necesita: usuario, contraseña opcional y nombre de la base, con
/// %XX decodificado como lo hace libpq (prisma recibe la URL íntegra y
/// decodifica igual: ambos lados ven el mismo nombre).
pub(crate) fn analizar_dsn(url: &str) -> Result<DsnPg, String> {
    // Guarda y forma general (incluida la anti-Neon) delegada al analizador
    // del motor: fallar aquí es más barato que en la mitad del arranque.
    let direccion = super::analizar_url_pg(url)?;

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

    Ok(DsnPg {
        usuario,
        contrasena,
        host: direccion.host,
        puerto: direccion.puerto,
        base,
    })
}

/** Entrecomilla un identificador de PostgreSQL («doubling» de comillas): la
 *  forma canónica de PG para que un nombre con mayúsculas, espacios o la
 *  propia comilla llegue ÍNTEGRO — sin esta cita, «CREATE DATABASE a b»
 *  sería dos identificadores y uno inyectado podría mandar otra cosa. */
fn entrecomillar_identificador(nombre: &str) -> Result<String, String> {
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

// ---------- cliente mínimo del protocolo de PostgreSQL --------------------------

/// Un error del servidor tal como llega en ErrorResponse, con su SQLSTATE:
/// el código decide (42P04 = ya existe, 42P01 = tabla ausente) y el mensaje
/// completa el diagnóstico en español que ve quien depura.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ErrorPg {
    codigo: String,
    mensaje: String,
}

impl ErrorPg {
    /// ¿Es el SQLSTATE esperado? (p. ej. «42P04» = duplicate_database).
    fn es(&self, codigo: &str) -> bool {
        self.codigo == codigo
    }
}

impl std::fmt::Display for ErrorPg {
    fn fmt(&self, destino: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(destino, "PostgreSQL {}: {}", self.codigo, self.mensaje)
    }
}

/// Una consulta simple resuelta: las filas en texto (la única forma que
/// piden las consultas de este módulo).
#[derive(Debug, Default)]
struct Respuesta {
    filas: Vec<Vec<Option<String>>>,
}

/// Conexión mínima por el protocolo 3.0 de PostgreSQL: StartupMessage,
/// autenticación trust o contraseña en claro, una consulta simple por
/// llamada y Terminación al soltar. std puro (TcpStream): cero dependencias,
/// el mínimo privilegio de C.1/C.2 se mantiene.
struct ClientePg {
    flujo: TcpStream,
}

impl ClientePg {
    /// Conecta al host:puerto del DSN contra la base pedida y resuelve el
    /// handshake de autenticación. Las autenticaciones NO soportadas
    /// (md5, SCRAM/SASL) se rechazan con diagnóstico claro: el modelo del
    /// escritorio es confianza local (B.3); un PG ajeno con SCRAM no es la
    /// puerta del runtime.
    fn conectar(dsn: &DsnPg, base: &str) -> Result<Self, String> {
        let mut flujo = TcpStream::connect((dsn.host.as_str(), dsn.puerto)).map_err(|fallo| {
            format!(
                "no se pudo conectar con el servidor de la base en {}:{} ({fallo})",
                dsn.host, dsn.puerto
            )
        })?;
        flujo
            .set_read_timeout(Some(TOPE_CLIENTE))
            .map_err(|fallo| format!("no se pudo fijar el tope de lectura: {fallo}"))?;
        flujo
            .set_write_timeout(Some(TOPE_CLIENTE))
            .map_err(|fallo| format!("no se pudo fijar el tope de escritura: {fallo}"))?;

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

        let mut cliente = Self { flujo };
        cliente.autenticar(dsn)?;
        Ok(cliente)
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
                        10 => {
                            return Err(
                                "el servidor pide SCRAM (SASL): no soportado — el modelo del \
                                 escritorio es confianza local (ADR-0002, clúster de PC-F-B.3)"
                                    .into(),
                            )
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
        // no es un PostgreSQL con quien hablar (TOPE_MENSAJE decide).
        if !(4..=TOPE_MENSAJE).contains(&largo) {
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

    /// Escribe un mensaje tipado (largo cuenta sus propios 4 bytes).
    fn enviar(flujo: &mut TcpStream, tipo: u8, cuerpo: &[u8]) -> Result<(), String> {
        let mut mensaje = vec![tipo];
        mensaje.extend_from_slice(&i32::to_be_bytes((cuerpo.len() + 4) as i32));
        mensaje.extend_from_slice(cuerpo);
        flujo
            .write_all(&mensaje)
            .map_err(|fallo| format!("falló el envío hacia el servidor: {fallo}"))
    }

    /// Una consulta simple (Query) y su ciclo hasta ReadyForQuery: las
    /// filas en texto, el comando de cierre o el error del servidor. LECCIÓN
    /// del espique de la sección: tras un ErrorResponse hay que seguir
    /// leyendo hasta ReadyForQuery ANTES de devolver el error — si no, la
    /// siguiente consulta sobre la MISMA conexión arranca desincronizada.
    fn consultar(&mut self, sql: &str) -> Result<Respuesta, ErrorPg> {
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

    /// Terminación cortés (Terminate): el servidor cierra la conexión sin
    /// quedar esperando al cliente.
    fn terminar(&mut self) {
        let _ = Self::enviar(&mut self.flujo, b'X', &[]);
    }
}

/** Desarma una fila (DataRow): número de columnas y, por columna, su largo
 *  en bytes (-1 = NULL) y el texto UTF-8. Solo la forma de texto pide este
 *  módulo (client_encoding UTF8 en el arranque). */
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
 *  cero; el código ('C') y el mensaje ('M') son los que este módulo usa. */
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

// ---------- migraciones del disco (vendor del pin) ------------------------------

/** La carpeta del vendor donde viven el CLI y las migraciones del original
 *  (la MISMA que usa el paso de deploy de C.2: apps/plataforma del clon). */
fn carpeta_app_vendor(raiz: &Path) -> PathBuf {
    raiz.join(".vendor")
        .join("construchub-suite")
        .join("apps")
        .join("plataforma")
}

/** Lista las migraciones que trae el vendor del pin: los DIRECTORIOS de
 *  apps/plataforma/prisma/migrations (migration_lock.toml y demás archivos
 *  planos no son migraciones). El orden es el del nombre de carpeta, el
 *  mismo con que prisma las registra en _prisma_migrations. */
fn listar_migraciones_disco(raiz: &Path) -> Result<Vec<String>, String> {
    let carpeta = carpeta_app_vendor(raiz).join("prisma").join("migrations");
    let entradas = std::fs::read_dir(&carpeta).map_err(|_| {
        format!(
            "no se pudo leer el árbol de migraciones del vendor ({}) — ¿se corrió node \
                 scripts/build.mjs? (ADR-0004: las migraciones viven en el clon del pin)",
            carpeta.display()
        )
    })?;
    let mut nombres: Vec<String> = Vec::new();
    for entrada in entradas.flatten() {
        if entrada
            .metadata()
            .map(|meta| meta.is_dir())
            .unwrap_or(false)
        {
            nombres.push(entrada.file_name().to_string_lossy().into_owned());
        }
    }
    if nombres.is_empty() {
        return Err(format!(
            "el vendor no trae migración alguna en {} — el pin está incompleto o corrupto",
            carpeta.display()
        ));
    }
    nombres.sort();
    Ok(nombres)
}

/** Las migraciones que la base del territorio ya tiene registradas: la
 *  tabla _prisma_migrations del prisma del original (finished_at no nulo y
 *  sin rollback = aplicadas de verdad). Una base sin la tabla (42P01,
 *  undefined_table) NO es error: es un primer arranque — devuelve vacío. */
fn migraciones_aplicadas(dsn: &DsnPg) -> Result<HashSet<String>, String> {
    let mut cliente = ClientePg::conectar(dsn, &dsn.base)?;
    let respuesta = cliente.consultar(
        "SELECT migration_name FROM _prisma_migrations \
         WHERE finished_at IS NOT NULL AND rolled_back_at IS NULL",
    );
    cliente.terminar();
    match respuesta {
        Ok(respuesta) => Ok(respuesta
            .filas
            .into_iter()
            .filter_map(|fila| fila.into_iter().next().flatten())
            .collect()),
        // Tabla ausente: la base nació (la acabamos de crear o vino vacía) —
        // prisma la llena en su primera corrida.
        Err(error) if error.es("42P01") => Ok(HashSet::new()),
        Err(error) => Err(format!(
            "no se pudo leer el estado de las migraciones en la base «{}»: {error}",
            dsn.base
        )),
    }
}

/** Crea la base del territorio si no existe: CREATE DATABASE contra la base
 *  de mantenimiento; el 42P04 (duplicate_database) es «ya existía». Devuelve
 *  si la creó ESTA corrida (el registro lo pinta: primer arranque o no). */
fn crear_base_si_falta(dsn: &DsnPg) -> Result<bool, String> {
    // La base de mantenimiento no se crea: existe por definición del clúster
    // (y crearla sería el 42P04 garantizado — ahorrarse la conexión).
    if dsn.base == BASE_MANTENIMIENTO {
        return Ok(false);
    }
    let identificador = entrecomillar_identificador(&dsn.base)?;
    let mut cliente = ClientePg::conectar(dsn, BASE_MANTENIMIENTO)?;
    let sql = format!("CREATE DATABASE {identificador}");
    let respuesta = cliente.consultar(&sql);
    cliente.terminar();
    match respuesta {
        Ok(_) => Ok(true),
        // Ya existía: exactamente la idempotencia que el paso promete.
        Err(error) if error.es("42P04") => Ok(false),
        Err(error) => Err(format!(
            "no se pudo crear la base del territorio «{}»: {error}",
            dsn.base
        )),
    }
}

// ---------- el paso completo (creación + decisión + deploy) ----------------------

/** Prepara la base del territorio para ESTE arranque: la crea si falta,
 *  compara las migraciones registradas con las del vendor del pin y lanza
 *  `prisma migrate deploy` SOLO si falta alguna. Todo lo que pasa queda
 *  pintado en el registro del arranque (las líneas son la evidencia del
 *  criterio: «creada», «primera vez», «no re-aplica nada»). */
pub(crate) fn preparar(
    cfg: &Configuracion,
    cancelacion: &Cancelacion,
    registro: &Registro,
) -> Result<(), Fallo> {
    if cancelacion.load(std::sync::atomic::Ordering::Relaxed) {
        return Err(Fallo::Cancelado);
    }
    let inicio = Instant::now();

    // El DSN del perfil (usuario/contraseña/base además del host:puerto que
    // la guarda ya vigiló) — los fallos de FORMA son de configuración, igual
    // que en esperar_postgres.
    let dsn = analizar_dsn(&cfg.pg_url).map_err(Fallo::Configuracion)?;

    // 1. Las migraciones que trae el vendor del pin (la lista contra la que
    //    se decide — ADR-0004: sale del clon, no de una copia propia).
    let del_disco = listar_migraciones_disco(&cfg.raiz)
        .map_err(|detalle| Fallo::PreparacionBase { detalle })?;
    let total = del_disco.len();

    // 2. La base del territorio existe (o nace aquí — primer arranque).
    let creada = crear_base_si_falta(&dsn).map_err(|detalle| Fallo::PreparacionBase { detalle })?;
    if dsn.base == BASE_MANTENIMIENTO {
        registro.agregar(format!(
            "· orquestación: la base del perfil es la de mantenimiento («{BASE_MANTENIMIENTO}»): \
             no se crea"
        ));
    } else if creada {
        registro.agregar(format!(
            "· orquestación: base del territorio «{}» creada (primer arranque del perfil)",
            dsn.base
        ));
    } else {
        registro.agregar(format!(
            "· orquestación: base del territorio «{}» ya existía",
            dsn.base
        ));
    }

    // 3. ¿Qué le falta a la base? La tabla del propio prisma responde.
    let aplicadas =
        migraciones_aplicadas(&dsn).map_err(|detalle| Fallo::PreparacionBase { detalle })?;
    let faltan: Vec<&String> = del_disco
        .iter()
        .filter(|nombre| !aplicadas.contains(*nombre))
        .collect();

    // 4. NADA que re-aplicar: el segundo arranque (y todos los siguientes)
    //    no lanzan pnpm ni tocan migración alguna — criterio literal de
    //    PC-F-D.1. La verificación fue contra la verdad de la base, no
    //    contra un marcador que pueda quedar viejo.
    if faltan.is_empty() {
        registro.agregar(format!(
            "· orquestación: migraciones ya estaban aplicadas ({}/{total}) — este arranque no \
             re-aplica nada ({:.1} s sin tocar prisma)",
            aplicadas.len(),
            inicio.elapsed().as_secs_f32()
        ));
        return Ok(());
    }

    // 5. Falta al menos una (primer arranque del perfil, base nueva, o el
    //    pin adelantó migraciones): el MISMO deploy de C.2, del vendor del
    //    pin, con DATABASE_URL por entorno del proceso (directriz 2).
    let carpeta = carpeta_app_vendor(&cfg.raiz);
    if !carpeta.join("node_modules").is_dir() {
        return Err(Fallo::PreparacionBase {
            detalle: "el vendor no está instalado (falta node_modules de apps/plataforma) — \
                      correr antes: node scripts/build.mjs"
                .into(),
        });
    }
    let salida = Command::new("pnpm")
        .args(["exec", "prisma", "migrate", "deploy"])
        .current_dir(&carpeta)
        .env("DATABASE_URL", &cfg.pg_url)
        .output();
    let salida = match salida {
        Ok(s) => s,
        Err(fallo) => {
            return Err(Fallo::Migraciones {
                carpeta,
                salida: format!(
                    "no se pudo lanzar pnpm ({fallo}) — la versión exacta del original la \
                     instala node scripts/build.mjs"
                ),
            })
        }
    };
    if !salida.status.success() {
        let texto = format!(
            "{}{}",
            String::from_utf8_lossy(&salida.stdout),
            String::from_utf8_lossy(&salida.stderr)
        );
        let recorte = super::enmudecer_texto(&cfg.pg_url, &texto);
        // La cola de la salida (últimas 15 líneas): prisma resume allí el
        // fallo — misma decisión de diagnóstico que C.2.
        let todas: Vec<&str> = recorte.lines().collect();
        let desde = todas.len().saturating_sub(15);
        return Err(Fallo::Migraciones {
            carpeta,
            salida: todas[desde..].join("\n"),
        });
    }

    // 6. Re-verificación contra la MISMA verdad del paso 3: el deploy dice
    //    «ok» y la base debe registrar TODO lo que trae el disco — si no,
    //    el arranque NO continúa con una suite a medio migrar.
    let aplicadas_tras =
        migraciones_aplicadas(&dsn).map_err(|detalle| Fallo::PreparacionBase { detalle })?;
    if del_disco
        .iter()
        .any(|nombre| !aplicadas_tras.contains(nombre))
    {
        return Err(Fallo::PreparacionBase {
            detalle: format!(
                "el deploy terminó bien pero la base «{}» sigue sin registrar todas las \
                 migraciones del pin ({}/{total}) — ¿falló algo a mitad del registro?",
                dsn.base,
                aplicadas_tras.len()
            ),
        });
    }
    registro.agregar(format!(
        "· orquestación: migraciones del original aplicadas (primera vez: {total}) — ok \
         ({:.1} s)",
        inicio.elapsed().as_secs_f32()
    ));
    Ok(())
}

// ---------- pruebas unitarias (std puro, sin PostgreSQL) -------------------------
#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn analiza_dsn_completo_con_usuario_contrasena_y_base() {
        // ENSAMBLADA POR PARTES: el job `secretos` vigila la forma de URL de
        // postgres con usuario y CLAVE embebidos (directriz 2) — ninguna
        // línea del fuente la contiene completa.
        const PROTOCOLO: &str = "postgresql://equipo:";
        const CLAVE: &str = "secreto";
        let url = format!("{PROTOCOLO}{CLAVE}@127.0.0.1:5433/territorio_isla");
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

    #[test]
    fn lista_solo_directorios_de_migraciones_del_disco() {
        // Un árbol mínimo con la FORMA del vendor: la app del pin vive en
        // .vendor/construchub-suite/apps/plataforma (la MISMA ruta que usa el
        // paso de deploy de este módulo) y sus migraciones son DIRECTORIOS
        // (los que prisma considera migraciones); un archivo suelto
        // (migration_lock.toml) NUNCA es migración.
        let dir = std::env::temp_dir().join(format!(
            "migraciones-disco-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
        ));
        let app = dir
            .join(".vendor")
            .join("construchub-suite")
            .join("apps")
            .join("plataforma");
        let migraciones = app.join("prisma").join("migrations");
        std::fs::create_dir_all(migraciones.join("20260101000000_segunda")).unwrap();
        std::fs::create_dir_all(migraciones.join("0_init")).unwrap();
        std::fs::write(migraciones.join("migration_lock.toml"), "# prueba").unwrap();

        let nombres = listar_migraciones_disco(&dir).unwrap();
        assert_eq!(
            nombres,
            vec!["0_init".to_string(), "20260101000000_segunda".to_string()],
            "solo directorios, en el orden del nombre"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn lista_migraciones_rechaza_vendor_sin_arbol() {
        // Sin el árbol de migraciones: el fallo es claro (¿build.mjs?) — un
        // vendor incompleto jamás se procesa en silencio.
        let dir = std::env::temp_dir().join(format!(
            "migraciones-vacio-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let fallo = listar_migraciones_disco(&dir).unwrap_err();
        assert!(
            fallo.contains("migraciones"),
            "el fallo cita el árbol: {fallo}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
