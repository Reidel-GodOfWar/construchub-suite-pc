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
/// «invalida» aquí son el error de la corrida completa; desde PC-F-E.5
/// se suma «cargada»: la primera corrida de una base recién nacida que
/// trae el catálogo ENTERO desde el epoch).
#[derive(Debug, Clone, PartialEq)]
pub enum ResultadoCatalogo {
    SinBase,
    AlDia {
        servidor: i64,
    },
    Actualizada {
        version_base: i64,
        novedades: u64,
    },
    /// La CARGA INICIAL (PC-F-E.5): la base local nació sin catálogo y
    /// esta corrida lo trajo TODO desde el epoch — la primera carga es del
    /// ciclo del catálogo, igual que en el cliente del navegador (su
    /// primera sincronización tira /api/sync?desde=0).
    Cargada {
        version_base: i64,
        filas: u64,
    },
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
        Some(ResultadoCatalogo::Cargada {
            version_base,
            filas,
        }) => format!("{{\"cargada\":{version_base},\"filas\":{filas}}}"),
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
                // ganador, la fila que resucitó. OJO con el escape: aquí se
                // quiere el JSON VÁLIDO (comillas limpias — un \\\" de más
                // deja {\"clave\"} y el ::jsonb del INSERT revienta con
                // 22P02; bug real cobrado por la prueba de E.4, que fue la
                // primera en ejercitar ESTE camino del conflicto).
                let perdedor = format!(
                    "{{\"__borrada__\": true, \"borrado_en\": \"{}\"}}",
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
 *  «sin-conexion»/«invalida» son el error de la corrida).
 *
 *  PC-F-E.5 — LA PRIMERA CARGA ES DEL CICLO: el diseño §5 («Arranque de las
 *  marcas») manda que la primera corrida con la base local recién nacida y
 *  el extremo poblado tire TODO desde el epoch — exactamente lo que hace el
 *  cliente del navegador con /api/sync?desde=0. La matriz de versiones:
 *    (None, None) → sin-base: nadie publicó catálogo aún (la carga del
 *                   operador a Neon no ha corrido — primera-carga.mjs).
 *    (Some, None) → sin-base: el ORIGEN no publicó (no hay nada que tirar
 *                   aunque el local tenga dato — p. ej. un respaldo
 *                   restaurado contra un Neon recién nacido).
 *    (None, Some) → CARGA INICIAL: el delta corre desde el epoch (0) y
 *                   trae el catálogo entero — una sola transacción.
 *    (Some, Some) → el diff-pull de siempre desde la versión local. */
fn sincronizar_catalogo(
    local: &mut ClientePg,
    remota: &mut ClientePg,
) -> Result<ResultadoCatalogo, String> {
    let version_local = max_version(local)?;
    let version_remota = max_version(remota)?;
    let Some(version_remota) = version_remota else {
        // El extremo no publicó: sin origen no hay ciclo (la carga inicial
        // del operador — PC-F-E.5 — es la que publica).
        return Ok(ResultadoCatalogo::SinBase);
    };
    // Desde el epoch cuando el local nació sin catálogo (None = 0: tira
    // TODO); desde la versión local cuando ya tiene base.
    let desde = version_local.unwrap_or(0);
    if version_local.is_some() && version_remota <= desde {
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
             WHERE \"versionBase\" > {desde} AND NOT activo"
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
                 WHERE t.\"versionBase\" > {desde} AND t.activo"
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
             WHERE t.\"version\" > {desde}"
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
    // La carga inicial se reporta por su nombre: el usuario debe VER que
    // esta corrida trajo el catálogo entero del territorio (16 847
    // renglones en la v39 — un conteo que no se confunde con un diff).
    Ok(match version_local {
        None => ResultadoCatalogo::Cargada {
            version_base: version_remota,
            filas: novedades,
        },
        Some(_) => ResultadoCatalogo::Actualizada {
            version_base: version_remota,
            novedades,
        },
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

// =============================================================================
// LAS PUERTAS DE LA UI (PC-F-E.4) — estado por territorio, cola visible y
// conflictos con decisión asistida
// =============================================================================
// QUÉ HACE: las tres lecturas/escrituras que la página de sincronización
// necesita, con la MISMA disciplina de la casa (la página y la prueba usan
// las mismas puertas que el motor — sin caminos paralelos):
//
//   estado()           — la foto completa para pintar: identidad del equipo,
//                        la última corrida (sync.corridas), la cola pendiente
//                        (outbox/tombstones/adjuntos) y los conflictos sin
//                        resolver con AMBAS filas (el usuario decide con los
//                        datos a la vista, no a ciegas).
//   resolver_conflicto() — la DECISIÓN ASISTIDA del criterio de la sección:
//                        «mantener la ganadora» (el LWW ya decidió — solo se
//                        archiva la decisión) o «restaurar la perdedora» (la
//                        fila perdedora se reescribe como escritura NUEVA del
//                        usuario: captura ACTIVA, marca de AHORA — en la
//                        próxima corrida viaja y GANA por ser la más nueva,
//                        exactamente lo que S4 verificó con la reescritura).
//   lanzar_disparador() — el automático del diseño §9: tras SIDECAR_LISTO
//                        (nunca durante el arranque crítico), corridas
//                        periódicas con backoff; el mutex (try_lock) cumple
//                        «jamás una corrida automática mientras una vive» —
//                        el manual y el automático comparten la MISMA llave.
//
// POR QUÉ la restauración es una escritura NORMAL y no un UPDATE directo del
// motor: la decisión del usuario debe PROPAGARSE al territorio entero. Con
// captura activa el disparador de captura firma la fila con la marca de
// AHORA y el equipo LOCAL, la deja pendiente en el outbox, y la próxima
// corrida la empuja — el extremo remoto la compara por (marca, equipo) y la
// nueva marca GANA. El circuito completo (decisión → corrida → el territorio
// converge al valor elegido) es la evidencia del criterio de E.4.
//
// POR QUÉ «restaurar» también cubre el BORRADO perdedor: cuando el perdedor
// era un borrado (la fila resucitó más nueva en el otro extremo), el JSON
// perdedor trae la marca __borrada__ — restaurarlo es APLICAR ese borrado
// (DELETE con captura activa: el disparador deja el tombstone pendiente y
// retira el upsert). La UI lo pinta como «aplicar el borrado».
// =============================================================================

/// La última corrida registrada (sync.corridas) tal como la pinta la página:
/// las fechas como texto ISO (el PG las entrega en UTC) y los conteos como
/// el JSON chato que cerrar_corrida escribió — la página lo formatea.
#[derive(Debug, Clone, PartialEq)]
pub struct CorridaReciente {
    pub id: String,
    pub iniciada_en: String,
    pub fin_en: Option<String>,
    pub direcciones: String,
    pub conteos: String,
    pub error: Option<String>,
}

/// Una tabla con filas pendientes de empuje (la cola visible, por tabla).
#[derive(Debug, Clone, PartialEq)]
pub struct PendienteTabla {
    pub tabla: String,
    pub filas: u64,
}

/// Un conflicto sin resolver, con AMBAS filas completas como texto JSON (la
/// decisión asistida se toma con los datos a la vista).
#[derive(Debug, Clone, PartialEq)]
pub struct ConflictoPendiente {
    pub uuid: String,
    pub tabla: String,
    pub id_fila: String,
    pub detectado_en: String,
    pub fila_perdedora: String,
    pub fila_ganadora: String,
}

/// La foto completa del estado del sync del territorio — lo que
/// `sync_estado` entrega a la página.
#[derive(Debug, Clone, Default)]
pub struct EstadoSync {
    /// La identidad de equipo de ESTA instalación (sync.estado).
    pub equipo: String,
    /// La última corrida registrada (None si jamás se sincronizó).
    pub ultima_corrida: Option<CorridaReciente>,
    /// La cola de gestión pendiente de empuje, por tabla.
    pub pendientes: Vec<PendienteTabla>,
    /// Borrados pendientes de empuje (tombstones sin drenar).
    pub tombstones_pendientes: u64,
    /// Adjuntos esperando réplica a la nube (sync.adjuntos_pendientes).
    pub adjuntos_pendientes: u64,
    /// Los conflictos sin resolver (la decisión asistida de la página).
    pub conflictos: Vec<ConflictoPendiente>,
}

/** La foto completa para la página: identidad, última corrida, cola y
 *  conflictos — TODO por consultas de solo lectura contra la base local del
 *  perfil (el motor NO necesita el extremo remoto para pintar el estado). */
pub fn estado(pg_url_local: &str) -> Result<EstadoSync, String> {
    let dsn = analizar_dsn(pg_url_local)?;
    let mut cliente = ClientePg::conectar(&dsn, &dsn.base)?;
    cliente
        .consultar("SET TimeZone = 'UTC'")
        .map_err(|fallo| fallo.to_string())?;

    // La identidad de equipo de la instalación (la que desempata el LWW).
    let equipo = cliente
        .consultar("SELECT valor FROM sync.estado WHERE clave = 'equipo_id'")
        .map_err(|fallo| fallo.to_string())?
        .filas
        .first()
        .and_then(|fila| fila.first().cloned())
        .flatten()
        .unwrap_or_default();

    // La última corrida: la traza auditable (una corrida que ni conectó
    // también está — la red caída ES un resultado, lección de E.3).
    let ultima_corrida = cliente
        .consultar(
            "SELECT id::text, iniciada_en::text, fin_en::text, direcciones, \
             conteos::text, error FROM sync.corridas ORDER BY id DESC LIMIT 1",
        )
        .map_err(|fallo| fallo.to_string())?
        .filas
        .first()
        .map(|fila| CorridaReciente {
            id: fila.first().cloned().flatten().unwrap_or_default(),
            iniciada_en: fila.get(1).cloned().flatten().unwrap_or_default(),
            fin_en: fila.get(2).cloned().flatten(),
            direcciones: fila.get(3).cloned().flatten().unwrap_or_default(),
            conteos: fila.get(4).cloned().flatten().unwrap_or_default(),
            error: fila.get(5).cloned().flatten(),
        });
    cliente.terminar();

    // La cola visible y los conflictos: contra la puerta de consulta del
    // esquema (la MISMA que la prueba de E.2 — sin caminos paralelos).
    let pendientes = crate::sync_esquema::consultar(
        pg_url_local,
        "SELECT tabla, count(*)::text FROM sync.outbox WHERE NOT drenado \
         GROUP BY tabla ORDER BY tabla",
    )?
    .into_iter()
    .map(|fila| PendienteTabla {
        tabla: fila.first().cloned().flatten().unwrap_or_default(),
        filas: fila
            .get(1)
            .cloned()
            .flatten()
            .and_then(|texto| texto.parse().ok())
            .unwrap_or(0),
    })
    .collect();
    let tombstones_pendientes = crate::sync_esquema::consultar(
        pg_url_local,
        "SELECT count(*)::text FROM sync.tombstones WHERE NOT drenado",
    )?
    .first()
    .and_then(|fila| fila.first().cloned())
    .flatten()
    .and_then(|texto| texto.parse().ok())
    .unwrap_or(0);
    let adjuntos_pendientes = crate::sync_esquema::consultar(
        pg_url_local,
        "SELECT count(*)::text FROM sync.adjuntos_pendientes",
    )?
    .first()
    .and_then(|fila| fila.first().cloned())
    .flatten()
    .and_then(|texto| texto.parse().ok())
    .unwrap_or(0);
    let conflictos = crate::sync_esquema::consultar(
        pg_url_local,
        "SELECT uuid::text, tabla, id_fila, detectado_en::text, \
         fila_perdedora::text, fila_ganadora::text \
         FROM sync.conflictos WHERE NOT resuelto ORDER BY detectado_en",
    )?
    .into_iter()
    .map(|fila| ConflictoPendiente {
        uuid: fila.first().cloned().flatten().unwrap_or_default(),
        tabla: fila.get(1).cloned().flatten().unwrap_or_default(),
        id_fila: fila.get(2).cloned().flatten().unwrap_or_default(),
        detectado_en: fila.get(3).cloned().flatten().unwrap_or_default(),
        fila_perdedora: fila.get(4).cloned().flatten().unwrap_or_default(),
        fila_ganadora: fila.get(5).cloned().flatten().unwrap_or_default(),
    })
    .collect();

    Ok(EstadoSync {
        equipo,
        ultima_corrida,
        pendientes,
        tombstones_pendientes,
        adjuntos_pendientes,
        conflictos,
    })
}

/// La decisión del usuario sobre un conflicto (la «asistida» de la página:
/// el usuario ve ambas filas y elige — el motor ejecuta su elección).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DecisionConflicto {
    /// El LWW ya decidió y el usuario lo confirma: la fila queda como está,
    /// el conflicto se marca resuelto. Nada viaja.
    MantenerGanadora,
    /// El usuario decide que el PERDEDOR era lo correcto: la fila perdedora
    /// se reescribe como escritura NUEVA (captura activa → marca de AHORA)
    /// y en la próxima corrida GANA en todo el territorio por ser la más
    /// nueva. Si el perdedor era un borrado, se APLICA el borrado.
    RestaurarPerdedora,
}

/** Valida la FORMA de un uuid (8-4-4-4-12 hex) antes de dejarlo llegar al
 *  SQL — el uuid viene de la página y jamás se interpola sin más. */
fn uuid_valido(uuid: &str) -> bool {
    let bytes = uuid.as_bytes();
    bytes.len() == 36
        && [8, 13, 18, 23].iter().all(|pos| bytes[*pos] == b'-')
        && bytes
            .iter()
            .enumerate()
            .all(|(pos, byte)| [8, 13, 18, 23].contains(&pos) || byte.is_ascii_hexdigit())
}

/** Ejecuta la decisión del usuario sobre un conflicto, en UNA transacción:
 *  la escritura (si la hay) y el marcado del conflicto entran juntos — o la
 *  decisión completa queda o no queda nada. */
pub fn resolver_conflicto(
    pg_url_local: &str,
    uuid: &str,
    decision: DecisionConflicto,
) -> Result<(), String> {
    if !uuid_valido(uuid) {
        return Err("el identificador del conflicto no tiene forma de uuid".into());
    }
    let dsn = analizar_dsn(pg_url_local)?;
    let mut cliente = ClientePg::conectar(&dsn, &dsn.base)?;
    cliente
        .consultar("SET TimeZone = 'UTC'")
        .map_err(|fallo| fallo.to_string())?;

    // El conflicto a resolver (con SUS dos filas: la decisión se ejecuta con
    // los datos que la página mostró, no con una relectura del negocio).
    let fila_conflicto = cliente
        .consultar(&format!(
            "SELECT tabla, id_fila, fila_perdedora::text \
             FROM sync.conflictos WHERE uuid = {} AND NOT resuelto",
            entrecomillar_literal(uuid)?
        ))
        .map_err(|fallo| fallo.to_string())?
        .filas
        .first()
        .cloned()
        .ok_or_else(|| "el conflicto no existe o ya está resuelto".to_string())?;
    let tabla = fila_conflicto
        .first()
        .cloned()
        .flatten()
        .unwrap_or_default();
    let id_fila = fila_conflicto.get(1).cloned().flatten().unwrap_or_default();
    let perdedora = fila_conflicto.get(2).cloned().flatten().unwrap_or_default();

    let mut script = String::from("BEGIN;\n");
    match decision {
        DecisionConflicto::MantenerGanadora => {
            // La fila ya está como el LWW decidió — la decisión del usuario
            // solo archiva el conflicto (nada viaja: es la confirmación).
            script.push_str(&format!(
                "UPDATE sync.conflictos SET resuelto = true WHERE uuid = {};\n",
                entrecomillar_literal(uuid)?
            ));
        }
        DecisionConflicto::RestaurarPerdedora => {
            // La marca del borrado perdedor es BOOLEANA («__borrada__»: true
            // — la clave, no un valor textual): la detección mira la CLAVE,
            // que la forma la produce el propio motor.
            if perdedora.contains("\"__borrada__\"") {
                // El perdedor era un BORRADO: restaurarlo es aplicarlo (con
                // captura ACTIVA: el disparador deja el tombstone pendiente
                // y retira el upsert de la fila — viaja como cualquier
                // borrado del usuario).
                script.push_str(&format!(
                    "DELETE FROM {} WHERE \"id\" = {};\n",
                    tabla,
                    entrecomillar_literal(&id_fila)?
                ));
            } else {
                // La fila perdedora COMPLETA como escritura nueva: el upsert
                // canónico del motor (jsonb_populate_record castéa los
                // tipos) pero CON captura activa — la firma el PG de ahora.
                // La tabla ya es del conjunto (la produjo el propio motor).
                let mut cache = HashMap::new();
                let columnas = columnas_de(&mut cliente, &mut cache, &tabla)?;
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
                     DELETE FROM sync.tombstones WHERE tabla = {} AND id_fila = {};\n",
                    tabla,
                    lista.join(", "),
                    lista.join(", "),
                    tabla,
                    entrecomillar_literal(&perdedora)?,
                    sets.join(", "),
                    entrecomillar_literal(&tabla)?,
                    entrecomillar_literal(&id_fila)?
                ));
            }
            script.push_str(&format!(
                "UPDATE sync.conflictos SET resuelto = true WHERE uuid = {};\n",
                entrecomillar_literal(uuid)?
            ));
        }
    }
    script.push_str("COMMIT;");
    cliente
        .consultar(&script)
        .map_err(|fallo| fallo.to_string())?;
    cliente.terminar();
    Ok(())
}

impl ResumenCorrida {
    /// El resumen en una línea legible (lo que «Sincronizar ahora» pinta al
    /// terminar): los conteos por canal con sus nombres en español.
    pub fn a_texto(&self) -> String {
        let mut partes = vec![
            format!(
                "gestión: {} aplicadas, {} omitidas, {} conflictos",
                self.gestion.aplicadas, self.gestion.omitidas, self.gestion.conflictos
            ),
            format!("borrados: {}", self.gestion_tombstones),
            format!(
                "controlobra: {} aplicadas, {} omitidas, {} conflictos",
                self.controlobra.aplicadas, self.controlobra.omitidas, self.controlobra.conflictos
            ),
        ];
        match &self.catalogo {
            Some(ResultadoCatalogo::SinBase) => {
                partes.push("catálogo: sin base todavía (nace con la carga del operador)".into())
            }
            Some(ResultadoCatalogo::AlDia { servidor }) => {
                partes.push(format!("catálogo: al día (versión {servidor})"))
            }
            Some(ResultadoCatalogo::Actualizada {
                version_base,
                novedades,
            }) => partes.push(format!(
                "catálogo: actualizado a la versión {version_base} ({novedades} novedades)"
            )),
            Some(ResultadoCatalogo::Cargada {
                version_base,
                filas,
            }) => partes.push(format!(
                "catálogo: PRIMERA CARGA a la versión {version_base} ({filas} filas)"
            )),
            None => {}
        }
        partes.push(format!(
            "adjuntos: {} subidas, {} pendientes, {} errores",
            self.adjuntos.subidas, self.adjuntos.pendientes, self.adjuntos.errores
        ));
        partes.join(" · ")
    }
}

// =============================================================================
// EL DISPARADOR AUTOMÁTICO (diseño §9) — corridas periódicas tras
// SIDECAR_LISTO, con backoff y sin solapes
// =============================================================================

/// La política de esperas del disparador (§9: «espera posterior a
/// SIDECAR_LISTO, jamás durante el arranque crítico; backoff entre
/// corridas»). Los valores de producto; las pruebas inyectan milisegundos.
#[derive(Debug, Clone)]
pub struct ConfigDisparador {
    /// La espera tras SIDECAR_LISTO antes de la PRIMERA corrida (el arranque
    /// crítico ya terminó — el runtime sirve; no competir con él por la base).
    pub primera_espera: std::time::Duration,
    /// La espera entre corridas cuando la anterior TERMINÓ BIEN.
    pub intervalo_exito: std::time::Duration,
    /// La primera espera de backoff tras un fallo (con red caída, la corrida
    /// falla rápido por conexión — reintentar antes que con éxito no duele).
    pub espera_inicial_fallo: std::time::Duration,
    /// El tope del backoff (la espera nunca pasa de aquí).
    pub tope_fallo: std::time::Duration,
}

impl Default for ConfigDisparador {
    fn default() -> Self {
        Self {
            primera_espera: std::time::Duration::from_secs(30),
            intervalo_exito: std::time::Duration::from_secs(5 * 60),
            espera_inicial_fallo: std::time::Duration::from_secs(60),
            tope_fallo: std::time::Duration::from_secs(15 * 60),
        }
    }
}

/// La espera que sigue a una corrida, según cómo le fue (la función pura que
/// las unitarias fijan): 0 fallos → el intervalo de éxito; n fallos →
/// inicial × 2^(n-1) con tope (60 s, 2 min, 4 min, 8 min, 15, 15…).
fn proxima_espera(cfg: &ConfigDisparador, fallos_consecutivos: u32) -> std::time::Duration {
    if fallos_consecutivos == 0 {
        return cfg.intervalo_exito;
    }
    let factores = (fallos_consecutivos - 1).min(16); // a partir de 2^16 el tope manda igual
    let espera = cfg.espera_inicial_fallo.saturating_mul(1u32 << factores);
    espera.min(cfg.tope_fallo)
}

/// El disparador automático: un hilo con su cancelación (cooperativa: el
/// bucle la consulta entre tramos de sueño y ANTES de cada corrida — una
/// corrida ya en vuelo termina con sus propios topes, nunca se aborta a
//  mitad, que es justo lo que la transacción por lote hace atómico).
pub struct DisparadorSync {
    cancelacion: std::sync::Arc<std::sync::atomic::AtomicBool>,
    hilo: Option<std::thread::JoinHandle<()>>,
}

impl DisparadorSync {
    /// Lanza el bucle automático. La `llave` es la MISMA del «Sincronizar
    /// ahora» (try_lock: si el usuario corre una manual, la automática de
    /// ESA vuelta se salta — «jamás una corrida automática mientras una
    /// vive», §9) — la creación de la llave es del caller (la cáscara la
    /// guarda en su estado y el comando manual la comparte).
    pub fn lanzar(
        cfg_sync: ConfigSync,
        politica: ConfigDisparador,
        llave: std::sync::Arc<std::sync::Mutex<()>>,
    ) -> Self {
        let cancelacion = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let bandera = cancelacion.clone();
        let hilo = std::thread::spawn(move || {
            // La espera posterior a SIDECAR_LISTO: dormida por tramos con
            // consulta de cancelación (la conmutación de territorio no
            // espera al disparador — lo cancela y este muere solo).
            if dormir_cancelable(politica.primera_espera, &bandera) {
                return;
            }
            let mut fallos: u32 = 0;
            loop {
                // El try_lock es TODO el mutex de §9: si el manual vive (o
                // una corrida anterior no soltó), esta vuelta se salta sin
                // error — la próxima vuelve a intentar.
                if let Ok(_toma) = llave.try_lock() {
                    match sincronizar(&cfg_sync) {
                        Ok(_) => fallos = 0,
                        Err(_) => fallos += 1,
                    }
                }
                if dormir_cancelable(proxima_espera(&politica, fallos), &bandera) {
                    return;
                }
            }
        });
        Self {
            cancelacion,
            hilo: Some(hilo),
        }
    }

    /** Cancela el bucle (cooperativo) y espera su hilo — el cierre limpio
     *  de la cáscara; la conmutación usa solo la cancelación sin join. */
    pub fn detener(mut self) {
        self.cancelacion
            .store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(hilo) = self.hilo.take() {
            let _ = hilo.join();
        }
    }

    /** La bandera de cancelación (para cancelar SIN esperar el hilo — la
     *  conmutación de territorio: el disparador viejo muere solo y el nuevo
     *  no solapa corridas porque comparten la llave). */
    pub fn cancelacion(&self) -> std::sync::Arc<std::sync::atomic::AtomicBool> {
        self.cancelacion.clone()
    }

    /** ¿El bucle sigue vivo? (false = cancelado o nunca lanzado — lo que la
     *  página pinta como «sincronización automática: apagada»). */
    pub fn cancelado(&self) -> bool {
        self.cancelacion.load(std::sync::atomic::Ordering::Relaxed)
    }
}

impl Drop for DisparadorSync {
    fn drop(&mut self) {
        // Nadie debería olvidar un disparador vivo: al soltarlo sin detener
        // (un early return de la cáscara), la cancelación cooperativa apaga
        // el bucle en su próximo tramo de sueño — el hilo muere solo.
        self.cancelacion
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/** Duerme el total por tramos consultando la cancelación: true = cancelado
 *  (terminar YA), false = el total transcurrió. */
fn dormir_cancelable(
    total: std::time::Duration,
    cancelacion: &std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> bool {
    let tramo = std::time::Duration::from_millis(100);
    let mut restante = total;
    while restante > std::time::Duration::ZERO {
        if cancelacion.load(std::sync::atomic::Ordering::Relaxed) {
            return true;
        }
        let paso = tramo.min(restante);
        std::thread::sleep(paso);
        restante -= paso;
    }
    cancelacion.load(std::sync::atomic::Ordering::Relaxed)
}

/// Arma la ConfigSync de UNA corrida desde el perfil activo (la ÚNICA forma
/// de armado — el comando manual y el disparador usan la MISMA pieza, sin
/// caminos paralelos): la base local del perfil, SU extremo remoto si lo
/// tiene, el almacén de adjuntos del territorio y las credenciales de la
/// nube SOLO si el perfil las pidió (adjuntos_nube — la nube jamás se pide
/// por defecto).
pub fn config_del_perfil(
    dir_config: &std::path::Path,
    perfil: &crate::perfiles::Perfil,
) -> ConfigSync {
    ConfigSync {
        pg_url_local: perfil.url_base.clone(),
        pg_url_remota: perfil.endpoint_neon.clone().unwrap_or_default(),
        dir_adjuntos: dir_adjuntos_del_territorio(dir_config, &perfil.url_base),
        cloudinary: if perfil.adjuntos_nube {
            perfil.cloudinary.clone()
        } else {
            None
        },
    }
}

/// El almacén de adjuntos del territorio: la MISMA carpeta que el sidecar
/// fija por perfil (D.4: <config>/adjuntos/<territorio>, con el nombre salido
/// de la MISMA URL de la base) — si la URL no trae un nombre de base apto,
/// no hay almacén (el motor del canal de adjuntos lo trata como canal
/// desconectado, igual que el sidecar).
pub fn dir_adjuntos_del_territorio(
    dir_config: &std::path::Path,
    pg_url: &str,
) -> Option<std::path::PathBuf> {
    // La base EXPLÍCITA de la URL — NO el relleno por defecto del DSN (que
    // ponnía el nombre del usuario): sin base en la URL, el sidecar tampoco
    // pone almacén, y aquí se replica SU decisión exacta.
    let despues_de_autoridad = pg_url.split('@').next_back()?;
    let camino = despues_de_autoridad.split(['?', '#']).next()?;
    let base = camino.rsplit_once('/')?.1;
    // La MISMA forma que el sidecar exige (territorioDeUrl): el nombre de la
    // base, en minúsculas/dígitos/guiones — los nombres de base del
    // territorio la cumplen (isla_juventud, cayo_largo…).
    let apto = !base.is_empty()
        && base.len() <= 63
        && base
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
    if apto {
        Some(dir_config.join("adjuntos").join(base))
    } else {
        None
    }
}

// ---------- pruebas unitarias (las puras; las de comportamiento son tests/) ----

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_backoff_del_disparador_dobla_y_tiene_tope() {
        let politica = ConfigDisparador {
            primera_espera: std::time::Duration::from_secs(30),
            intervalo_exito: std::time::Duration::from_secs(300),
            espera_inicial_fallo: std::time::Duration::from_secs(60),
            tope_fallo: std::time::Duration::from_secs(900),
        };
        // El éxito vuelve al intervalo de siempre (§9: backoff solo al fallo).
        assert_eq!(
            proxima_espera(&politica, 0),
            std::time::Duration::from_secs(300)
        );
        // El fallo dobla: 60 s, 2 min, 4 min, 8 min…
        assert_eq!(
            proxima_espera(&politica, 1),
            std::time::Duration::from_secs(60)
        );
        assert_eq!(
            proxima_espera(&politica, 2),
            std::time::Duration::from_secs(120)
        );
        assert_eq!(
            proxima_espera(&politica, 3),
            std::time::Duration::from_secs(240)
        );
        assert_eq!(
            proxima_espera(&politica, 4),
            std::time::Duration::from_secs(480)
        );
        // …y nunca pasa del tope (15 min), por muchos fallos que se acumulen.
        assert_eq!(
            proxima_espera(&politica, 5),
            std::time::Duration::from_secs(900)
        );
        assert_eq!(
            proxima_espera(&politica, 50),
            std::time::Duration::from_secs(900)
        );
        // El tope menor que la inicial se respeta igual (la configuración
        // de pruebas usa topes chicos: el mínimo manda).
        let corta = ConfigDisparador {
            tope_fallo: std::time::Duration::from_secs(10),
            ..politica.clone()
        };
        assert_eq!(
            proxima_espera(&corta, 1),
            std::time::Duration::from_secs(10)
        );
    }

    #[test]
    fn el_uuid_del_conflicto_se_valida_antes_del_sql() {
        assert!(uuid_valido("c080d7bc-2321-46a7-91e8-997a3ffd2903"));
        // La forma exacta 8-4-4-4-12 hex: todo lo demás se rechaza ANTES de
        // llegar al SQL (el uuid viene de la página — nunca se interpola
        // sin validar, aunque vaya entrecomillado).
        assert!(!uuid_valido("c080d7bc-2321-46a7-91e8-997a3ffd290")); // 11 al final
        assert!(!uuid_valido("c080d7bc232146a791e8997a3ffd2903")); // sin guiones
        assert!(!uuid_valido("c080d7bc-2321-46a7-91e8-997a3ffd29g3")); // no hex
        assert!(!uuid_valido("'; DROP TABLE sync.conflictos; --")); // inyección
        assert!(!uuid_valido(""));
    }

    #[test]
    fn el_almacen_de_adjuntos_sigue_la_misma_forma_del_sidecar() {
        let config = std::path::Path::new("/config");
        // La base del territorio, tal cual el sidecar la acepta.
        assert_eq!(
            dir_adjuntos_del_territorio(config, "postgresql://suite@127.0.0.1:5432/isla_juventud"),
            Some(config.join("adjuntos").join("isla_juventud"))
        );
        // Mayúsculas, puntos o vacío: sin almacén (el canal de adjuntos lo
        // trata como desconectado — la MISMA decisión del sidecar, D.4).
        assert_eq!(
            dir_adjuntos_del_territorio(config, "postgresql://suite@127.0.0.1:5432/Isla.Juventud"),
            None
        );
        assert_eq!(
            dir_adjuntos_del_territorio(config, "postgresql://suite@127.0.0.1:5432/"),
            None
        );
    }

    #[test]
    fn el_resumen_en_texto_nombra_los_canales_en_espanol() {
        let resumen = ResumenCorrida {
            gestion: ConteoCanal {
                enviadas: 4,
                aplicadas: 3,
                omitidas: 1,
                conflictos: 2,
            },
            gestion_tombstones: 1,
            controlobra: ConteoCanal {
                enviadas: 5,
                aplicadas: 5,
                omitidas: 0,
                conflictos: 0,
            },
            catalogo: Some(ResultadoCatalogo::Actualizada {
                version_base: 4,
                novedades: 12,
            }),
            adjuntos: ConteoAdjuntos {
                pendientes: 1,
                subidas: 2,
                errores: 0,
            },
        };
        let texto = resumen.a_texto();
        assert!(
            texto.contains("gestión: 3 aplicadas"),
            "el texto no nombra la gestión: {texto}"
        );
        assert!(
            texto.contains("borrados: 1"),
            "el texto no nombra los borrados: {texto}"
        );
        assert!(
            texto.contains("catálogo: actualizado a la versión 4 (12 novedades)"),
            "el texto no nombra el catálogo: {texto}"
        );
        assert!(
            texto.contains("adjuntos: 2 subidas"),
            "el texto no nombra los adjuntos: {texto}"
        );
        // El catálogo sin base (el hallazgo de E.3: las tablas nacen en E.5).
        let sin_base = ResumenCorrida {
            catalogo: Some(ResultadoCatalogo::SinBase),
            ..ResumenCorrida::default()
        };
        assert!(sin_base.a_texto().contains("sin base todavía"));
    }

    #[test]
    fn la_config_del_perfil_respeta_la_bandera_de_la_nube() {
        // Las URLs de prueba JAMÁS llevan credencial inline (directriz 2: el
        // job «secretos» caza el patrón usuario:clave@ — y con razón). Esta
        // prueba verifica el ARMADO, no la conexión: la forma sin credencial
        // es la que debe transportar.
        let mut perfil = crate::perfiles::Perfil {
            id: "isla-de-la-juventud".into(),
            nombre: "Isla de la Juventud".into(),
            url_base: "postgresql://suite@127.0.0.1:5432/isla_juventud".into(),
            endpoint_neon: Some(
                "postgresql://ep-prueba.aws.neon.tech/neondb?sslmode=require".into(),
            ),
            adjuntos_nube: false,
            cloudinary: Some(CredencialesNube {
                nube: "nube-de-prueba".into(),
                clave_api: "clave".into(),
                secreto_api: "secreto".into(),
            }),
            creado_en: "2027-01-02T00:00:00Z".into(),
            activado_en: None,
        };
        let config = std::path::Path::new("/config");
        // La nube APAGADA jamás viaja en la ConfigSync aunque haya credenciales
        // (la decisión diferida de D.4: la nube no se pide por defecto).
        let cfg = config_del_perfil(config, &perfil);
        assert_eq!(cfg.pg_url_remota, perfil.endpoint_neon.clone().unwrap());
        assert_eq!(cfg.cloudinary, None);
        assert_eq!(
            cfg.dir_adjuntos,
            Some(config.join("adjuntos").join("isla_juventud"))
        );
        // Encendida: las credenciales del perfil viajan.
        perfil.adjuntos_nube = true;
        assert!(config_del_perfil(config, &perfil).cloudinary.is_some());
        // Sin extremo remoto: la URL remota queda vacía (el comando de la
        // cáscara lo traduce a «sin extremo configurado» ANTES de correr).
        perfil.endpoint_neon = None;
        assert_eq!(config_del_perfil(config, &perfil).pg_url_remota, "");
    }
}
