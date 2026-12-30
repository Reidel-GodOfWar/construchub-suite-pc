// =============================================================================
// MOTOR DE SINCRONIZACIÓN TERRITORIAL — local ↔ el Neon del territorio (PC-F-E.3)
// =============================================================================
// QUÉ HACE: UNA corrida del sync (ADR-0005 y docs/planificacion/
// diseno-sync-territorial.md): los TRES canales del diseño por módulo y el
// canal de adjuntos, cada uno en AMBAS direcciones de la topología
// dual-primaria, con la traza en sync.corridas:
//
//   · GESTIÓN (la pieza nueva de E.1): PUSH de lo pendiente del outbox y
//     los tombstones (por bandera «drenado») y PULL por MARCA DE AGUA de
//     «seq» — el refinamiento multi-réplica de E.3: cada réplica tira de lo
//     que aún no ha visto (los marcadores drenados del extremo son la
//     historia que las demás réplicas del territorio aún no conocen: marcar
//     por bandera dejaría ciego al tercer PC). Fusión LWW por (marca,
//     equipo) con desempate determinista; el PERDEDOR se archiva en
//     sync.conflictos (en el lado que gana) y el pull lo copia al otro para
//     que el usuario lo vea en SU PC (PC-F-E.4: jamás se pierde en silencio).
//   · CONTROLOBRA (cero piezas nuevas — E.1 §4): marca de agua sobre
//     updated_at en ambas direcciones, con la guarda LWW por «rev» del
//     propio pin (la semántica de decisionLWW de @suite/sync, espejada).
//   · CATÁLOGO precons (diff-pull, E.1 §3): la versión local contra la del
//     extremo; si el extremo va por delante, el delta se aplica en orden FK
//     con los borrados por «activo=false» (el catálogo es de solo lectura
//     territorial: sin conflictos por construcción).
//   · ADJUNTOS (E.1 §6): la cola de réplica — escaneo de URLs locales del
//     conjunto, y SOLO si el perfil trae credenciales Cloudinary, subida
//     firmada (SHA-1, el algoritmo que ESA API exige) y reescritura de la
//     URL como escritura NORMAL (captura activa: la reescritura viaja por
//     el canal de gestión hacia todo el territorio).
//
// POR QUÉ transacción por lote: la corrida aplica por lotes acotados y CADA
// lote es UNA transacción implícita del protocolo simple (el script entero
// en un Query: o entra todo o no entra nada) — la red caída a mitad deja
// las marcas donde estaban y el reintento reevalúa cada fila (la
// idempotencia es de la comparación LWW, no de banderas).
//
// CONVENCIONES DE LA SUITE que respeta:
//   - Directriz 2: las URLs llegan por ConfigSync y JAMÁS se registran; los
//     mensajes citan tablas, conteos y códigos de estado — no credenciales.
//   - ADR-0002: la base LOCAL va por analizar_dsn (guarda anti-Neon); el
//     EXTREMO REMOTO por analizar_dsn_remoto — el único destino remoto
//     legítimo del crate (ADR-0003/0005), con TLS cuando la URL lo pide.
//   - El eco del pull: las escrituras del MOTOR van con «SET LOCAL
//     sync.captura='off'» (E.1 §9 — sin bucle); la reescritura de adjuntos
//     va CON captura (debe propagar).
//   - @suite/sync espejado (tabla de trazabilidad del diseño §10): el lote
//     acotado (200), el tope de intentos (5), el orden FK (Kahn del
//     respaldo D.3) y la decisión LWW fila a fila.
// =============================================================================

use std::collections::HashMap;
use std::path::PathBuf;

use crate::perfiles::CredencialesNube;
use crate::protocolo_pg::{
    analizar_dsn, analizar_dsn_remoto, entrecomillar_identificador, entrecomillar_literal,
    ClientePg,
};

/** Lote por dirección y canal (el 200 de @suite/sync, LIMITE_LOTE). */
const LOTE: usize = 200;

/** Tope de intentos de subida de un adjunto (el 5 de @suite/sync,
 *  MAX_INTENTOS — agotado, queda visible con su error para la UI de E.4). */
const TOPE_INTENTOS: i32 = 5;

/** Los tres canales más adjuntos — lo que una corrida toca. */
const DIRECCIONES: &str = "gestion|controlobra|catalogo|adjuntos";

/** Las tablas del catálogo precons en orden de jerarquía (padres primero —
 *  la FK de catálogo es codigo→codigo: los borrados van hijos primero y los
 *  upserts padres primero, igual que el diff del pin aplica). */
const CATALOGO_PADRES: &[(&str, &str)] = &[
    ("SobreGrupo", "codigo"),
    ("Grupo", "codigo"),
    ("SubGrupo", "codigo"),
    ("Renglon", "codigo"),
];

/** Jerarquía FK de controlobra — el FK_RANK de @suite/sync (orden.ts del
 *  pin), tal cual: la tabla de trazabilidad del diseño §10 lo cita. */
const CO_RANK: &[(&str, u32)] = &[
    ("obras", 0),
    ("config_items", 0),
    ("partidas", 1),
    ("suplementos", 1),
    ("conceptos_normativa", 1),
    ("certificaciones", 2),
    ("lineas_cert", 3),
];

/** Las columnas de URL de adjuntos del conjunto (el canal de adjuntos las
 *  escanea): fotos, adjuntos de documentos y las piezas del expediente que
 *  el pin guarda con URL de la nube (los 6 formularios de E.1 §6). */
const COLUMNAS_URL: &[(&str, &str)] = &[
    ("construchub.\"FotoObra\"", "url"),
    ("construchub.\"AdjuntoDocumento\"", "url"),
    ("construchub.\"DocumentoExpediente\"", "url"),
    ("construchub.\"SolicitudOferta\"", "docUrl"),
    ("construchub.\"RepresentanteDesignado\"", "docUrl"),
    ("construchub.\"AnotacionLibroObra\"", "adjuntoUrl"),
];

// ---------- configuración y resultados -----------------------------------------

/// La configuración de UNA corrida: las dos réplicas del territorio y las
/// piezas del perfil que el canal de adjuntos necesita. Las URLs viven en
/// el perfil local del usuario (directriz 2) — aquí solo transitan.
#[derive(Debug, Clone)]
pub struct ConfigSync {
    /// La base LOCAL del perfil activo (guarda anti-Neon de ADR-0002).
    pub pg_url_local: String,
    /// El endpoint del territorio Neon (analizar_dsn_remoto: TLS si la URL
    /// lo pide — Neon exige sslmode=require).
    pub pg_url_remota: String,
    /// El almacén local de adjuntos del territorio (la carpeta que el
    /// sidecar fija por perfil — PC-F-D.4): de aquí salen los binarios.
    pub dir_adjuntos: Option<PathBuf>,
    /// Credenciales Cloudinary del perfil (None = canal desconectado: el
    /// territorio es 100 % local y las filas sincronizan igual).
    pub cloudinary: Option<CredencialesNube>,
}

/// El conteo de un canal (la forma del «conteos» de sync.corridas).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ConteoCanal {
    pub enviadas: u64,
    pub aplicadas: u64,
    pub omitidas: u64,
    pub conflictos: u64,
}

/// El resultado del ciclo del catálogo (los estados de @suite/sync,
/// espejados: «sin-base», «al-dia», «actualizada» — «sin-conexion» e
/// «invalida» aquí son el error de la corrida completa).
#[derive(Debug, Clone, PartialEq)]
pub enum ResultadoCatalogo {
    SinBase,
    AlDia { servidor: i64 },
    Actualizada { version_base: i64, novedades: u64 },
}

/// El conteo del canal de adjuntos.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ConteoAdjuntos {
    pub pendientes: u64,
    pub subidas: u64,
    pub errores: u64,
}

/// El resumen de una corrida — lo que sync.corridas guarda y la UI de E.4
/// pintará.
#[derive(Debug, Clone, Default)]
pub struct ResumenCorrida {
    pub gestion: ConteoCanal,
    pub gestion_tombstones: u64,
    pub controlobra: ConteoCanal,
    pub catalogo: Option<ResultadoCatalogo>,
    pub adjuntos: ConteoAdjuntos,
}

// ---------- la corrida ----------------------------------------------------------

/** Ejecuta UNA corrida completa del sync territorial. Los errores dejan la
 *  corrida registrada con su diagnóstico (sync.corridas.error) y devuelven
 *  Err: la red caída NO es un estado del canal aquí — es el fallo de la
 *  corrida, y las marcas quedan donde estaban para el reintento. */
pub fn sincronizar(cfg: &ConfigSync) -> Result<ResumenCorrida, String> {
    // Las dos réplicas: la local por la puerta con guarda (jamás Neon —
    // ADR-0002), la remota por la del sync (con TLS de la URL).
    let dsn_local = analizar_dsn(&cfg.pg_url_local)?;
    let dsn_remota = analizar_dsn_remoto(&cfg.pg_url_remota)?;
    let mut local = ClientePg::conectar(&dsn_local, &dsn_local.base)?;
    local
        .consultar("SET TimeZone = 'UTC'")
        .map_err(|fallo| fallo.to_string())?;

    // La corrida queda registrada ANTES de tocar el extremo remoto (la
    // traza auditable incluye las corridas que ni conectaron: la red caída
    // ES un resultado de la corrida, no su ausencia).
    let id_corrida = abrir_corrida(&mut local)?;
    let mut remota = match ClientePg::conectar(&dsn_remota, &dsn_remota.base) {
        Ok(remota) => remota,
        Err(fallo) => {
            let _ = cerrar_corrida(
                &mut local,
                id_corrida,
                &ResumenCorrida::default(),
                Some(&fallo),
            );
            return Err(fallo);
        }
    };
    // Zona horaria uniforme: las marcas de agua comparan texto de
    // timestamptz — en UTC en ambas réplicas, la comparación es exacta.
    remota
        .consultar("SET TimeZone = 'UTC'")
        .map_err(|fallo| fallo.to_string())?;
    let cierre = correr_canales(cfg, &mut local, &mut remota);
    match cierre {
        Ok(resumen) => {
            cerrar_corrida(&mut local, id_corrida, &resumen, None)?;
            Ok(resumen)
        }
        Err(error) => {
            let _ = cerrar_corrida(
                &mut local,
                id_corrida,
                &ResumenCorrida::default(),
                Some(&error),
            );
            Err(error)
        }
    }
}

/** Abre la fila de la corrida en la base local (la traza vive donde el
 *  usuario la consulta). */
fn abrir_corrida(local: &mut ClientePg) -> Result<String, String> {
    let respuesta = local
        .consultar(&format!(
            "INSERT INTO sync.corridas (direcciones, conteos) \
             VALUES ('{DIRECCIONES}', '{{}}') RETURNING id::text"
        ))
        .map_err(|fallo| format!("no se pudo registrar la corrida: {fallo}"))?;
    respuesta
        .filas
        .first()
        .and_then(|fila| fila.first().cloned().flatten())
        .ok_or_else(|| "la corrida no devolvió su id".into())
}

/** Cierra la fila de la corrida con los conteos (o el error). */
fn cerrar_corrida(
    local: &mut ClientePg,
    id: String,
    resumen: &ResumenCorrida,
    error: Option<&str>,
) -> Result<(), String> {
    let conteos = conteos_a_json(resumen);
    local
        .consultar(&format!(
            "UPDATE sync.corridas SET fin_en = now(), conteos = '{}', error = {} WHERE id = {}",
            escapar_json(&conteos),
            error
                .map(|texto| entrecomillar_literal(texto).unwrap_or_else(|_| "''".into()))
                .unwrap_or_else(|| "NULL".into()),
            id
        ))
        .map_err(|fallo| format!("no se pudo cerrar la corrida: {fallo}"))?;
    Ok(())
}

/** El «conteos» como JSONB chato (la forma que la UI de E.4 leerá). */
fn conteos_a_json(resumen: &ResumenCorrida) -> String {
    let g = &resumen.gestion;
    let co = &resumen.controlobra;
    let ad = &resumen.adjuntos;
    let catalogo = match &resumen.catalogo {
        Some(ResultadoCatalogo::SinBase) => "\"sin-base\"".to_string(),
        Some(ResultadoCatalogo::AlDia { servidor }) => {
            format!("{{\"al-dia\":{servidor}}}")
        }
        Some(ResultadoCatalogo::Actualizada {
            version_base,
            novedades,
        }) => format!("{{\"actualizada\":{version_base},\"novedades\":{novedades}}}"),
        None => "null".to_string(),
    };
    format!(
        "{{\"gestion\":{{\"enviadas\":{},\"aplicadas\":{},\"omitidas\":{},\"conflictos\":{},\"tombstones\":{}}},\
          \"controlobra\":{{\"enviadas\":{},\"aplicadas\":{},\"omitidas\":{}}},\
          \"catalogo\":{catalogo},\
          \"adjuntos\":{{\"pendientes\":{},\"subidas\":{},\"errores\":{}}}}}",
        g.enviadas, g.aplicadas, g.omitidas, g.conflictos, resumen.gestion_tombstones,
        co.enviadas, co.aplicadas, co.omitidas,
        ad.pendientes, ad.subidas, ad.errores
    )
}

/** Escapa el JSON para ir DENTRO de un literal SQL (el conteos es chato y
 *  sin comillas simples: el escape es defensivo, la forma lo garantiza). */
fn escapar_json(texto: &str) -> String {
    texto.replace('\'', "''")
}

/** Los canales, en el orden del diseño (§9: el adjuntos al final — su
 *  reescritura de URL queda pendiente para la PRÓXIMA corrida, cuando ya
 *  llegó el dato de base que la referencia). */
fn correr_canales(
    cfg: &ConfigSync,
    local: &mut ClientePg,
    remota: &mut ClientePg,
) -> Result<ResumenCorrida, String> {
    let mut resumen = ResumenCorrida::default();

    // GESTIÓN: push de lo pendiente y pull por marca de agua (arriba el
    // porqué del par bandera/marca en la cabecera del módulo).
    let (push_g, push_t) = empujar_gestion(local, remota)?;
    let (pull_g, pull_t) = tirar_gestion(remota, local)?;
    resumen.gestion.enviadas = push_g.enviadas + pull_g.enviadas;
    resumen.gestion.aplicadas = push_g.aplicadas + pull_g.aplicadas;
    resumen.gestion.omitidas = push_g.omitidas + pull_g.omitidas;
    resumen.gestion.conflictos = push_g.conflictos + pull_g.conflictos;
    resumen.gestion_tombstones = push_t + pull_t;

    // CONTROLOBRA: marca de agua en ambas direcciones con la guarda por rev.
    resumen.controlobra = sincronizar_controlobra(local, remota)?;

    // CATÁLOGO: diff-pull del extremo (solo lectura territorial).
    resumen.catalogo = Some(sincronizar_catalogo(local, remota)?);

    // ADJUNTOS: la cola de réplica (el canal se desconecta sin credenciales).
    resumen.adjuntos = sincronizar_adjuntos(cfg, local)?;

    // Compactación del outbox LOCAL (el extremo NUNCA se compacta: sus
    // marcadores drenados son la historia que las demás réplicas del
    // territorio aún no han tirado — el fan-out del diseño).
    compactar_outbox_local(local)?;
    Ok(resumen)
}

// ---------- gestión: las filas en movimiento ------------------------------------

/** Un movimiento del canal gestión: la fila completa (o su borrado), con la
 *  marca ORIGINAL del escritor (la comparación LWW usa la marca de la
 *  ESCRITURA, no la hora en que el dato aterrizó — E.1 §5). */
#[derive(Clone)]
struct Movimiento {
    tabla: String,
    id_fila: String,
    /// La fila COMPLETA como JSONB texto (None = es un borrado).
    datos: Option<String>,
    /// La marca original en texto PG («2026-…+00») — viaja al destino tal cual.
    marca_texto: String,
    /// La marca en micros desde el epoch: la clave de comparación LWW.
    marca_epoca: i128,
    equipo: String,
    /// El seq EN EL ORIGEN (drenar el push / nada en el pull).
    seq: i64,
}

/** Un tombstone en movimiento (el borrado como pieza de primera clase). */
#[derive(Clone)]
struct MovimientoTumba {
    tabla: String,
    id_fila: String,
    borrado_texto: String,
    borrado_epoca: i128,
    equipo: String,
    seq: i64,
}

/** La versión de una fila en un extremo: su marca y equipo (la fila más
 *  nueva que ese extremo conoce — el marcador drenado o el pendiente). */
struct VersionFila {
    epoca: i128,
    equipo: String,
    datos: String,
}

/** Lee los pendientes del outbox de UN extremo (el lote más viejo primero). */
fn leer_pendientes(
    cliente: &mut ClientePg,
    desde_seq: Option<i64>,
) -> Result<Vec<Movimiento>, String> {
    let sql = match desde_seq {
        // PULL: por marca de agua (TODO lo posterior — drenado o no).
        Some(marca) => format!(
            "SELECT seq, tabla, id_fila, datos::text, marca::text, \
             (extract(epoch from marca)*1000000)::bigint::text, equipo \
             FROM sync.outbox WHERE seq > {} ORDER BY seq LIMIT {LOTE}",
            marca
        ),
        // PUSH: solo lo NO drenado.
        None => format!(
            "SELECT seq, tabla, id_fila, datos::text, marca::text, \
             (extract(epoch from marca)*1000000)::bigint::text, equipo \
             FROM sync.outbox WHERE NOT drenado ORDER BY seq LIMIT {LOTE}"
        ),
    };
    let respuesta = cliente
        .consultar(&sql)
        .map_err(|fallo| format!("no se pudo leer el outbox pendiente: {fallo}"))?;
    Ok(respuesta
        .filas
        .into_iter()
        .filter_map(|fila| {
            let celda = |n: usize| fila.get(n).cloned().flatten();
            Some(Movimiento {
                seq: celda(0)?.parse().ok()?,
                tabla: celda(1)?,
                id_fila: celda(2)?,
                // El JSONB viaja tal cual (None aquí no existe: la columna
                // es NOT NULL — el Option es del tipo del movimiento).
                datos: celda(3),
                marca_texto: celda(4)?,
                marca_epoca: celda(5)?.parse().ok()?,
                equipo: celda(6)?,
            })
        })
        .collect())
}

/** Lee los tombstones pendientes de un extremo (drenado=false para el push;
 *  por marca de agua para el pull). */
fn leer_tumbas(
    cliente: &mut ClientePg,
    desde_seq: Option<i64>,
) -> Result<Vec<MovimientoTumba>, String> {
    let sql = match desde_seq {
        Some(marca) => format!(
            "SELECT tabla, id_fila, borrado_en::text, \
             (extract(epoch from borrado_en)*1000000)::bigint::text, equipo, seq \
             FROM sync.tombstones WHERE seq > {} ORDER BY seq LIMIT {LOTE}",
            marca
        ),
        None => format!(
            "SELECT tabla, id_fila, borrado_en::text, \
             (extract(epoch from borrado_en)*1000000)::bigint::text, equipo, seq \
             FROM sync.tombstones WHERE NOT drenado ORDER BY seq LIMIT {LOTE}"
        ),
    };
    let respuesta = cliente
        .consultar(&sql)
        .map_err(|fallo| format!("no se pudo leer los tombstones pendientes: {fallo}"))?;
    Ok(respuesta
        .filas
        .into_iter()
        .filter_map(|fila| {
            let celda = |n: usize| fila.get(n).cloned().flatten();
            Some(MovimientoTumba {
                tabla: celda(0)?,
                id_fila: celda(1)?,
                borrado_texto: celda(2)?,
                borrado_epoca: celda(3)?.parse().ok()?,
                equipo: celda(4)?,
                seq: celda(5)?.parse().ok()?,
            })
        })
        .collect())
}

/** Las versiones actuales de un lote de filas en el destino (UNA consulta
 *  con VALUES: la fila más nueva por (tabla, id_fila) — el marcador drenado
 *  o el pendiente, la que sea más reciente). */
fn versiones_en(
    destino: &mut ClientePg,
    filas: &[(String, String)],
) -> Result<HashMap<(String, String), VersionFila>, String> {
    if filas.is_empty() {
        return Ok(HashMap::new());
    }
    let mut valores: Vec<String> = Vec::with_capacity(filas.len());
    for (tabla, id) in filas {
        valores.push(format!(
            "({}, {})",
            entrecomillar_literal(tabla)?,
            entrecomillar_literal(id)?
        ));
    }
    let sql = format!(
        "SELECT DISTINCT ON (v.tabla, v.id_fila) v.tabla, v.id_fila, \
         (extract(epoch from o.marca)*1000000)::bigint::text, o.equipo, o.datos::text \
         FROM (VALUES {}) AS v(tabla, id_fila) \
         LEFT JOIN sync.outbox o ON o.tabla = v.tabla AND o.id_fila = v.id_fila \
         ORDER BY v.tabla, v.id_fila, o.seq DESC NULLS LAST",
        valores.join(", ")
    );
    let respuesta = destino
        .consultar(&sql)
        .map_err(|fallo| format!("no se pudieron leer las versiones del lote: {fallo}"))?;
    let mut mapa = HashMap::new();
    for fila in respuesta.filas {
        let celda = |n: usize| fila.get(n).cloned().flatten();
        let (Some(tabla), Some(id), Some(epoca), Some(equipo), Some(datos)) =
            (celda(0), celda(1), celda(2), celda(3), celda(4))
        else {
            continue; // LEFT JOIN sin fila: sin versión conocida.
        };
        mapa.insert(
            (tabla, id),
            VersionFila {
                epoca: epoca.parse().unwrap_or(0),
                equipo,
                datos,
            },
        );
    }
    Ok(mapa)
}

/** Los tombstones de un lote de filas en el destino (UNA consulta VALUES). */
fn tumbas_en(
    destino: &mut ClientePg,
    filas: &[(String, String)],
) -> Result<HashMap<(String, String), i128>, String> {
    if filas.is_empty() {
        return Ok(HashMap::new());
    }
    let mut valores: Vec<String> = Vec::with_capacity(filas.len());
    for (tabla, id) in filas {
        valores.push(format!(
            "({}, {})",
            entrecomillar_literal(tabla)?,
            entrecomillar_literal(id)?
        ));
    }
    let sql = format!(
        "SELECT v.tabla, v.id_fila, (extract(epoch from t.borrado_en)*1000000)::bigint::text \
         FROM (VALUES {}) AS v(tabla, id_fila) \
         JOIN sync.tombstones t ON t.tabla = v.tabla AND t.id_fila = v.id_fila",
        valores.join(", ")
    );
    let respuesta = destino
        .consultar(&sql)
        .map_err(|fallo| format!("no se pudieron leer los tombstones del lote: {fallo}"))?;
    let mut mapa = HashMap::new();
    for fila in respuesta.filas {
        let celda = |n: usize| fila.get(n).cloned().flatten();
        if let (Some(tabla), Some(id), Some(epoca)) = (celda(0), celda(1), celda(2)) {
            mapa.insert((tabla, id), epoca.parse().unwrap_or(0));
        }
    }
    Ok(mapa)
}

/** ¿La fila de NEGOCIO existe en el destino? (el camino RARO: una fila sin
 *  versión conocida — dato precargado por E.5 o compactado: el diseño manda
 *  archivar el conflicto en vez de sobrescribir a ciegas). Devuelve la fila
 *  actual como JSONB si existe. */
fn fila_actual(destino: &mut ClientePg, tabla: &str, id: &str) -> Result<Option<String>, String> {
    let sql = format!(
        "SELECT to_jsonb(t)::text FROM {tabla} t WHERE t.id = {}",
        entrecomillar_literal(id)?
    );
    let respuesta = destino
        .consultar(&sql)
        .map_err(|fallo| format!("no se pudo consultar la fila actual: {fallo}"))?;
    Ok(respuesta
        .filas
        .first()
        .and_then(|fila| fila.first().cloned().flatten()))
}

/** Las columnas de una tabla del destino (information_schema, en orden
 *  físico): la lista para el INSERT explícito del upsert por
 *  jsonb_populate_record. */
fn columnas_de(
    destino: &mut ClientePg,
    cache: &mut HashMap<String, Vec<String>>,
    tabla_calificada: &str,
) -> Result<Vec<String>, String> {
    if let Some(columnas) = cache.get(tabla_calificada) {
        return Ok(columnas.clone());
    }
    let (esquema, nombre) = desarmar_tabla(tabla_calificada)?;
    let sql = format!(
        "SELECT column_name FROM information_schema.columns \
         WHERE table_schema = {} AND table_name = {} ORDER BY ordinal_position",
        entrecomillar_literal(&esquema)?,
        entrecomillar_literal(&nombre)?
    );
    let respuesta = destino.consultar(&sql).map_err(|fallo| {
        format!("no se pudieron leer las columnas de {tabla_calificada}: {fallo}")
    })?;
    let columnas: Vec<String> = respuesta
        .filas
        .into_iter()
        .filter_map(|fila| fila.first().cloned().flatten())
        .collect();
    if columnas.is_empty() {
        return Err(format!(
            "la tabla {tabla_calificada} no existe en el destino"
        ));
    }
    cache.insert(tabla_calificada.to_string(), columnas.clone());
    Ok(columnas)
}

/** 'construchub."Obra"' → ("construchub", "Obra"): el esquema antes del
 *  punto y el nombre sin sus comillas (la forma de information_schema). */
fn desarmar_tabla(calificada: &str) -> Result<(String, String), String> {
    let (esquema, nombre) = calificada
        .split_once('.')
        .ok_or_else(|| format!("tabla sin esquema en el outbox: «{calificada}»"))?;
    let nombre = nombre
        .strip_prefix('"')
        .and_then(|n| n.strip_suffix('"'))
        .unwrap_or(nombre);
    Ok((esquema.to_string(), nombre.to_string()))
}

/** El orden de aplicación de las tablas de un lote (Kahn del respaldo D.3
 *  sobre el catálogo del DESTINO): los upserts van padres primero; los
 *  deletes, al revés (hijos primero — que ningún borrado deje huérfanos ni
 *  ningún upsert llegue sin su padre: ordenarOps de @suite/sync). */
fn orden_de_tablas(destino: &mut ClientePg, tablas: &[String]) -> Result<Vec<String>, String> {
    if tablas.len() < 2 {
        return Ok(tablas.to_vec());
    }
    let todas = crate::respaldo::tablas_de_la_base(destino)?;
    let fks = crate::respaldo::fks_de_la_base(destino)?;
    let orden = crate::respaldo::orden_topologico(&todas, &fks)?;
    // El orden global filtra el lote: las tablas del lote en su lugar del
    // orden topológico (las que no estén en el catálogo van al final — no
    // debería pasar: el outbox solo escribe tablas del conjunto).
    let mut resultado: Vec<String> = Vec::with_capacity(tablas.len());
    for (esquema, nombre) in orden {
        let calificada = format!("{esquema}.\"{nombre}\"");
        if tablas.contains(&calificada) && !resultado.contains(&calificada) {
            resultado.push(calificada);
        }
    }
    for tabla in tablas {
        if !resultado.contains(tabla) {
            resultado.push(tabla.clone());
        }
    }
    Ok(resultado)
}

// ---------- gestión: push --------------------------------------------------------

/** Empuja lo pendiente del origen al destino (lote a lote, transacción por
 *  lote). Devuelve el conteo del canal y los tombstones aplicados. */
fn empujar_gestion(
    origen: &mut ClientePg,
    destino: &mut ClientePg,
) -> Result<(ConteoCanal, u64), String> {
    let mut conteo = ConteoCanal::default();
    let mut tumbas_total: u64 = 0;
    let mut columnas: HashMap<String, Vec<String>> = HashMap::new();
    loop {
        let filas = leer_pendientes(origen, None)?;
        let tumbas = leer_tumbas(origen, None)?;
        if filas.is_empty() && tumbas.is_empty() {
            break;
        }
        conteo.enviadas += filas.len() as u64 + tumbas.len() as u64;
        let lote = aplicar_lote_gestion(destino, &filas, &tumbas, &mut columnas)?;
        conteo.aplicadas += lote.aplicadas;
        conteo.omitidas += lote.omitidas;
        conteo.conflictos += lote.conflictos;
        tumbas_total += lote.tumbas;
        // Drenar lo empujado en el origen (seq <= máximo visto: las
        // escrituras nuevas de la suite llevan seq MAYOR — la secuencia es
        // monotónica, nada de lo nuevo queda marcado por accidente).
        if let Some(maximo) = filas.iter().map(|f| f.seq).max() {
            origen
                .consultar(&format!(
                    "UPDATE sync.outbox SET drenado = true WHERE NOT drenado AND seq <= {maximo}"
                ))
                .map_err(|fallo| format!("no se pudo drenar el lote empujado: {fallo}"))?;
        }
        if let Some(maximo) = tumbas.iter().map(|t| t.seq).max() {
            origen
                .consultar(&format!(
                    "UPDATE sync.tombstones SET drenado = true WHERE NOT drenado AND seq <= {maximo}"
                ))
                .map_err(|fallo| format!("no se pudieron drenar los tombstones: {fallo}"))?;
        }
    }
    Ok((conteo, tumbas_total))
}

// ---------- gestión: pull --------------------------------------------------------

/** Trae del origen lo posterior a las marcas de agua del RECEPTOR (las
 *  marcas viven donde tiran: cada réplica recuerda hasta dónde ha leído del
 *  extremo — el refinamiento multi-réplica). */
fn tirar_gestion(
    origen: &mut ClientePg,
    destino: &mut ClientePg,
) -> Result<(ConteoCanal, u64), String> {
    let mut conteo = ConteoCanal::default();
    let mut tumbas_total: u64 = 0;
    let mut columnas: HashMap<String, Vec<String>> = HashMap::new();
    loop {
        let marca_filas = marca_de_agua(destino, "pull_outbox_seq")?;
        let marca_tumbas = marca_de_agua(destino, "pull_tombstones_seq")?;
        let filas = leer_pendientes(origen, Some(marca_filas))?;
        let tumbas = leer_tumbas(origen, Some(marca_tumbas))?;
        if filas.is_empty() && tumbas.is_empty() {
            break;
        }
        conteo.enviadas += filas.len() as u64 + tumbas.len() as u64;
        let lote = aplicar_lote_gestion(destino, &filas, &tumbas, &mut columnas)?;
        conteo.aplicadas += lote.aplicadas;
        conteo.omitidas += lote.omitidas;
        conteo.conflictos += lote.conflictos;
        tumbas_total += lote.tumbas;
        // Las marcas de agua avanzan a lo VISTO (aunque alguna fila haya
        // quedado omitida o en conflicto: ya se evaluó — re-leerla sería
        // eterno; su estado vive en el archivo de conflictos).
        if let Some(maximo) = filas.iter().map(|f| f.seq).max() {
            fijar_estado(destino, "pull_outbox_seq", &maximo.to_string())?;
        }
        if let Some(maximo) = tumbas.iter().map(|t| t.seq).max() {
            fijar_estado(destino, "pull_tombstones_seq", &maximo.to_string())?;
        }
    }
    // Copiar los conflictos SIN resolver del origen: el usuario los decide
    // en SU PC (E.4) — el uuid los hace idempotentes.
    copiar_conflictos(origen, destino)?;
    Ok((conteo, tumbas_total))
}

/** La marca de agua NUMÉRICA de una clave (0 si no existe: primera corrida)
 *  — la de los «seq» del canal gestión. */
fn marca_de_agua(cliente: &mut ClientePg, clave: &str) -> Result<i64, String> {
    Ok(estado_de(cliente, clave)?
        .and_then(|texto| texto.parse().ok())
        .unwrap_or(0))
}

/** El valor textual de una clave de sync.estado (None si no existe). */
fn estado_de(cliente: &mut ClientePg, clave: &str) -> Result<Option<String>, String> {
    let respuesta = cliente
        .consultar(&format!(
            "SELECT valor FROM sync.estado WHERE clave = {}",
            entrecomillar_literal(clave)?
        ))
        .map_err(|fallo| format!("no se pudo leer la marca de agua: {fallo}"))?;
    Ok(respuesta
        .filas
        .first()
        .and_then(|fila| fila.first().cloned().flatten()))
}

/** La marca de agua de TIMESTAMPTZ de una clave («-infinity» si no existe:
 *  la primera corrida de controlobra barre desde el principio — la guarda
 *  por rev del pin hace el resto idempotente). */
fn marca_de_tiempo(cliente: &mut ClientePg, clave: &str) -> Result<String, String> {
    Ok(estado_de(cliente, clave)?.unwrap_or_else(|| "-infinity".into()))
}

/** Fija una clave de sync.estado (upsert). */
fn fijar_estado(cliente: &mut ClientePg, clave: &str, valor: &str) -> Result<(), String> {
    cliente
        .consultar(&format!(
            "INSERT INTO sync.estado (clave, valor) VALUES ({}, {}) \
             ON CONFLICT (clave) DO UPDATE SET valor = EXCLUDED.valor",
            entrecomillar_literal(clave)?,
            entrecomillar_literal(valor)?
        ))
        .map_err(|fallo| format!("no se pudo fijar la marca de agua: {fallo}"))?;
    Ok(())
}

/** Copia los conflictos sin resolver del origen al receptor (por uuid:
 *  idempotente — la decisión asistida de E.4 los verá en AMBAS réplicas). */
fn copiar_conflictos(origen: &mut ClientePg, destino: &mut ClientePg) -> Result<(), String> {
    let respuesta = origen
        .consultar(
            "SELECT uuid::text, tabla, id_fila, fila_perdedora::text, fila_ganadora::text, \
             detectado_en::text, resuelto \
             FROM sync.conflictos WHERE NOT resuelto LIMIT 500",
        )
        .map_err(|fallo| format!("no se pudieron leer los conflictos del extremo: {fallo}"))?;
    for fila in respuesta.filas {
        let celda = |n: usize| fila.get(n).cloned().flatten().unwrap_or_default();
        let (uuid, tabla, id, perdedora, ganadora, detectado) =
            (celda(0), celda(1), celda(2), celda(3), celda(4), celda(5));
        let resuelto = matches!(
            fila.get(6).cloned().flatten().as_deref(),
            Some("t") | Some("true")
        );
        destino
            .consultar(&format!(
                "INSERT INTO sync.conflictos (uuid, tabla, id_fila, fila_perdedora, \
                 fila_ganadora, detectado_en, resuelto) \
                 VALUES ('{uuid}'::uuid, {}, {}, {}::jsonb, {}::jsonb, {}::timestamptz, {resuelto}) \
                 ON CONFLICT (uuid) DO NOTHING",
                entrecomillar_literal(&tabla)?,
                entrecomillar_literal(&id)?,
                entrecomillar_literal(&perdedora)?,
                entrecomillar_literal(&ganadora)?,
                entrecomillar_literal(&detectado)?
            ))
            .map_err(|fallo| format!("no se pudo copiar un conflicto: {fallo}"))?;
    }
    Ok(())
}

// ---------- gestión: la decisión y la aplicación ----------------------------------

/** El resultado de aplicar un lote (los números que la corrida traza). */
struct ConteoLote {
    aplicadas: u64,
    omitidas: u64,
    conflictos: u64,
    tumbas: u64,
}

/** Aplica un lote en el destino con la fusión LWW. Las decisiones usan el
 *  estado del destino leído EN LOTE (versiones + tombstones con VALUES);
 *  el lote entero se aplica en UNA transacción implícita del protocolo
 *  simple — o entra todo o no entra nada (la red caída a mitad deja las
 *  marcas donde estaban y el reintento reevalúa cada fila). */
fn aplicar_lote_gestion(
    destino: &mut ClientePg,
    filas: &[Movimiento],
    tumbas: &[MovimientoTumba],
    columnas: &mut HashMap<String, Vec<String>>,
) -> Result<ConteoLote, String> {
    // El estado del destino para TODO el lote (dos consultas, no una por
    // fila: al territorio remoto se llega con latencia de red).
    let claves: Vec<(String, String)> = filas
        .iter()
        .map(|f| (f.tabla.clone(), f.id_fila.clone()))
        .chain(tumbas.iter().map(|t| (t.tabla.clone(), t.id_fila.clone())))
        .collect();
    let versiones = versiones_en(destino, &claves)?;
    let tumbas_destino = tumbas_en(destino, &claves)?;

    // El orden de tablas del lote (Kahn del catálogo del destino): deletes
    // hijos→padres, upserts padres→hijos (ordenarOps de @suite/sync).
    let tablas_lote: Vec<String> = claves
        .iter()
        .map(|(tabla, _)| tabla.clone())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    let orden = orden_de_tablas(destino, &tablas_lote)?;
    let posicion = |tabla: &str| orden.iter().position(|t| t == tabla).unwrap_or(usize::MAX);

    // El script del lote: una sola transacción implícita con la captura
    // apagada (las escrituras del MOTOR no se re-capturan: sin eco).
    let mut script = String::from("BEGIN; SET LOCAL sync.captura = 'off';\n");
    let mut lote = ConteoLote {
        aplicadas: 0,
        omitidas: 0,
        conflictos: 0,
        tumbas: 0,
    };

    // 1) Los DELETE primero, hijos antes que padres.
    let mut tumbas_ordenadas = tumbas.to_vec();
    tumbas_ordenadas.sort_by_key(|t| std::cmp::Reverse(posicion(&t.tabla)));
    for tumba in &tumbas_ordenadas {
        let clave = (tumba.tabla.clone(), tumba.id_fila.clone());
        let ya_borrada = tumbas_destino.get(&clave);
        let version = versiones.get(&clave);
        if ya_borrada.is_some_and(|epoca| *epoca >= tumba.borrado_epoca) {
            lote.omitidas += 1; // el destino ya tiene ese borrado (o más nuevo)
            continue;
        }
        if let Some(version) = version {
            if version.epoca >= tumba.borrado_epoca {
                // La fila resucitó DESPUÉS en el destino: el borrado pierde
                // — se archiva (jamás silencioso) y no se aplica.
                lote.conflictos += 1;
                // El perdedor es el borrado (como JSON con su fecha); el
                // ganador, la fila que resucitó.
                let perdedor = format!(
                    "{{\\\"__borrada__\\\": true, \\\"borrado_en\\\": \\\"{}\\\"}}",
                    tumba.borrado_texto
                );
                script.push_str(&format!(
                    "INSERT INTO sync.conflictos (tabla, id_fila, fila_perdedora, fila_ganadora) \
                     VALUES ({}, {}, {}::jsonb, {}::jsonb);\n",
                    entrecomillar_literal(&tumba.tabla)?,
                    entrecomillar_literal(&tumba.id_fila)?,
                    entrecomillar_literal(&perdedor)?,
                    entrecomillar_literal(&version.datos)?
                ));
                continue;
            }
        }
        // Aplicar: el borrado de la fila de negocio + su tombstone en el
        // destino (con la marca ORIGINAL y drenado — ya está distribuido).
        script.push_str(&format!(
            "DELETE FROM {} WHERE id = {};\n\
             INSERT INTO sync.tombstones (tabla, id_fila, borrado_en, equipo, drenado) \
             VALUES ({}, {}, {}::timestamptz, {}, true) \
             ON CONFLICT (tabla, id_fila) DO UPDATE SET \
             borrado_en = EXCLUDED.borrado_en, equipo = EXCLUDED.equipo, drenado = true, \
             seq = nextval('sync.tombstones_seq');\n",
            tumba.tabla,
            entrecomillar_literal(&tumba.id_fila)?,
            entrecomillar_literal(&tumba.tabla)?,
            entrecomillar_literal(&tumba.id_fila)?,
            entrecomillar_literal(&tumba.borrado_texto)?,
            entrecomillar_literal(&tumba.equipo)?
        ));
        lote.tumbas += 1;
    }

    // 2) Los UPSERT después, padres antes que hijos.
    let mut filas_ordenadas = filas.to_vec();
    filas_ordenadas.sort_by_key(|f| posicion(&f.tabla));
    for fila in &filas_ordenadas {
        let clave = (fila.tabla.clone(), fila.id_fila.clone());
        let version = versiones.get(&clave);
        let borrada = tumbas_destino.get(&clave);
        // ¿El destino la borró después? El tombstone gana a la fila vieja.
        if let Some(borrado_epoca) = borrada {
            if *borrado_epoca >= fila.marca_epoca {
                lote.conflictos += 1;
                let ganador = r#"{"__borrada__": true}"#.to_string();
                script.push_str(&format!(
                    "INSERT INTO sync.conflictos (tabla, id_fila, fila_perdedora, fila_ganadora) \
                     VALUES ({}, {}, {}::jsonb, {}::jsonb);\n",
                    entrecomillar_literal(&fila.tabla)?,
                    entrecomillar_literal(&fila.id_fila)?,
                    entrecomillar_literal(fila.datos.as_deref().unwrap_or("null"))?,
                    entrecomillar_literal(&ganador)?
                ));
                continue;
            }
        }
        match version {
            // El eco: la misma marca y el mismo equipo — ya está (skip).
            Some(v) if v.epoca == fila.marca_epoca && v.equipo == fila.equipo => {
                lote.omitidas += 1;
            }
            // El destino tiene algo más nuevo: la entrante pierde — se
            // archiva CON la ganadora (ambas filas, para decidir en E.4).
            Some(v) if (v.epoca, v.equipo.as_str()) > (fila.marca_epoca, fila.equipo.as_str()) => {
                lote.conflictos += 1;
                script.push_str(&format!(
                    "INSERT INTO sync.conflictos (tabla, id_fila, fila_perdedora, fila_ganadora) \
                     VALUES ({}, {}, {}::jsonb, {}::jsonb);\n",
                    entrecomillar_literal(&fila.tabla)?,
                    entrecomillar_literal(&fila.id_fila)?,
                    entrecomillar_literal(fila.datos.as_deref().unwrap_or("null"))?,
                    entrecomillar_literal(&v.datos)?
                ));
            }
            _ => {
                // Sin versión en el destino y ¿la fila ya existe? (dato
                // precargado por E.5 o compactado): el diseño manda archivar
                // en vez de sobrescribir a ciegas — el camino RARO, una
                // consulta por fila solo aquí.
                if version.is_none() && fila_actual(destino, &fila.tabla, &fila.id_fila)?.is_some()
                {
                    lote.conflictos += 1;
                    let actual = fila_actual(destino, &fila.tabla, &fila.id_fila)?
                        .unwrap_or_else(|| "null".into());
                    script.push_str(&format!(
                        "INSERT INTO sync.conflictos (tabla, id_fila, fila_perdedora, fila_ganadora) \
                         VALUES ({}, {}, {}::jsonb, {}::jsonb);\n",
                        entrecomillar_literal(&fila.tabla)?,
                        entrecomillar_literal(&fila.id_fila)?,
                        entrecomillar_literal(fila.datos.as_deref().unwrap_or("null"))?,
                        entrecomillar_literal(&actual)?
                    ));
                    continue;
                }
                // Aplicar: el upsert con columnas explícitas (los tipos los
                // castéa el registro compuesto de jsonb_populate_record) +
                // el marcador de versión drenado con la marca ORIGINAL.
                let columnas = columnas_de(destino, columnas, &fila.tabla)?;
                let lista: Vec<String> = columnas
                    .iter()
                    .map(|c| entrecomillar_identificador(c))
                    .collect::<Result<Vec<_>, _>>()?;
                let no_id: Vec<String> = columnas
                    .iter()
                    .filter(|c| c.as_str() != "id")
                    .map(|c| entrecomillar_identificador(c))
                    .collect::<Result<Vec<_>, _>>()?;
                let sets: Vec<String> = no_id
                    .iter()
                    .map(|c| format!("{c} = EXCLUDED.{c}"))
                    .collect();
                script.push_str(&format!(
                    "INSERT INTO {} ({}) \
                     SELECT {} FROM jsonb_populate_record(null::{}, {}::jsonb) \
                     ON CONFLICT (\"id\") DO UPDATE SET {};\n\
                     DELETE FROM sync.tombstones WHERE tabla = {} AND id_fila = {};\n\
                     DELETE FROM sync.outbox WHERE tabla = {} AND id_fila = {} AND NOT drenado;\n\
                     INSERT INTO sync.outbox (tabla, id_fila, datos, marca, equipo, drenado) \
                     VALUES ({}, {}, {}::jsonb, {}::timestamptz, {}, true);\n",
                    fila.tabla,
                    lista.join(", "),
                    lista.join(", "),
                    fila.tabla,
                    entrecomillar_literal(fila.datos.as_deref().unwrap_or("null"))?,
                    sets.join(", "),
                    entrecomillar_literal(&fila.tabla)?,
                    entrecomillar_literal(&fila.id_fila)?,
                    entrecomillar_literal(&fila.tabla)?,
                    entrecomillar_literal(&fila.id_fila)?,
                    entrecomillar_literal(&fila.tabla)?,
                    entrecomillar_literal(&fila.id_fila)?,
                    entrecomillar_literal(fila.datos.as_deref().unwrap_or("null"))?,
                    entrecomillar_literal(&fila.marca_texto)?,
                    entrecomillar_literal(&fila.equipo)?
                ));
                lote.aplicadas += 1;
            }
        }
    }

    if lote.aplicadas > 0 || lote.tumbas > 0 || lote.conflictos > 0 {
        script.push_str("COMMIT;");
        destino
            .consultar(&script)
            .map_err(|fallo| format!("el lote de gestión no se pudo aplicar: {fallo}"))?;
    }
    Ok(lote)
}

/** Compacta el outbox LOCAL: los drenados con más de 90 días SE CONSERVAN
 *  si son la versión más nueva de su fila (la materia del LWW), el resto se
 *  retira (el outbox es captura, no archivo histórico — el histórico son
 *  las corridas). SOLO el lado local: los marcadores del extremo son la
 *  historia que las demás réplicas aún no han tirado (§7 del diseño). */
fn compactar_outbox_local(local: &mut ClientePg) -> Result<(), String> {
    local
        .consultar(
            "DELETE FROM sync.outbox o \
             WHERE o.drenado AND o.marca < now() - interval '90 days' \
             AND EXISTS (SELECT 1 FROM sync.outbox m \
                         WHERE m.tabla = o.tabla AND m.id_fila = o.id_fila AND m.seq > o.seq)",
        )
        .map_err(|fallo| format!("no se pudo compactar el outbox: {fallo}"))?;
    Ok(())
}

// ---------- controlobra -----------------------------------------------------------

/** El canal controlobra: marca de agua sobre updated_at en ambas direcciones
 *  con la guarda LWW por rev del pin (la semántica de decisionLWW, la tabla
 *  de trazabilidad §10). Cero piezas nuevas: las columnas del pin mandan. */
fn sincronizar_controlobra(
    local: &mut ClientePg,
    remota: &mut ClientePg,
) -> Result<ConteoCanal, String> {
    let mut conteo = ConteoCanal::default();
    // Las tablas en orden de jerarquía (CO_RANK: padres primero).
    let mut tablas: Vec<(&str, u32)> = CO_RANK.to_vec();
    tablas.sort_by_key(|(_, rank)| *rank);
    let mut columnas: HashMap<String, Vec<String>> = HashMap::new();

    for (tabla, _) in tablas {
        let calificada = format!("controlobra.{tabla}");
        let cols = columnas_de(remota, &mut columnas, &calificada)?;
        let _ = cols;
        // lineas_cert NO trae updated_at (la tabla SIN_REV del pin): sus
        // líneas viajan por la marca de agua de SU CERTIFICACIÓN — la MISMA
        // forma del cambiosDesde del original (líneas de certificaciones
        // vivas modificadas). El filtro se arma POR USO: push y pull tienen
        // marcas distintas.
        let filtro_de = |marca: &str| -> String {
            if tabla == "lineas_cert" {
                format!(
                    "JOIN controlobra.certificaciones c ON c.id = t.certificacion_id \
                     WHERE c.updated_at > '{marca}'::timestamptz AND c.deleted = 0"
                )
            } else {
                format!("WHERE t.updated_at > '{marca}'::timestamptz")
            }
        };
        let orden = if tabla == "lineas_cert" {
            "c.updated_at"
        } else {
            "t.updated_at"
        };

        // PUSH local → remota (lotes por marca de agua; la guarda por rev
        // vive en el ON CONFLICT del destino).
        let marca = marca_de_tiempo(local, &format!("co_push_{tabla}"))?;
        let filtro = filtro_de(&marca);
        let sql = format!(
            "SELECT to_jsonb(t)::text, {orden}::text FROM controlobra.{tabla} t \
             {filtro} ORDER BY {orden} LIMIT {LOTE}"
        );
        let respuesta = local
            .consultar(&sql)
            .map_err(|fallo| format!("no se pudo leer {tabla} para el push: {fallo}"))?;
        let mut maximo: Option<String> = None;
        for fila in &respuesta.filas {
            let (Some(datos), Some(actualizada)) = (
                fila.first().cloned().flatten(),
                fila.get(1).cloned().flatten(),
            ) else {
                continue;
            };
            conteo.enviadas += 1;
            let id = valor_de_json(&datos, "id").unwrap_or_default();
            if aplicar_fila_co(
                remota,
                &calificada,
                &datos,
                tabla != "lineas_cert",
                &mut columnas,
                &id,
            )? {
                conteo.aplicadas += 1;
            } else {
                conteo.omitidas += 1;
            }
            maximo = Some(actualizada);
        }
        if let Some(maximo) = maximo {
            fijar_estado(local, &format!("co_push_{tabla}"), &maximo)?;
        }

        // PULL remota → local (la misma forma, la guarda corre aquí).
        let marca = marca_de_tiempo(local, &format!("co_pull_{tabla}"))?;
        let filtro = filtro_de(&marca);
        let sql = format!(
            "SELECT to_jsonb(t)::text, {orden}::text FROM controlobra.{tabla} t \
             {filtro} ORDER BY {orden} LIMIT {LOTE}"
        );
        let respuesta = remota
            .consultar(&sql)
            .map_err(|fallo| format!("no se pudo leer {tabla} para el pull: {fallo}"))?;
        let mut maximo: Option<String> = None;
        for fila in &respuesta.filas {
            let (Some(datos), Some(actualizada)) = (
                fila.first().cloned().flatten(),
                fila.get(1).cloned().flatten(),
            ) else {
                continue;
            };
            conteo.enviadas += 1;
            let id = valor_de_json(&datos, "id").unwrap_or_default();
            if aplicar_fila_co(
                local,
                &calificada,
                &datos,
                tabla != "lineas_cert",
                &mut columnas,
                &id,
            )? {
                conteo.aplicadas += 1;
            } else {
                conteo.omitidas += 1;
            }
            maximo = Some(actualizada);
        }
        if let Some(maximo) = maximo {
            fijar_estado(local, &format!("co_pull_{tabla}"), &maximo)?;
        }
    }
    Ok(conteo)
}

/** Aplica una fila de controlobra en el destino: upsert por
 *  jsonb_populate_record CON la guarda LWW por rev (la rev del destino ≥ la
 *  entrante → no se toca: skip idempotente — exactamente la regla del
 *  procesarPush del pin). lineas_cert no trae rev: upsert liso. Devuelve
 *  si aplicó (pre-lectura de la rev del destino para el CONTEO; la guarda
 *  del ON CONFLICT es la defensa definitiva en carrera). */
fn aplicar_fila_co(
    destino: &mut ClientePg,
    calificada: &str,
    datos: &str,
    con_guarda: bool,
    columnas: &mut HashMap<String, Vec<String>>,
    id: &str,
) -> Result<bool, String> {
    // El conteo honesto: ¿la rev del destino ya ganó? (una consulta por
    // fila — la misma que el pin hace por fila en su procesarPush).
    if con_guarda {
        let respuesta = destino
            .consultar(&format!(
                "SELECT \"rev\"::text FROM {calificada} WHERE \"id\" = {}",
                entrecomillar_literal(id)?
            ))
            .map_err(|fallo| format!("no se pudo leer la rev del destino: {fallo}"))?;
        if let Some(rev_destino) = respuesta
            .filas
            .first()
            .and_then(|fila| fila.first().cloned().flatten())
        {
            let rev_entrante = valor_de_json(datos, "rev").and_then(|r| r.parse::<i64>().ok());
            let rev_destino: i64 = rev_destino.parse().unwrap_or(0);
            if rev_entrante.is_some_and(|entrante| rev_destino >= entrante) {
                return Ok(false); // LWW del pin: la del destino manda.
            }
        }
    }
    let columnas = columnas_de(destino, columnas, calificada)?;
    let lista: Vec<String> = columnas
        .iter()
        .map(|c| entrecomillar_identificador(c))
        .collect::<Result<Vec<_>, _>>()?;
    let no_id: Vec<String> = columnas
        .iter()
        .filter(|c| c.as_str() != "id")
        .map(|c| entrecomillar_identificador(c))
        .collect::<Result<Vec<_>, _>>()?;
    let sets: Vec<String> = no_id
        .iter()
        .map(|c| format!("{c} = EXCLUDED.{c}"))
        .collect();
    // La guarda por rev: el WHERE del DO UPDATE solo deja pasar la fila si
    // la rev entrante es MAYOR (la comparación del pin, en el servidor).
    let guarda = if con_guarda {
        format!(" WHERE {calificada}.\"rev\" < EXCLUDED.\"rev\"")
    } else {
        String::new()
    };
    let sql = format!(
        "INSERT INTO {calificada} ({}) \
         SELECT {} FROM jsonb_populate_record(null::{calificada}, {}::jsonb) AS entrante \
         ON CONFLICT (\"id\") DO UPDATE SET {}{guarda}",
        lista.join(", "),
        lista
            .iter()
            .map(|c| format!("entrante.{c}"))
            .collect::<Vec<_>>()
            .join(", "),
        entrecomillar_literal(datos)?,
        sets.join(", ")
    );
    destino
        .consultar(&sql)
        .map_err(|fallo| format!("no se pudo aplicar la fila de controlobra: {fallo}"))?;
    Ok(true)
}

// ---------- catálogo ----------------------------------------------------------------

/** El ciclo del catálogo (los cinco estados de @suite/sync espejados; aquí
 *  «sin-conexion»/«invalida» son el error de la corrida). */
fn sincronizar_catalogo(
    local: &mut ClientePg,
    remota: &mut ClientePg,
) -> Result<ResultadoCatalogo, String> {
    // La versión local (sin VersionBase = base sin catálogo: E.5 la carga).
    let version_local = max_version(local)?;
    let Some(version_local) = version_local else {
        return Ok(ResultadoCatalogo::SinBase);
    };
    let version_remota = max_version(remota)?;
    let Some(version_remota) = version_remota else {
        // El extremo tampoco publicó: al-dia en cero (nada que tirar).
        return Ok(ResultadoCatalogo::AlDia {
            servidor: version_local,
        });
    };
    if version_remota <= version_local {
        return Ok(ResultadoCatalogo::AlDia {
            servidor: version_remota,
        });
    }

    // El delta: upserts activos, borrados por codigo, y la fila de la
    // versión nueva (para que el /precons/api/sync local la vea).
    let mut script = String::from("BEGIN;\n");
    let mut novedades: u64 = 0;
    // Borrados hijos→padres (Renglon → SobreGrupo).
    for (tabla, pk) in CATALOGO_PADRES.iter().rev() {
        let respuesta = match remota.consultar(&format!(
            "SELECT {pk} FROM public.\"{tabla}\" \
             WHERE \"versionBase\" > {version_local} AND NOT activo"
        )) {
            Ok(respuesta) => respuesta,
            Err(fallo) if fallo.to_string().contains("42P01") => continue,
            Err(fallo) => return Err(format!("no se pudo leer las bajas del catálogo: {fallo}")),
        };
        for fila in &respuesta.filas {
            if let Some(codigo) = fila.first().cloned().flatten() {
                script.push_str(&format!(
                    "DELETE FROM public.\"{tabla}\" WHERE {pk} = {};\n",
                    entrecomillar_literal(&codigo)?
                ));
                novedades += 1;
            }
        }
    }
    // Upserts padres→hijos.
    let mut columnas: HashMap<String, Vec<String>> = HashMap::new();
    for tabla in ["SobreGrupo", "Grupo", "SubGrupo", "Renglon"] {
        let calificada = format!("public.\"{tabla}\"");
        let cols = columnas_de(local, &mut columnas, &calificada)?;
        let lista: Vec<String> = cols
            .iter()
            .map(|c| entrecomillar_identificador(c))
            .collect::<Result<Vec<_>, _>>()?;
        let respuesta = remota
            .consultar(&format!(
                "SELECT to_jsonb(t)::text FROM public.\"{tabla}\" t \
                 WHERE t.\"versionBase\" > {version_local} AND t.activo"
            ))
            .map_err(|fallo| format!("no se pudo leer el delta del catálogo: {fallo}"))?;
        for fila in &respuesta.filas {
            if let Some(datos) = fila.first().cloned().flatten() {
                // Las cuatro tablas del catálogo tienen «codigo» de PK.
                let no_pk: Vec<String> = cols
                    .iter()
                    .filter(|c| c.as_str() != "codigo")
                    .map(|c| entrecomillar_identificador(c))
                    .collect::<Result<Vec<_>, _>>()?;
                let sets: Vec<String> = no_pk
                    .iter()
                    .map(|c| format!("{c} = EXCLUDED.{c}"))
                    .collect();
                script.push_str(&format!(
                    "INSERT INTO {calificada} ({}) \
                     SELECT {} FROM jsonb_populate_record(null::{calificada}, {}::jsonb) \
                     ON CONFLICT (\"codigo\") DO UPDATE SET {};\n",
                    lista.join(", "),
                    lista.join(", "),
                    entrecomillar_literal(&datos)?,
                    sets.join(", ")
                ));
                novedades += 1;
            }
        }
    }
    // La fila de la versión nueva (la que /api/meta del local reportará).
    let respuesta = remota
        .consultar(&format!(
            "SELECT to_jsonb(t)::text FROM public.\"VersionBase\" t \
             WHERE t.\"version\" > {version_local}"
        ))
        .map_err(|fallo| format!("no se pudo leer las versiones del catálogo: {fallo}"))?;
    let mut columnas_vb: HashMap<String, Vec<String>> = HashMap::new();
    let cols = columnas_de(local, &mut columnas_vb, "public.\"VersionBase\"")?;
    let lista: Vec<String> = cols
        .iter()
        .map(|c| entrecomillar_identificador(c))
        .collect::<Result<Vec<_>, _>>()?;
    for fila in &respuesta.filas {
        if let Some(datos) = fila.first().cloned().flatten() {
            script.push_str(&format!(
                "INSERT INTO public.\"VersionBase\" ({}) \
                 SELECT {} FROM jsonb_populate_record(null::public.\"VersionBase\", {}::jsonb) \
                 ON CONFLICT (\"version\") DO NOTHING;\n",
                lista.join(", "),
                lista.join(", "),
                entrecomillar_literal(&datos)?
            ));
        }
    }
    script.push_str("COMMIT;");
    local
        .consultar(&script)
        .map_err(|fallo| format!("el delta del catálogo no se pudo aplicar: {fallo}"))?;
    Ok(ResultadoCatalogo::Actualizada {
        version_base: version_remota,
        novedades,
    })
}

/** La versión vigente del catálogo en un extremo (None = sin base — la
 *  tabla no existe en las migraciones del pin: la carga inicial del
 *  catálogo es de PC-F-E.5, no del ciclo; una base recién nacida no la
 *  tiene y el canal reporta «sin-base», jamás un error). */
fn max_version(cliente: &mut ClientePg) -> Result<Option<i64>, String> {
    let respuesta =
        match cliente.consultar("SELECT max(\"version\")::text FROM public.\"VersionBase\"") {
            Ok(respuesta) => respuesta,
            // 42P01 undefined_table: la base aún no tiene el catálogo.
            Err(fallo) if fallo.to_string().contains("42P01") => return Ok(None),
            Err(fallo) => return Err(format!("no se pudo leer la versión del catálogo: {fallo}")),
        };
    Ok(respuesta
        .filas
        .first()
        .and_then(|fila| fila.first().cloned().flatten())
        .and_then(|texto| texto.parse().ok()))
}

// ---------- adjuntos ------------------------------------------------------------------

/** El canal de adjuntos (E.1 §6): escaneo de URLs locales del conjunto,
 *  encolado, y SOLO con credenciales del perfil: subida firmada +
 *  reescritura de la URL como escritura NORMAL (captura activa: la
 *  reescritura viaja por el canal de gestión). */
fn sincronizar_adjuntos(cfg: &ConfigSync, local: &mut ClientePg) -> Result<ConteoAdjuntos, String> {
    // 1. El escaneo: las filas del conjunto cuya URL es del almacén local.
    for (tabla, columna) in COLUMNAS_URL {
        let columna = entrecomillar_identificador(columna)?;
        local
            .consultar(&format!(
                "INSERT INTO sync.adjuntos_pendientes (tabla, id_fila, nombre_local) \
                 SELECT {}, t.id, split_part(t.{columna}, '/', -1) FROM {tabla} t \
                 WHERE t.{columna} LIKE '/gestion/api/adjuntos/archivo/%' \
                 ON CONFLICT (tabla, id_fila) DO NOTHING",
                entrecomillar_literal(tabla)?
            ))
            .map_err(|fallo| format!("no se pudo escanear los adjuntos de {tabla}: {fallo}"))?;
        // Y la limpieza: lo encolado cuya fila ya no apunta al almacén
        // local (reescrito o borrado) sale de la cola.
        local
            .consultar(&format!(
                "DELETE FROM sync.adjuntos_pendientes p \
                 WHERE p.tabla = {} AND NOT EXISTS ( \
                   SELECT 1 FROM {tabla} t WHERE t.id = p.id_fila \
                   AND t.{columna} LIKE '/gestion/api/adjuntos/archivo/%')",
                entrecomillar_literal(tabla)?
            ))
            .map_err(|fallo| format!("no se pudo limpiar la cola de adjuntos: {fallo}"))?;
    }
    let respuesta = local
        .consultar("SELECT count(*) FROM sync.adjuntos_pendientes")
        .map_err(|fallo| format!("no se pudo contar la cola de adjuntos: {fallo}"))?;
    let mut conteo = ConteoAdjuntos {
        pendientes: respuesta
            .filas
            .first()
            .and_then(|fila| fila.first().cloned().flatten())
            .and_then(|t| t.parse().ok())
            .unwrap_or(0),
        ..Default::default()
    };

    // 2. Sin credenciales del perfil: el canal queda desconectado (la
    //    decisión es del perfil, no del código — E.1 §6).
    let Some(credenciales) = cfg.cloudinary.as_ref() else {
        return Ok(conteo);
    };
    let Some(dir_adjuntos) = cfg.dir_adjuntos.as_ref() else {
        return Ok(conteo);
    };

    // 3. La subida: el extremo de Cloudinary (la puerta de pruebas
    //    CONSTRUHUB_ADJUNTOS_ENDPOINT apunta a un servidor local con la
    //    MISMA forma de respuesta — la aceptación de E.3 lo usa).
    let extremo = std::env::var("CONSTRUHUB_ADJUNTOS_ENDPOINT")
        .unwrap_or_else(|_| "https://api.cloudinary.com".to_string());
    let respuesta = local
        .consultar(&format!(
            "SELECT tabla, id_fila, nombre_local, intentos \
             FROM sync.adjuntos_pendientes WHERE intentos < {TOPE_INTENTOS} LIMIT 20"
        ))
        .map_err(|fallo| format!("no se pudo leer la cola de adjuntos: {fallo}"))?;
    for fila in respuesta.filas {
        let celda = |n: usize| fila.get(n).cloned().flatten().unwrap_or_default();
        let (tabla, id_fila, nombre_local, intentos) = (
            celda(0),
            celda(1),
            celda(2),
            celda(3).parse::<i32>().unwrap_or(0),
        );
        // El nombre canónico es la garantía de que nada hostil sale del
        // almacén (el mismo criterio del adaptador local de D.4).
        if nombre_local.contains('/') || nombre_local.contains("..") {
            registrar_intento(local, &tabla, &id_fila, intentos, "nombre local inválido")?;
            conteo.errores += 1;
            continue;
        }
        let ruta = dir_adjuntos.join(&nombre_local);
        let Ok(bytes) = std::fs::read(&ruta) else {
            registrar_intento(
                local,
                &tabla,
                &id_fila,
                intentos,
                "el archivo no está en el almacén local",
            )?;
            conteo.errores += 1;
            continue;
        };
        // La firma de Cloudinary: sha1 de los parámetros ordenados + el
        // secreto (el algoritmo que ESA API exige — sha1.rs).
        let marca_de_tiempo = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or_default();
        let firma = crate::sha256::a_hex(&crate::sha1::sha1(
            format!("timestamp={marca_de_tiempo}{}", credenciales.secreto_api).as_bytes(),
        ));
        let cuerpo = crate::http::multipart(
            "----sync-adjuntos",
            &[
                ("api_key", credenciales.clave_api.as_str()),
                ("timestamp", &marca_de_tiempo.to_string()),
                ("signature", &firma),
            ],
            (&nombre_local, "application/octet-stream", &bytes),
        );
        let url = format!("{extremo}/v1_1/{}/auto/upload", credenciales.nube);
        match crate::http::pedir(
            "POST",
            &url,
            &[(
                "Content-Type",
                "multipart/form-data; boundary=----sync-adjuntos",
            )],
            Some(&cuerpo),
        ) {
            Ok(resp) if resp.estado == 200 => {
                let texto = String::from_utf8_lossy(&resp.cuerpo).into_owned();
                // La forma de Cloudinary: {secure_url, public_id, bytes} —
                // la misma que el extremo local del pin devuelve (D.4).
                let Some(secure_url) = valor_de_json(&texto, "secure_url") else {
                    registrar_intento(
                        local,
                        &tabla,
                        &id_fila,
                        intentos,
                        "respuesta sin secure_url",
                    )?;
                    conteo.errores += 1;
                    continue;
                };
                // La reescritura: una escritura NORMAL (captura activa —
                // viaja por el canal de gestión hacia todo el territorio).
                let columna = entrecomillar_identificador(
                    COLUMNAS_URL
                        .iter()
                        .find(|(t, _)| *t == tabla)
                        .map(|(_, c)| *c)
                        .unwrap_or("url"),
                )?;
                local
                    .consultar(&format!(
                        "UPDATE {tabla} SET {columna} = {} WHERE id = {}",
                        entrecomillar_literal(&secure_url)?,
                        entrecomillar_literal(&id_fila)?
                    ))
                    .map_err(|fallo| {
                        format!("no se pudo reescribir la URL del adjunto: {fallo}")
                    })?;
                local
                    .consultar(&format!(
                        "DELETE FROM sync.adjuntos_pendientes WHERE tabla = {} AND id_fila = {}",
                        entrecomillar_literal(&tabla)?,
                        entrecomillar_literal(&id_fila)?
                    ))
                    .map_err(|fallo| format!("no se pudo desencolar el adjunto: {fallo}"))?;
                conteo.subidas += 1;
                conteo.pendientes = conteo.pendientes.saturating_sub(1);
            }
            Ok(resp) => {
                registrar_intento(
                    local,
                    &tabla,
                    &id_fila,
                    intentos,
                    &format!("el extremo respondió {}", resp.estado),
                )?;
                conteo.errores += 1;
            }
            Err(fallo) => {
                registrar_intento(local, &tabla, &id_fila, intentos, &fallo)?;
                conteo.errores += 1;
            }
        }
    }
    Ok(conteo)
}

/** Registra un intento fallido de subida (el tope y el error visibles). */
fn registrar_intento(
    local: &mut ClientePg,
    tabla: &str,
    id_fila: &str,
    intentos: i32,
    error: &str,
) -> Result<(), String> {
    local
        .consultar(&format!(
            "UPDATE sync.adjuntos_pendientes SET intentos = {intentos} + 1, ultimo_error = {} \
             WHERE tabla = {} AND id_fila = {}",
            entrecomillar_literal(error)?,
            entrecomillar_literal(tabla)?,
            entrecomillar_literal(id_fila)?
        ))
        .map_err(|fallo| format!("no se pudo registrar el intento de subida: {fallo}"))?;
    Ok(())
}

/** Extrae el valor textual de una clave de un JSON chato (sin parser: las
 *  respuestas de Cloudinary y el to_jsonb de PostgreSQL son chatos y con
 *  claves fijas). Tolerante al espacio tras los dos puntos: el canon de
 *  jsonb de PG lo imprime con espacio y las respuestas HTTP sin él. */
fn valor_de_json(texto: &str, clave: &str) -> Option<String> {
    for marca in [format!("\"{clave}\":\""), format!("\"{clave}\": \"")] {
        if let Some(inicio) = texto.find(&marca).map(|pos| pos + marca.len()) {
            let fin = texto[inicio..].find('"')? + inicio;
            return Some(texto[inicio..fin].to_string());
        }
    }
    None
}
