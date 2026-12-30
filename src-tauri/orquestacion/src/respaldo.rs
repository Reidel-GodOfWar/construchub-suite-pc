// =============================================================================
// RESPALDO Y RESTAURACIÓN DEL TERRITORIO — PC-F-D.3
// =============================================================================
// QUÉ HACE: el volcado del dato de un territorio a UN ARCHIVO con SHA-256 y
// su restauración verificada — el patrón F-0.3 del original (dump con
// sha256 + prueba de restauración) aplicado a la base local del perfil:
//
//   respaldar(pg_url, directorio) — vuelca TODAS las tablas de datos de la
//       base del territorio (las BASE TABLE de information_schema, salvo
//       `_prisma_migrations` — el esquema lo recrea D.1 con las migraciones
//       del pin; el respaldo es del DATO) por `COPY … TO STDOUT` en formato
//       texto (una fila por línea, escapes de PG — una fila JAMÁS contiene
//       salto de línea crudo) y lo escribe atómico con permiso de usuario
//       (0600: el dato trae correos y hashes) y su SHA-256 al pie.
//   restaurar(pg_url, ruta) — verifica el SHA-256 del archivo (un respaldo
//       corrupto NO se restaura), y en UNA TRANSACCIÓN: TRUNCATE de las
//       tablas del respaldo + COPY … FROM STDIN de cada una en ORDEN
//       TOPOLÓGICO de sus FK (la tabla referenciada antes que la que la
//       referencia — «account» antes que «user» fallaría) + setval de las
//       secuencias (el pin no trae ninguna — verificado; la sección las
//       cubre por si una ventana futura del pin las agrega). Si cualquier
//       COPY no inserta EXACTAMENTE las filas que el archivo dice, la
//       transacción se revierte: o entra el respaldo entero o no entra nada.
//   verificar(ruta) — el SHA-256 y la forma del archivo, sin tocar base
//       alguna (lo usa la página para pintar la lista con estado).
//   listar(directorio) — los archivos *.respaldo del directorio con su
//       verificación (la página de respaldo de la cáscara).
//   contar_filas(pg_url) — el conteo por tabla del territorio: el estado
//       actual para la pantalla, y la verificación independiente de la
//       prueba de aceptación (el criterio de la sección: «respaldo →
//       restaurar → contar»).
//
// EL FORMATO DEL ARCHIVO (documentado — quien lo reciba sabe leerlo):
//
//   construchub-respaldo v1
//   territorio: isla_juventud
//   fecha: 2026-12-30T14:03:11Z
//   tabla: auth.plataforma_account        ← en orden topológico de FK
//   2                                      ← filas que siguen
//   <fila COPY texto>                      ← una por línea
//   …
//   secuencia: public.seq_ejemplo 42 t     ← solo si el pin trae secuencias
//   fin
//   sha256: <64 hex>                       ← resumen de TODO lo de arriba
//
// POR QUÉ COPY del propio protocolo y no pg_dump: la línea de binarios
// pineada en B.3 (zonky) NO trae pg_dump (verificado en su espique) — el
// producto no tiene herramienta de volcado más que la que este motor lleva.
// COPY en formato texto es el volcado canónico de PG: el MISMO servidor
// serializa y deserializa (tipos, NULL como \N, escapes) — la fidelidad la
// da el propio PostgreSQL, no un traductor nuestro.
//
// POR QUÉ el SHA-256 a mano (sha256.rs): el motor es std puro (PC-F-C.2) y
// el resumen se necesita en LOS DOS extremos (crear y restaurar) dentro del
// propio paso — los vectores de NIST fijan que la implementación es exacta.
//
// CONVENCIONES DE LA SUITE que respeta:
//   - ADR-0002/0003: el respaldo es del territorio LOCAL — analizar_dsn
//     aplica la guarda anti-Neon (una URL de Neon se rechaza: el dato del
//     escritorio respalda el escritorio, la sincronización es otra fase).
//   - Directriz 2: el archivo se escribe 0600 (contiene correos y hashes) y
//     atómico (tmp+rename — el patrón de secretos.json y perfiles.json).
//   - ADR-0004: nada de esto toca el original — el respaldo LEE la base del
//     territorio y escribe un archivo local del usuario.
//   - Errores como String: estos fallos los pinta la PÁGINA de respaldo (no
//     son fallos del arranque — no entran al mapeo de diagnostico.rs); el
//     diagnóstico en español con la causa real es lo que el usuario lee.
// =============================================================================
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::perfiles::ahora_iso;
use crate::protocolo_pg::{analizar_dsn, entrecomillar_identificador, ClientePg};
use crate::sha256::{a_hex, sha256};

// ---------- el resumen que viaja a la cáscara -----------------------------------

/// Lo que toda operación de respaldo devuelve (y lo que la página pinta):
/// la identidad del archivo, su contenido en números y su SHA-256.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumenRespaldo {
    /// Ruta completa del archivo (respaldar la construye; verificar la lee).
    pub ruta: PathBuf,
    /// Territorio (nombre de la base del perfil) que el respaldo capturó.
    pub territorio: String,
    /// Fecha ISO del momento del respaldo (el sello del archivo).
    pub fecha: String,
    /// Cantidad de tablas capturadas.
    pub tablas: usize,
    /// Total de filas capturadas (la suma de todas las tablas).
    pub filas: u64,
    /// SHA-256 del contenido (hex minúscula, 64 caracteres).
    pub sha256: String,
}

// ---------- las piezas del archivo (serialización y análisis) --------------------

/** Una tabla calificada de la base: (esquema, nombre) — la unidad del
 *  inventario, de las FKs y del orden topológico. */
type TablaId = (String, String);

/// Una tabla del respaldo: su nombre calificado y SUS FILAS tal cual COPY
/// las trajo (formato texto — una línea por fila, ya sin el salto final).
#[derive(Debug, Clone, PartialEq, Eq)]
struct TablaRespaldo {
    esquema: String,
    nombre: String,
    filas: Vec<String>,
}

/// Una secuencia del respaldo (el pin no trae ninguna — verificado en la
/// sección; la pieza existe porque una ventana futura del pin podría
/// agregarlas y el respaldo no puede quedarse ciego ese día).
#[derive(Debug, Clone, PartialEq, Eq)]
struct SecuenciaRespaldo {
    esquema: String,
    nombre: String,
    /// Último valor entregado (pg_sequences.last_value).
    ultimo_valor: i64,
    /// ¿La secuencia ya entregó ese valor? (el tercer argumento de setval).
    llamada: bool,
}

/// El archivo de respaldo entero, ya analizado (o a punto de serializarse).
#[derive(Debug, Clone, PartialEq, Eq)]
struct ArchivoRespaldo {
    territorio: String,
    fecha: String,
    tablas: Vec<TablaRespaldo>,
    secuencias: Vec<SecuenciaRespaldo>,
}

impl ArchivoRespaldo {
    /// Total de filas de todas las tablas (el número del resumen).
    fn total_filas(&self) -> u64 {
        self.tablas.iter().map(|t| t.filas.len() as u64).sum()
    }
}

/** La primera línea del archivo — la marca de la versión del formato: quien
 *  reciba un respaldo sabe qué gramática sigue. */
const MARCA: &str = "construchub-respaldo v1";

/** La extensión de los archivos de respaldo (la lista de la página y el
 *  nombre que respaldar construye). */
const EXTENSION: &str = "respaldo";

/** Serializa el archivo y devuelve (contenido, sha256): el contenido es TODO
 *  lo que se escribe antes de la línea del resumen; el SHA-256 cubre ese
 *  contenido byte a byte. Las filas COPY texto jamás traen salto crudo —
 *  una línea del archivo ES una fila, sin ambigüedad. */
fn serializar(archivo: &ArchivoRespaldo) -> (String, String) {
    let mut contenido = String::new();
    contenido.push_str(MARCA);
    contenido.push('\n');
    contenido.push_str(&format!("territorio: {}\n", archivo.territorio));
    contenido.push_str(&format!("fecha: {}\n", archivo.fecha));
    for tabla in &archivo.tablas {
        contenido.push_str(&format!(
            "tabla: {}.{}\n{}\n",
            tabla.esquema,
            tabla.nombre,
            tabla.filas.len()
        ));
        for fila in &tabla.filas {
            contenido.push_str(fila);
            contenido.push('\n');
        }
    }
    for secuencia in &archivo.secuencias {
        contenido.push_str(&format!(
            "secuencia: {}.{} {} {}\n",
            secuencia.esquema,
            secuencia.nombre,
            secuencia.ultimo_valor,
            if secuencia.llamada { "t" } else { "f" }
        ));
    }
    contenido.push_str("fin\n");
    let resumen = a_hex(&sha256(contenido.as_bytes()));
    (contenido, resumen)
}

/** Analiza el contenido de un archivo (SIN verificar el SHA — quien verifica
 *  lo hace aparte, quien restaura verifica primero): la gramática exacta que
 *  serializar escribe, con el diagnóstico en español citando la línea. */
fn analizar_contenido(contenido: &str) -> Result<ArchivoRespaldo, String> {
    let mut lineas = contenido.lines();
    let primera = lineas.next().ok_or("el archivo de respaldo está vacío")?;
    if primera != MARCA {
        return Err(format!(
            "la primera línea no es la marca «{MARCA}»: «{primera}» — ¿es un respaldo de este \
             producto?"
        ));
    }
    let mut territorio = None;
    let mut fecha = None;
    let mut tablas: Vec<TablaRespaldo> = Vec::new();
    let mut secuencias: Vec<SecuenciaRespaldo> = Vec::new();
    // El cursor de estado: ¿qué sección se está leyendo? (cabecera → tablas
    // → secuencias → fin). Las filas de COPY se consumen por conteo — nunca
    // se interpretan: son datos opacos que vuelven tal cual al servidor.
    enum Seccion {
        Cabecera,
        Tablas,
        Secuencias,
    }
    let mut seccion = Seccion::Cabecera;
    let mut restantes = 0usize; // filas que faltan por leer de la tabla actual
    for linea in lineas {
        match seccion {
            Seccion::Cabecera => {
                if let Some(valor) = linea.strip_prefix("territorio: ") {
                    territorio = Some(valor.to_string());
                } else if let Some(valor) = linea.strip_prefix("fecha: ") {
                    fecha = Some(valor.to_string());
                } else if linea.starts_with("tabla: ") {
                    if territorio.is_none() || fecha.is_none() {
                        return Err("la cabecera del respaldo no trae territorio y fecha".into());
                    }
                    let (esquema, nombre) =
                        partir_calificado(linea.strip_prefix("tabla: ").unwrap_or_default())?;
                    tablas.push(TablaRespaldo {
                        esquema,
                        nombre,
                        filas: Vec::new(),
                    });
                    seccion = Seccion::Tablas;
                    // La primera cuenta de filas llega en la PRÓXIMA línea:
                    // el bucle la consumirá con el estado ya en Tablas y
                    // restantes en 0 — el conteo de la tabla recién abierta.
                    restantes = 0;
                    continue;
                } else {
                    return Err(format!("línea inesperada en la cabecera: «{linea}»"));
                }
            }
            Seccion::Tablas => {
                if restantes > 0 {
                    // Una fila de COPY: opaca, tal cual al final del vector.
                    if let Some(ultima) = tablas.last_mut() {
                        ultima.filas.push(linea.to_string());
                    }
                    restantes -= 1;
                } else {
                    // No hay filas pendientes: o el conteo de la tabla
                    // recién abierta, o otra tabla, o el paso a secuencias.
                    if let Some(texto) = linea.strip_prefix("tabla: ") {
                        let (esquema, nombre) = partir_calificado(texto)?;
                        tablas.push(TablaRespaldo {
                            esquema,
                            nombre,
                            filas: Vec::new(),
                        });
                        restantes = 0;
                    } else if let Some(texto) = linea.strip_prefix("secuencia: ") {
                        let mut piezas = texto.split(' ');
                        let (esquema, nombre) =
                            partir_calificado(piezas.next().unwrap_or_default())?;
                        let ultimo_valor = piezas
                            .next()
                            .and_then(|n| n.parse().ok())
                            .ok_or("la secuencia del respaldo no trae su último valor")?;
                        let llamada = match piezas.next() {
                            Some("t") => true,
                            Some("f") => false,
                            _ => return Err("la secuencia del respaldo no trae su bandera".into()),
                        };
                        secuencias.push(SecuenciaRespaldo {
                            esquema,
                            nombre,
                            ultimo_valor,
                            llamada,
                        });
                    } else if linea == "fin" {
                        seccion = Seccion::Secuencias;
                    } else {
                        // El conteo de la tabla abierta (o de la primera).
                        let conteo: usize = linea.parse().map_err(|_| {
                            format!("el conteo de filas no es un número: «{linea}»")
                        })?;
                        restantes = conteo;
                        let con_filas = tablas.last().is_some_and(|t| t.filas.is_empty());
                        if !con_filas {
                            return Err(format!("el conteo «{linea}» llegó sin una tabla abierta"));
                        }
                    }
                }
            }
            Seccion::Secuencias => {
                if linea != "fin" {
                    return Err(format!("contenido tras el «fin»: «{linea}»"));
                }
            }
        }
    }
    // El «fin» es obligatorio (la gramática cierra el contenido antes del
    // SHA — sin él, el archivo está truncado a medias).
    if !matches!(seccion, Seccion::Secuencias) {
        return Err("el archivo termina antes de su «fin» — está truncado".into());
    }
    if restantes > 0 {
        return Err("el archivo termina a mitad de las filas de una tabla".into());
    }
    Ok(ArchivoRespaldo {
        territorio: territorio.ok_or("el respaldo no trae el territorio")?,
        fecha: fecha.ok_or("el respaldo no trae la fecha")?,
        tablas,
        secuencias,
    })
}

/** Parte «esquema.tabla» en sus dos piezas (los nombres de PG no llevan
 *  punto interno — el punto ES el separador; ambas partes obligatorias). */
fn partir_calificado(texto: &str) -> Result<(String, String), String> {
    texto
        .split_once('.')
        .map(|(esquema, nombre)| (esquema.to_string(), nombre.to_string()))
        .filter(|(esquema, nombre)| !esquema.is_empty() && !nombre.is_empty())
        .ok_or_else(|| format!("el nombre calificado está roto: «{texto}»"))
}

/** Divide el texto completo del archivo en (contenido, sha_del_archivo):
 *  la ÚLTIMA línea «sha256: …» cierra el archivo; todo lo anterior es el
 *  contenido que el resumen cubre. */
fn partir_contenido_y_sha(texto: &str) -> Result<(&str, &str), String> {
    let linea_sha = texto
        .lines()
        .last()
        .ok_or("el archivo de respaldo está vacío")?;
    let sha = linea_sha
        .strip_prefix("sha256: ")
        .ok_or("el archivo no termina con su línea «sha256: …» — está truncado o corrupto")?;
    if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!(
            "el SHA-256 del archivo no tiene su forma de 64 hex: «{sha}»"
        ));
    }
    // El contenido es TODO menos esa última línea (sin su salto final).
    let hasta = texto.len().saturating_sub(linea_sha.len() + 1); // +1: el '\n' que la precede
    Ok((&texto[..hasta], sha))
}

// ---------- el inventario de la base (tablas, FKs, secuencias) -------------------

/** Las tablas de DATOS de la base del territorio: las BASE TABLE de
 *  information_schema (esquemas del dominio — auth, construchub, precons,
 *  controlobra, public…), SIN `_prisma_migrations` (el esquema lo recrea el
 *  paso D.1 con las migraciones del pin: es infraestructura, no dato del
 *  usuario) y en orden (esquema, tabla) — el orden determinista que hace
 *  que DOS respaldos de la misma base sean el MISMO archivo byte a byte. */
pub(crate) fn tablas_de_la_base(cliente: &mut ClientePg) -> Result<Vec<(String, String)>, String> {
    let respuesta = cliente
        .consultar(
            "SELECT table_schema, table_name FROM information_schema.tables \
             WHERE table_type = 'BASE TABLE' \
             AND table_schema NOT IN ('pg_catalog', 'information_schema') \
             AND table_name <> '_prisma_migrations' \
             ORDER BY table_schema, table_name",
        )
        .map_err(|error| format!("no se pudo listar las tablas del territorio: {error}"))?;
    let mut tablas = Vec::new();
    for fila in respuesta.filas {
        let (Some(esquema), Some(nombre)) = (
            fila.first().cloned().flatten(),
            fila.get(1).cloned().flatten(),
        ) else {
            return Err("el listado de tablas llegó incompleto".into());
        };
        tablas.push((esquema, nombre));
    }
    Ok(tablas)
}

/** Las FKs de la base: (tabla, tabla_referenciada) por pg_constraint — la
 *  materia prima del orden topológico de la restauración. */
pub(crate) fn fks_de_la_base(cliente: &mut ClientePg) -> Result<Vec<(TablaId, TablaId)>, String> {
    let respuesta = cliente
        .consultar(
            "SELECT ns.nspname, cl.relname, rns.nspname, rcl.relname \
             FROM pg_constraint con \
             JOIN pg_class cl ON cl.oid = con.conrelid \
             JOIN pg_namespace ns ON ns.oid = cl.relnamespace \
             JOIN pg_class rcl ON rcl.oid = con.confrelid \
             JOIN pg_namespace rns ON rns.oid = rcl.relnamespace \
             WHERE con.contype = 'f' AND con.conparentid = 0",
        )
        .map_err(|error| {
            format!("no se pudo listar las llaves foráneas del territorio: {error}")
        })?;
    let mut fks = Vec::new();
    for fila in respuesta.filas {
        let valores: Vec<String> = fila
            .iter()
            .map(|celda| celda.clone().unwrap_or_default())
            .collect();
        if valores.len() != 4 {
            return Err("el listado de llaves foráneas llegó incompleto".into());
        }
        fks.push((
            (valores[0].clone(), valores[1].clone()),
            (valores[2].clone(), valores[3].clone()),
        ));
    }
    Ok(fks)
}

/** Ordena las tablas para la restauración: la tabla REFERENCIADA antes que
 *  la que la referencia (Kahn, con desempate por nombre — determinista).
 *  Las FKs autorreferenciadas no ordenan nada (la fila padre y la hija
 *  comparten tabla; el pin no trae ninguna — verificado en la sección — y
 *  si una ventana futura las agregara con dato desordenado, el COPY fallaría
 *  con el diagnóstico del servidor, no en silencio). Un ciclo entre tablas
 *  distintas es un error explícito: no hay orden posible. */
pub(crate) fn orden_topologico(
    tablas: &[(String, String)],
    fks: &[(TablaId, TablaId)],
) -> Result<Vec<(String, String)>, String> {
    let conocidas: HashSet<_> = tablas.iter().cloned().collect();
    // Aristas referenciada → dependiente (deduplicadas: varias FKs entre el
    // mismo par cuentan UNA vez para el grado).
    let mut aristas: HashMap<(String, String), HashSet<(String, String)>> = HashMap::new();
    for ((esq, tab), (r_esq, r_tab)) in fks {
        let dependiente = (esq.clone(), tab.clone());
        let referenciada = (r_esq.clone(), r_tab.clone());
        // Solo las que conectan tablas del respaldo (una FK hacia afuera —
        // no existe hoy — no ordena nada aquí) y nunca la autoreferencia.
        if dependiente != referenciada
            && conocidas.contains(&dependiente)
            && conocidas.contains(&referenciada)
        {
            aristas.entry(referenciada).or_default().insert(dependiente);
        }
    }
    // Grado de entrada = cuántas referencias espera cada tabla.
    let mut grado: HashMap<(String, String), usize> = HashMap::new();
    for tabla in tablas {
        grado.insert(tabla.clone(), 0);
    }
    for dependientes in aristas.values() {
        for dependiente in dependientes {
            *grado.entry(dependiente.clone()).or_default() += 1;
        }
    }
    // Kahn: empezar por grado 0 (en orden de nombre), ir liberando.
    let mut ordenadas: Vec<(String, String)> = Vec::with_capacity(tablas.len());
    let mut listas: Vec<(String, String)> = tablas.to_vec();
    listas.sort();
    let mut pendientes: Vec<(String, String)> = listas
        .iter()
        .filter(|t| grado.get(*t).copied().unwrap_or(0) == 0)
        .cloned()
        .collect();
    while let Some(tabla) = pendientes.pop() {
        ordenadas.push(tabla.clone());
        if let Some(dependientes) = aristas.get(&tabla) {
            for dependiente in dependientes {
                if let Some(entrada) = grado.get_mut(dependiente) {
                    *entrada -= 1;
                    if *entrada == 0 {
                        pendientes.push(dependiente.clone());
                    }
                }
            }
        }
    }
    if ordenadas.len() != tablas.len() {
        return Err(
            "el esquema tiene un ciclo de llaves foráneas entre sus tablas — no existe orden de \
             restauración posible; plantearlo como adenda (el pin actual no tiene ciclos: esto \
             sería un cambio de esquema del original)"
                .into(),
        );
    }
    Ok(ordenadas)
}

/** Las secuencias de la base: hoy vacío en el pin (los ids son de texto),
 *  mañana — si una ventana del pin agrega columnas seriales — el respaldo
 *  ya las captura y restaura. Los NOMBRES salen de pg_sequences (que filtra
 *  las del sistema); el VALOR y su bandera se leen de la secuencia MISMA
 *  («SELECT last_value, is_called FROM …»: pg_sequences no expone is_called,
 *  y la bandera importa — setval(ultimo, false) entrega el valor OTRA VEZ,
 *  setval(ultimo, true) entrega el siguiente). */
fn secuencias_de_la_base(cliente: &mut ClientePg) -> Result<Vec<SecuenciaRespaldo>, String> {
    let nombres = cliente
        .consultar(
            "SELECT schemaname, sequencename FROM pg_sequences \
             WHERE schemaname NOT IN ('pg_catalog', 'information_schema') \
             AND last_value IS NOT NULL",
        )
        .map_err(|error| format!("no se pudo listar las secuencias del territorio: {error}"))?;
    let mut secuencias = Vec::new();
    for fila in nombres.filas {
        let (Some(esquema), Some(nombre)) = (
            fila.first().cloned().flatten(),
            fila.get(1).cloned().flatten(),
        ) else {
            return Err("el listado de secuencias llegó incompleto".into());
        };
        // El estado de la secuencia, de ella misma.
        let estado = cliente
            .consultar(&format!(
                "SELECT last_value, is_called FROM {}",
                calificado(&esquema, &nombre)?
            ))
            .map_err(|error| {
                format!("no se pudo leer el estado de la secuencia {esquema}.{nombre}: {error}")
            })?;
        let valores: Vec<String> = estado
            .filas
            .first()
            .ok_or("la secuencia no reportó su estado")?
            .iter()
            .map(|celda| celda.clone().unwrap_or_default())
            .collect();
        if valores.len() != 2 {
            return Err("el estado de la secuencia llegó incompleto".into());
        }
        secuencias.push(SecuenciaRespaldo {
            esquema,
            nombre,
            ultimo_valor: valores[0].parse().map_err(|_| {
                format!(
                    "el último valor de la secuencia no es un número: «{}»",
                    valores[0]
                )
            })?,
            llamada: valores[1] == "t",
        });
    }
    Ok(secuencias)
}

/** El nombre calificado y entrecomillado de una tabla para el SQL (la forma
 *  canónica de PG — nada de lo que venga del nombre escapa del identificador). */
fn calificado(esquema: &str, tabla: &str) -> Result<String, String> {
    Ok(format!(
        "{}.{}",
        entrecomillar_identificador(esquema)?,
        entrecomillar_identificador(tabla)?
    ))
}

/** La fecha compacta para el nombre del archivo: «YYYYMMDD-HHMMSS» de la
 *  MISMA hora ISO que sella el contenido (una sola fuente de la fecha). */
fn fecha_archivo() -> String {
    let compacta = ahora_iso().replace(['-', ':'], "");
    // «20261230T140311Z» → fecha y hora separadas por un guion.
    format!("{}-{}", &compacta[..8], &compacta[9..15])
}

/** La escritura atómica con permiso de usuario: tmp + rename + 0600 en POSIX
 *  — el MISMO patrón de perfiles.json y semilla-<base>.json (el respaldo
 *  trae correos y hashes de contraseñas: es dato sensible del usuario). */
fn escribir_atomico(ruta: &Path, texto: &str) -> Result<(), String> {
    let temporal = ruta.with_extension(format!("tmp-{}", std::process::id()));
    std::fs::write(&temporal, texto.as_bytes())
        .map_err(|fallo| format!("no se pudo escribir el respaldo: {fallo}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Err(fallo) =
            std::fs::set_permissions(&temporal, std::fs::Permissions::from_mode(0o600))
        {
            let _ = std::fs::remove_file(&temporal);
            return Err(format!("no se pudo fijar el permiso del respaldo: {fallo}"));
        }
    }
    std::fs::rename(&temporal, ruta)
        .map_err(|fallo| format!("no se pudo instalar el respaldo: {fallo}"))
}

// ---------- las operaciones públicas ---------------------------------------------

/// El conteo de filas POR TABLA del territorio (ordenadas por nombre): el
/// estado actual del dato para la pantalla — y la verificación independiente
/// de la prueba de aceptación («respaldo → restaurar → contar»).
pub fn contar_filas(pg_url: &str) -> Result<Vec<(String, u64)>, String> {
    let dsn = analizar_dsn(pg_url)?;
    let mut cliente = ClientePg::conectar(&dsn, &dsn.base)?;
    let tablas = tablas_de_la_base(&mut cliente)?;
    let mut conteo = Vec::with_capacity(tablas.len());
    for (esquema, nombre) in &tablas {
        let sql = format!("SELECT COUNT(*) FROM {}", calificado(esquema, nombre)?);
        let respuesta = cliente
            .consultar(&sql)
            .map_err(|error| format!("no se pudo contar la tabla {esquema}.{nombre}: {error}"))?;
        let total = respuesta
            .filas
            .first()
            .and_then(|fila| fila.first())
            .and_then(|celda| celda.as_ref())
            .and_then(|texto| texto.parse().ok())
            .ok_or("el COUNT llegó sin su número")?;
        conteo.push((format!("{esquema}.{nombre}"), total));
    }
    cliente.terminar();
    Ok(conteo)
}

/// Vuelca la base del territorio a UN archivo nuevo en `directorio` y
/// devuelve su resumen (ruta, tablas, filas, SHA-256). El nombre del archivo
/// lo decide AQUÍ (respaldo-<territorio>-<fecha>.respaldo, con sufijo -2/-3
/// si el segundo corrió en el mismo segundo): la página no inventa nombres.
pub fn respaldar(pg_url: &str, directorio: &Path) -> Result<ResumenRespaldo, String> {
    let dsn = analizar_dsn(pg_url)?;
    std::fs::create_dir_all(directorio)
        .map_err(|fallo| format!("no se pudo crear la carpeta de respaldos: {fallo}"))?;
    let mut cliente = ClientePg::conectar(&dsn, &dsn.base)?;

    // 1. El inventario y el orden de restauración (el archivo se escribe en
    //    orden topológico: quien restaura sigue el archivo sin reordenar).
    let tablas = tablas_de_la_base(&mut cliente)?;
    if tablas.is_empty() {
        return Err(format!(
            "la base «{}» no tiene tablas de datos — ¿se aplicaron las migraciones? (PC-F-D.1)",
            dsn.base
        ));
    }
    let fks = fks_de_la_base(&mut cliente)?;
    let orden = orden_topologico(&tablas, &fks)?;
    let secuencias = secuencias_de_la_base(&mut cliente)?;

    // 2. El volcado tabla por tabla: COPY en formato texto, las filas como
    //    líneas, y el CONTEO CRUZADO — las líneas que el cliente vio contra
    //    el «COPY n» que el servidor reportó. Si no coinciden, el respaldo
    //    no se escribe (un volcado a medias no es un respaldo).
    let mut tablas_respaldo = Vec::with_capacity(orden.len());
    for (esquema, nombre) in &orden {
        let sql = format!(
            "COPY {} TO STDOUT WITH (FORMAT text)",
            calificado(esquema, nombre)?
        );
        let mut bytes = Vec::new();
        let del_servidor = cliente
            .copiar_a(&sql, &mut bytes)
            .map_err(|error| format!("no se pudo volcar la tabla {esquema}.{nombre}: {error}"))?;
        let texto =
            String::from_utf8(bytes).map_err(|_| "el volcado trajo bytes que no son UTF-8")?;
        // El flujo termina cada fila con '\n': las líneas son las filas (y
        // el último '\n' no genera una fila fantasma — lines() lo descarta).
        let filas: Vec<String> = texto.lines().map(|fila| fila.to_string()).collect();
        if filas.len() as u64 != del_servidor {
            return Err(format!(
                "el volcado de {esquema}.{nombre} contó {} líneas y el servidor reportó {del_servidor} \
                 filas — el respaldo no se escribe a medias",
                filas.len()
            ));
        }
        tablas_respaldo.push(TablaRespaldo {
            esquema: esquema.clone(),
            nombre: nombre.clone(),
            filas,
        });
    }
    cliente.terminar();

    // 3. El archivo: contenido + SHA-256 al pie, escrito atómico y 0600.
    let archivo = ArchivoRespaldo {
        territorio: dsn.base.clone(),
        fecha: ahora_iso(),
        tablas: tablas_respaldo,
        secuencias,
    };
    let (contenido, resumen) = serializar(&archivo);
    // El nombre: fecha compacta y sufijo si el segundo ya tuvo su respaldo.
    let mut nombre = format!("respaldo-{}-{}.{}", dsn.base, fecha_archivo(), EXTENSION);
    let mut sufijo = 2;
    while directorio.join(&nombre).exists() {
        nombre = format!(
            "respaldo-{}-{}-{}.{}",
            dsn.base,
            fecha_archivo(),
            sufijo,
            EXTENSION
        );
        sufijo += 1;
    }
    let ruta = directorio.join(&nombre);
    escribir_atomico(&ruta, &format!("{contenido}sha256: {resumen}\n"))?;

    // Los números ANTES de mover las piezas al resumen (el struct se
    // desarma campo a campo: territorio y fecha viajan, el resto se cuenta).
    let tablas = archivo.tablas.len();
    let filas = archivo.total_filas();
    Ok(ResumenRespaldo {
        ruta,
        territorio: archivo.territorio,
        fecha: archivo.fecha,
        tablas,
        filas,
        sha256: resumen,
    })
}

/// Lee un archivo de respaldo y verifica SU SHA-256 (sin tocar base alguna):
/// la puerta de la página para pintar la lista con estado y de la prueba de
/// aceptación para confirmar que el archivo del disco es el que se creó.
pub fn verificar(ruta: &Path) -> Result<ResumenRespaldo, String> {
    let texto = std::fs::read_to_string(ruta)
        .map_err(|fallo| format!("no se pudo leer el respaldo ({}): {fallo}", ruta.display()))?;
    let (contenido, sha_archivo) = partir_contenido_y_sha(&texto)?;
    let sha_calculado = a_hex(&sha256(contenido.as_bytes()));
    if sha_calculado != sha_archivo.to_lowercase() {
        return Err(format!(
            "el SHA-256 del archivo NO cuadra: el archivo dice «{sha_archivo}» y su contenido \
             resume «{sha_calculado}» — se corrompió o fue editado; NO se restaura"
        ));
    }
    let archivo = analizar_contenido(contenido)?;
    // Los números antes de mover los campos (misma forma que respaldar).
    let tablas = archivo.tablas.len();
    let filas = archivo.total_filas();
    Ok(ResumenRespaldo {
        ruta: ruta.to_path_buf(),
        territorio: archivo.territorio,
        fecha: archivo.fecha,
        tablas,
        filas,
        sha256: sha_calculado,
    })
}

/// Restaura un respaldo verificado en la base del territorio: SHA-256 al
/// entrar, TRUNCATE de las tablas del respaldo + COPY de cada una en su
/// orden (el del archivo — topológico) + setval de las secuencias, TODO en
/// una transacción, y el conteo cruzado de cada COPY contra el archivo.
/// O entra el respaldo entero o no entra nada.
pub fn restaurar(pg_url: &str, ruta: &Path) -> Result<ResumenRespaldo, String> {
    // 1. El archivo dice lo que es (SHA + gramática) ANTES de tocar la base.
    let resumen = verificar(ruta)?;
    let texto = std::fs::read_to_string(ruta).map_err(|fallo| {
        format!(
            "no se pudo re leer el respaldo ({}): {fallo}",
            ruta.display()
        )
    })?;
    let (contenido, _) = partir_contenido_y_sha(&texto)?;
    let archivo = analizar_contenido(contenido)?;

    // 2. La transacción: TRUNCATE del conjunto (una sola sentencia — el
    //    conjunto se vacía atómico), COPY por tabla en el orden del archivo,
    //    setval de las secuencias, COMMIT. Cualquier fallo: ROLLBACK.
    let dsn = analizar_dsn(pg_url)?;
    let mut cliente = ClientePg::conectar(&dsn, &dsn.base)?;
    let resultado = (|| -> Result<(), String> {
        cliente
            .consultar("BEGIN")
            // PC-F-E.3: la restauración es una escritura del MOTOR (el dato
            // viene del RESPALDO del propio territorio, no de la suite): la
            // captura del sync se apaga en ESTA transacción para que lo
            // restaurado no quede «pendiente de sincronizar» (el outbox del
            // respaldo se restaura como parte del dato, con sus marcas). En
            // una base sin esquema sync la variable es solo un GUC huérfano:
            // ningún disparador la lee y no pasa nada.
            .and_then(|_| cliente.consultar("SET LOCAL sync.captura = 'off'"))
            .map_err(|e| format!("no se pudo abrir la transacción de restauración: {e}"))?;
        // TRUNCATE del conjunto entero: el orden no importa (es un conjunto),
        // y sin CASCADE — si una tabla ajena al respaldo la referenciara, el
        // error del servidor lo dice (mejor ruidoso que truncar de más).
        let lista = archivo
            .tablas
            .iter()
            .map(|t| calificado(&t.esquema, &t.nombre))
            .collect::<Result<Vec<_>, _>>()?;
        cliente
            .consultar(&format!("TRUNCATE TABLE {}", lista.join(", ")))
            .map_err(|e| format!("no se pudo vaciar las tablas del territorio: {e}"))?;
        // El COPY de cada tabla: el conteo del archivo contra el «COPY n».
        for tabla in &archivo.tablas {
            let sql = format!(
                "COPY {} FROM STDIN WITH (FORMAT text)",
                calificado(&tabla.esquema, &tabla.nombre)?
            );
            let insertadas = cliente.copiar_desde(&sql, &tabla.filas).map_err(|e| {
                format!(
                    "no se pudo restaurar la tabla {}.{}: {e}",
                    tabla.esquema, tabla.nombre
                )
            })?;
            if insertadas != tabla.filas.len() as u64 {
                return Err(format!(
                    "la restauración de {}.{} insertó {insertadas} filas y el respaldo trae {} — \
                     el respaldo no cuadra consigo mismo",
                    tabla.esquema,
                    tabla.nombre,
                    tabla.filas.len()
                ));
            }
        }
        // Las secuencias (hoy ninguna en el pin — la pieza viaja lista).
        for secuencia in &archivo.secuencias {
            let calificada = calificado(&secuencia.esquema, &secuencia.nombre)?;
            cliente
                .consultar(&format!(
                    "SELECT setval('{calificada}', {}, {})",
                    secuencia.ultimo_valor, secuencia.llamada
                ))
                .map_err(|e| {
                    format!(
                        "no se pudo restaurar la secuencia {}.{}: {e}",
                        secuencia.esquema, secuencia.nombre
                    )
                })?;
        }
        cliente
            .consultar("COMMIT")
            .map_err(|e| format!("no se pudo confirmar la restauración: {e}"))?;
        Ok(())
    })();
    if let Err(detalle) = resultado {
        // ROLLBACK de cortesía (la conexión quedó en reposo tras el error —
        // la lección de D.1); si hasta esto falla, terminar() y la transacción
        // aborta sola en el servidor. La base queda COMO ESTABA.
        let _ = cliente.consultar("ROLLBACK");
        cliente.terminar();
        return Err(detalle);
    }
    cliente.terminar();
    Ok(resumen)
}

/// Los archivos *.respaldo de un directorio con su verificación, del más
/// nuevo al más viejo (la fecha vive en el nombre): la lista de la página.
/// Los corruptos viajan con su error — la página los pinta como están.
pub fn listar(directorio: &Path) -> Vec<(String, Result<ResumenRespaldo, String>)> {
    let mut entradas: Vec<String> = match std::fs::read_dir(directorio) {
        Ok(iter) => iter
            .flatten()
            .filter(|entrada| {
                entrada
                    .path()
                    .extension()
                    .is_some_and(|ext| ext == EXTENSION)
            })
            .map(|entrada| entrada.file_name().to_string_lossy().into_owned())
            .collect(),
        Err(_) => Vec::new(), // sin carpeta: sin respaldos (la página crea la primera)
    };
    // Del más nuevo al más viejo: la fecha del nombre ordena lexicográfica.
    entradas.sort();
    entradas.reverse();
    entradas
        .into_iter()
        .map(|nombre| {
            let verificacion = verificar(&directorio.join(&nombre));
            (nombre, verificacion)
        })
        .collect()
}

// ---------- pruebas unitarias (std puro, sin PostgreSQL) -------------------------
#[cfg(test)]
mod pruebas {
    use super::*;

    /// Un archivo mínimo de prueba con DOS tablas y sus filas (datos de
    /// fixture: jamás accedieron a base alguna).
    fn archivo_prueba() -> ArchivoRespaldo {
        ArchivoRespaldo {
            territorio: "isla_juventud".into(),
            fecha: "2026-12-30T14:03:11Z".into(),
            tablas: vec![
                TablaRespaldo {
                    esquema: "auth".into(),
                    nombre: "plataforma_user".into(),
                    filas: vec![
                        "00112233-usuario\tAdministrador\tt".into(),
                        "otra-fila\tcon\\ttab-escapado\t\\N".into(),
                    ],
                },
                TablaRespaldo {
                    esquema: "construchub".into(),
                    nombre: "obras".into(),
                    filas: vec![], // tabla vacía: cero filas es un caso válido
                },
            ],
            secuencias: vec![SecuenciaRespaldo {
                esquema: "public".into(),
                nombre: "seq_prueba".into(),
                ultimo_valor: 42,
                llamada: true,
            }],
        }
    }

    #[test]
    fn serializar_y_analizar_es_idempotente() {
        let (contenido, sha) = serializar(&archivo_prueba());
        // La gramática: marca, cabecera, tablas con conteo, secuencias, fin.
        assert!(contenido.starts_with("construchub-respaldo v1\n"));
        assert!(contenido.contains("territorio: isla_juventud\n"));
        assert!(contenido.contains("tabla: auth.plataforma_user\n2\n"));
        assert!(contenido.contains("tabla: construchub.obras\n0\n"));
        assert!(contenido.contains("secuencia: public.seq_prueba 42 t\n"));
        assert!(contenido.ends_with("fin\n"));
        assert_eq!(sha.len(), 64);
        // El análisis del contenido reproduce el archivo EXACTO.
        let analizado = analizar_contenido(&contenido).unwrap();
        assert_eq!(analizado, archivo_prueba());
        assert_eq!(analizado.total_filas(), 2);
    }

    #[test]
    fn el_sha_cubre_el_contenido_y_partir_lo_respeta() {
        let (contenido, sha) = serializar(&archivo_prueba());
        let texto = format!("{contenido}sha256: {sha}\n");
        let (contenido_leido, sha_leido) = partir_contenido_y_sha(&texto).unwrap();
        assert_eq!(contenido_leido, contenido.as_str());
        assert_eq!(sha_leido, sha);
        // Un archivo SIN la línea final: truncado, diagnóstico claro.
        assert!(partir_contenido_y_sha(&contenido).is_err());
    }

    #[test]
    fn verificar_rechaza_un_archivo_editado() {
        // El archivo bueno verifica; el editado (UN byte de una fila) NO.
        let dir = std::env::temp_dir().join(format!(
            "respaldo-verificar-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let (contenido, sha) = serializar(&archivo_prueba());
        let ruta = dir.join("prueba.respaldo");
        std::fs::write(&ruta, format!("{contenido}sha256: {sha}\n")).unwrap();
        assert!(verificar(&ruta).is_ok());

        let editado = contenido.replace("Administrador", "Administradora");
        assert_ne!(editado, contenido, "el fixture cambió de verdad");
        std::fs::write(&ruta, format!("{editado}sha256: {sha}\n")).unwrap();
        let fallo = verificar(&ruta).unwrap_err();
        assert!(
            fallo.contains("NO cuadra"),
            "el diagnóstico explica la corrupción: {fallo}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn analizar_rechaza_gramaticas_rotas() {
        // Sin marca.
        assert!(analizar_contenido("cualquier cosa\nfin\n").is_err());
        // Truncado antes del fin.
        let (contenido, _) = serializar(&archivo_prueba());
        let truncado = &contenido[..contenido.len() - 4]; // sin «fin\n»
        assert!(analizar_contenido(truncado).is_err());
        // Conteo que miente (dice 3, trae 2): las filas se acaban antes y el
        // «fin» llega como si fuera fila pendiente — el análisis lo caza.
        let mentiroso = contenido.replace(
            "tabla: auth.plataforma_user\n2\n",
            "tabla: auth.plataforma_user\n3\n",
        );
        assert!(analizar_contenido(&mentiroso).is_err());
    }

    #[test]
    fn el_orden_topologico_pone_la_referenciada_primero() {
        // account → user (la FK de la vida real): user PRIMERO.
        let tablas = vec![
            ("auth".to_string(), "plataforma_account".to_string()),
            ("auth".to_string(), "plataforma_user".to_string()),
            ("auth".to_string(), "plataforma_session".to_string()),
        ];
        let fks = vec![
            (
                ("auth".to_string(), "plataforma_account".to_string()),
                ("auth".to_string(), "plataforma_user".to_string()),
            ),
            (
                ("auth".to_string(), "plataforma_session".to_string()),
                ("auth".to_string(), "plataforma_user".to_string()),
            ),
        ];
        let orden = orden_topologico(&tablas, &fks).unwrap();
        let posicion = |nombre: &str| orden.iter().position(|(_, tabla)| tabla == nombre).unwrap();
        assert!(posicion("plataforma_user") < posicion("plataforma_account"));
        assert!(posicion("plataforma_user") < posicion("plataforma_session"));
        // Tres tablas salen (nada se pierde).
        assert_eq!(orden.len(), 3);
    }

    #[test]
    fn el_orden_topologico_rechaza_el_ciclo() {
        let tablas = vec![
            ("a".to_string(), "t1".to_string()),
            ("a".to_string(), "t2".to_string()),
        ];
        let fks = vec![
            (
                ("a".to_string(), "t1".to_string()),
                ("a".to_string(), "t2".to_string()),
            ),
            (
                ("a".to_string(), "t2".to_string()),
                ("a".to_string(), "t1".to_string()),
            ),
        ];
        let fallo = orden_topologico(&tablas, &fks).unwrap_err();
        assert!(
            fallo.contains("ciclo"),
            "el diagnóstico nombra la causa: {fallo}"
        );
    }

    #[test]
    fn la_autoreferencia_y_las_fk_ajenas_no_ordenan() {
        // Una FK de una tabla hacia sí misma no rompe el orden (la fila padre
        // y la hija comparten tabla — el pin no trae ninguna, pero el orden
        // no debe morir por ella); una FK hacia una tabla fuera del conjunto
        // tampoco (no existe hoy — defensa de forma).
        let tablas = vec![("a".to_string(), "arbol".to_string())];
        let fks = vec![
            (
                ("a".to_string(), "arbol".to_string()),
                ("a".to_string(), "arbol".to_string()),
            ),
            (
                ("a".to_string(), "arbol".to_string()),
                ("otro".to_string(), "esquema".to_string()),
            ),
        ];
        let orden = orden_topologico(&tablas, &fks).unwrap();
        assert_eq!(orden.len(), 1);
    }

    #[test]
    fn partir_calificado_exige_las_dos_partes() {
        assert_eq!(
            partir_calificado("auth.plataforma_user").unwrap(),
            ("auth".into(), "plataforma_user".into())
        );
        assert!(partir_calificado("solo-esquema").is_err());
        assert!(partir_calificado(".tabla").is_err());
        assert!(partir_calificado("esquema.").is_err());
    }

    #[test]
    fn la_fecha_de_archivo_es_compacta() {
        // «YYYYMMDD-HHMMSS»: 15 caracteres con el guion en el medio.
        let fecha = fecha_archivo();
        assert_eq!(fecha.len(), 15, "la fecha compacta: {fecha}");
        assert_eq!(fecha.as_bytes()[8], b'-', "el guion separa fecha y hora");
        assert!(
            fecha.bytes().all(|b| b.is_ascii_digit() || b == b'-'),
            "solo dígitos y el guion: {fecha}"
        );
    }

    #[test]
    fn el_calificado_entrecierra_esquema_y_tabla() {
        assert_eq!(
            calificado("auth", "plataforma_user").unwrap(),
            "\"auth\".\"plataforma_user\""
        );
        // Los nombres hostiles no escapan del identificador.
        assert_eq!(
            calificado("es\"quema", "ta\"bla").unwrap(),
            "\"es\"\"quema\".\"ta\"\"bla\""
        );
    }
}
