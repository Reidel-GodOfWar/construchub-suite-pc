// =============================================================================
// CATÁLOGO PRECONS — el DDL ausente de las migraciones, instalado (PC-F-E.5)
// =============================================================================
// QUÉ HACE: instala las cinco tablas del catálogo precons sobre una base ya
// migrada al linaje del pin. El SQL vive en «catalogo_esquema.sql» (incluido
// al binario con include_str! — fuente única: el MISMO archivo aplica la
// primera carga del operador en el Neon del territorio desde
// scripts/primera-carga.mjs) y este módulo lo ejecuta por el cliente mínimo
// del protocolo, sin dependencias nuevas.
//
// POR QUÉ hace falta un instalador propio: HALLAZGO de PC-F-E.3 — las
// migraciones del pin NO crean las tablas del catálogo (el prisma del
// original las modela, pero su carga vive en la semilla). El canal del
// catálogo del motor las espera VACÍAS hasta la primera carga: el estado
// «sin-base» del contrato @suite/sync es una base con estas tablas y
// VersionBase vacía. Sin el DDL, el primer pull del catálogo no tendría
// dónde aterrizar (jsonb_populate_record necesita la tabla viva).
//
// QUIÉN llama a instalar: el ARRANQUE (paso 2c, justo tras el esquema sync:
// la base del perfil es nuestra runtime — ADR-0004) en cada inicio, con
// camino rápido cuando las tablas ya existen; la prueba de aceptación de
// esta sección (tests/catalogo.rs) por la misma puerta. El extremo Neon NO
// pasa por aquí: su DDL lo aplica la primera carga del operador con el
// MISMO archivo SQL (la guarda anti-Neon del analizar_dsn — ADR-0002 —
// sigue protegiendo al runtime).
//
// LA DATA no es de este módulo: el DDL nace vacío; la carga inicial es la
// corrida del motor en modo «todo desde el epoch» (diseño §5) — el
// operador siembra la semilla en Neon y el primer pull trae el catálogo.
//
// CONVENCIONES DE LA SUITE que respeta:
//   - Idempotencia real: TODO el SQL es CREATE IF NOT EXISTS y el camino
//     rápido ni lo toca — re-arrancar JAMÁS destruye un catálogo cargado
//     (la lección de D.1 aplicada al DDL nuevo).
//   - Directriz 2: la URL llega por parámetro y jamás se registra.
//   - std puro: nada nuevo en el grafo de Rust de la orquestación.
// =============================================================================

use crate::protocolo_pg::{analizar_dsn, ClientePg};

/// El DDL completo, embebido al binario (fuente única con la primera carga
/// del operador, que lee el archivo del repo).
pub(crate) const CATALOGO_ESQUEMA_SQL: &str = include_str!("catalogo_esquema.sql");

/// Las tablas del catálogo (el contrato que la prueba y el resumen
/// verifican; el número VIVO sale del catálogo de la base en cada
/// instalación): las cuatro de la jerarquía + VersionBase.
pub const TABLAS_CATALOGO: usize = 5;

/// El resumen de una instalación — las cifras que el arranque registra y la
/// prueba de aceptación compara contra el diseño.
#[derive(Debug, Clone, PartialEq)]
pub struct InstaladoCatalogo {
    /// Tablas del catálogo presentes tras la instalación (catálogo, no
    /// constante — si el DDL y esta cifra se desencuentran, la prueba
    /// grita antes que el usuario).
    pub tablas: usize,
    /// Cuántas de ellas ya existían antes (5 = camino rápido: el DDL no
    /// corrió; 0 = instalación fresca).
    pub existian: usize,
}

/// Instala las tablas del catálogo precons (vacías) sobre la base del
/// perfil. Idempotente: si las cinco ya existen, el DDL no se toca.
pub fn instalar(pg_url: &str) -> Result<InstaladoCatalogo, String> {
    // La guarda del DSN es la de siempre (ADR-0002: el runtime jamás apunta
    // a neon.tech — el extremo Neon recibe el MISMO SQL por su primera
    // carga, no por aquí).
    let dsn = analizar_dsn(pg_url)?;
    let mut cliente = ClientePg::conectar(&dsn, &dsn.base)?;

    // Camino rápido (el arranque llama en CADA inicio): contar las tablas
    // del catálogo ya presentes; solo si falta alguna corre el DDL.
    let existian = contar_tablas(&mut cliente)?;
    if existian < TABLAS_CATALOGO {
        cliente
            .consultar(CATALOGO_ESQUEMA_SQL)
            .map_err(|fallo| fallo.to_string())?;
    }

    // El resumen verificable: lo que el CATÁLOGO de la base dice, no lo que
    // el SQL cree (la misma disciplina de D.1 y del esquema sync).
    let tablas = contar_tablas(&mut cliente)?;
    cliente.terminar();
    if tablas < TABLAS_CATALOGO {
        return Err(format!(
            "el DDL del catálogo dejó la base incompleta: {tablas} de {TABLAS_CATALOGO} tablas"
        ));
    }
    Ok(InstaladoCatalogo { tablas, existian })
}

/** Cuántas de las cinco tablas del catálogo viven ya en la base (esquema
 * public, nombres camelCase entrecomillados — la forma del pin). */
fn contar_tablas(cliente: &mut ClientePg) -> Result<usize, String> {
    let nombres = ["SobreGrupo", "Grupo", "SubGrupo", "Renglon", "VersionBase"];
    let lista = nombres
        .iter()
        .map(|n| format!("'{n}'"))
        .collect::<Vec<_>>()
        .join(", ");
    let respuesta = cliente
        .consultar(&format!(
            "SELECT count(*) FROM pg_tables \
             WHERE schemaname = 'public' AND tablename IN ({lista})"
        ))
        .map_err(|fallo| fallo.to_string())?;
    respuesta
        .filas
        .first()
        .and_then(|fila| fila.first())
        .and_then(|valor| valor.as_deref())
        .and_then(|texto| texto.parse::<usize>().ok())
        .ok_or_else(|| "la consulta del catálogo no devolvió un número".into())
}
