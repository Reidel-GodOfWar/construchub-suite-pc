// =============================================================================
// ESQUEMA SYNC — instalación y puertas de consulta (PC-F-E.2)
// =============================================================================
// QUÉ HACE: instala el esquema «sync» del diseño territorial (ADR-0005 y
// docs/planificacion/diseno-sync-territorial.md §5) sobre una base ya
// migrada al linaje del pin: el SQL vive en «sync_esquema.sql» (incluido al
// binario con include_str! — fuente única: el MISMO archivo lo aplica el
// bootstrap del territorio Neon desde scripts/neon-bootstrap.mjs) y este
// módulo lo ejecuta por el cliente mínimo del protocolo (el de D.2/D.3, sin
// dependencias nuevas), escribe la identidad del equipo en sync.estado y
// devuelve un resumen verificable.
//
// POR QUÉ una puerta PÚBLICA de consulta además de instalar: la prueba de
// aceptación de esta sección (tests/sync_esquema.rs) verifica el
// COMPORTAMIENTO de la captura (insertar → capturar, borrar → tombstone,
// eco apagado…) y el motor de PC-F-E.3 necesitará las mismas dos
// primitivas — la disciplina de esta casa es que la página y la prueba
// usan las MISMAS puertas que el motor (sin caminos paralelos).
//
// QUIÉN llama a instalar: hoy la prueba de aceptación; desde PC-F-E.3, el
// arranque del motor (tras migraciones, como D.1 crea la base y D.2
// siembra — la base local es nuestra runtime: el esquema es pegamento
// sobre ELLA, jamás sobre el pin, ADR-0004). El extremo Neon NO pasa por
// aquí: su TLS llega con rustls en PC-F-E.3 y su bootstrap actual corre
// por el prisma del vendor (scripts/neon-bootstrap.mjs) — la guarda
// anti-Neon del analizar_dsn (ADR-0002) sigue protegiendo al runtime.
//
// CONVENCIONES DE LA SUITE que respeta:
//   - Idempotencia real: el SQL es idempotente y la identidad del equipo se
//     escribe con ON CONFLICT DO NOTHING — re-ejecutar la preparación JAMÁS
//     cambia la identidad de una base ya preparada (cambiarla a mitad de
//     vida rompería el desempate LWW y la continuidad de los tombstones).
//   - Directriz 2: la URL llega por parámetro y jamás se registra; los
//     mensajes citan campos y conteos, no credenciales.
//   - std puro: nada nuevo en el grafo de Rust de la orquestación.
// =============================================================================

use crate::protocolo_pg::{analizar_dsn, analizar_dsn_remoto, entrecomillar_literal, ClientePg};

/// El esquema completo, embebido al binario (fuente única con el bootstrap
/// de Neon, que lee el archivo del repo).
pub(crate) const ESQUEMA_SYNC_SQL: &str = include_str!("sync_esquema.sql");

/// La cuenta de tablas del conjunto de captura (PC-F-E.1 §2): 33 de gestión
/// (esquema construchub) + 2 de identidad (auth). Pública porque es la
/// cifra que la prueba y el resumen verifican — el número VIVO sale del
/// catálogo en cada instalación; esta constante es el contrato.
pub const TABLAS_DEL_CONJUNTO: usize = 35;

/// Una fila de consulta como texto (None = NULL) — la forma mínima que el
/// protocolo devuelve; los tipos los sabe quien pregunta.
pub type FilaConsulta = Vec<Option<String>>;

/// El resumen de una instalación — las cifras que la prueba de aceptación
/// y la bitácora comparan contra el diseño.
#[derive(Debug, Clone, PartialEq)]
pub struct InstaladoSync {
    /// Tablas del negocio con disparador de captura (catálogo, no constante).
    pub tablas_capturadas: usize,
    /// Tablas del esquema sync (estado, outbox, tombstones, conflictos,
    /// corridas, adjuntos_pendientes).
    pub objetos_sync: usize,
}

/// Instala el esquema sync y fija la identidad del equipo de la base.
///
/// «equipo_id» es la identidad de ESTA instalación para el desempate LWW
/// (PC-F-E.1 §1): en la base local del perfil es el equipo del registro de
/// perfiles; en la prueba, un id fijo. Si la base ya tiene identidad, la
/// EXISTENTE gana (re-preparar no re-identifica).
pub fn instalar(pg_url: &str, equipo_id: &str) -> Result<InstaladoSync, String> {
    let equipo = equipo_id.trim();
    if equipo.is_empty() {
        return Err("la identidad de equipo no puede quedar vacía".into());
    }
    if !equipo
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(
            "la identidad de equipo solo admite letras, dígitos, guiones y guiones bajos".into(),
        );
    }

    // La guarda del DSN es la de siempre (ADR-0002: el runtime jamás apunta
    // a neon.tech — el extremo Neon se prepara por su propio bootstrap).
    let dsn = analizar_dsn(pg_url)?;
    let mut cliente = ClientePg::conectar(&dsn, &dsn.base)?;

    // Camino rápido (el arranque llama en CADA inicio): si la base ya trae
    // el conjunto completo Y su identidad, el DDL no se toca — dos consultas
    // en vez de ~400 líneas de CREATE OR REPLACE y 35 disparadores.
    {
        let disparadores = contar(
            &mut cliente,
            "SELECT count(*) FROM pg_trigger \
             WHERE tgname = 'sync_captura' AND NOT tgisinternal",
        )?;
        let identidad = cliente
            .consultar("SELECT valor FROM sync.estado WHERE clave = 'equipo_id'")
            .ok()
            .and_then(|r| r.filas.first().cloned())
            .and_then(|fila| fila.first().cloned().flatten())
            .is_some_and(|valor| !valor.trim().is_empty());
        if disparadores == TABLAS_DEL_CONJUNTO && identidad {
            let objetos = contar(
                &mut cliente,
                "SELECT count(*) FROM pg_tables WHERE schemaname = 'sync'",
            )?;
            cliente.terminar();
            return Ok(InstaladoSync {
                tablas_capturadas: disparadores,
                objetos_sync: objetos,
            });
        }
    }

    // 1. El esquema completo como UN lote simple: el protocolo simple de PG
    //    ejecuta la serie entera (es lo que psql hace con un .sql) y el SQL
    //    es idempotente — re-ejecutar no duplica nada.
    cliente
        .consultar(ESQUEMA_SYNC_SQL)
        .map_err(|fallo| fallo.to_string())?;

    // 2. La identidad: ON CONFLICT DO NOTHING — la existente gana SIEMPRE.
    cliente
        .consultar(&format!(
            "INSERT INTO sync.estado (clave, valor) VALUES ('equipo_id', {}) \
             ON CONFLICT (clave) DO NOTHING",
            entrecomillar_literal(equipo)?
        ))
        .map_err(|fallo| fallo.to_string())?;

    // 3. El resumen verificable: lo que el CATÁLOGO dice, no lo que el SQL
    //    cree (la misma disciplina de D.1: la verdad en la base).
    let disparadores = contar(
        &mut cliente,
        "SELECT count(*) FROM pg_trigger \
         WHERE tgname = 'sync_captura' AND NOT tgisinternal",
    )?;
    let objetos = contar(
        &mut cliente,
        "SELECT count(*) FROM pg_tables WHERE schemaname = 'sync'",
    )?;
    cliente.terminar();
    Ok(InstaladoSync {
        tablas_capturadas: disparadores,
        objetos_sync: objetos,
    })
}

/// Consulta arbitraria contra la base del perfil por el protocolo del motor
/// (la puerta que comparten la prueba de aceptación y el motor de E.3).
/// Devuelve las filas como texto (None = NULL); una mutación devuelve cero
/// filas — el veredicto de una escritura se lee con una consulta después.
pub fn consultar(pg_url: &str, sql: &str) -> Result<Vec<FilaConsulta>, String> {
    let dsn = analizar_dsn(pg_url)?;
    let mut cliente = ClientePg::conectar(&dsn, &dsn.base)?;
    let respuesta = cliente.consultar(sql).map_err(|fallo| fallo.to_string())?;
    let filas = respuesta.filas;
    cliente.terminar();
    Ok(filas)
}

/** El primer valor de un count(*) como número (0 si no hay fila). */
fn contar(cliente: &mut ClientePg, sql: &str) -> Result<usize, String> {
    let respuesta = cliente.consultar(sql).map_err(|fallo| fallo.to_string())?;
    respuesta
        .filas
        .first()
        .and_then(|fila| fila.first())
        .and_then(|valor| valor.as_deref())
        .and_then(|texto| texto.parse::<usize>().ok())
        .ok_or_else(|| format!("la consulta de conteo no devolvió un número ({sql})"))
}

/// Consulta contra el EXTREMO REMOTO del territorio (la puerta del sync y de
/// las pruebas operativas: la misma forma que `consultar`, por el DSN SIN
/// guarda anti-Neon y CON TLS cuando la URL lo pide — PC-F-E.3).
pub fn consultar_remota(pg_url: &str, sql: &str) -> Result<Vec<FilaConsulta>, String> {
    let dsn = analizar_dsn_remoto(pg_url)?;
    let mut cliente = ClientePg::conectar(&dsn, &dsn.base)?;
    let respuesta = cliente.consultar(sql).map_err(|fallo| fallo.to_string())?;
    let filas = respuesta.filas;
    cliente.terminar();
    Ok(filas)
}
