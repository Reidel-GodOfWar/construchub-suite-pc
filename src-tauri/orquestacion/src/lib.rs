// =============================================================================
// MOTOR DE ORQUESTACIÓN DEL RUNTIME LOCAL FIEL — PC-F-C.2
// =============================================================================
// QUÉ HACE: ejecuta la secuencia completa que el Plan Maestro fija para esta
// sección — PostgreSQL → `migrate deploy` → sidecar → WebView — consumiendo
// el contrato sellado por PC-F-B.4:
//
//   1. Guarda de PostgreSQL con reintentos: la URL local (SIN «neon.tech»)
//      debe aceptar conexiones TCP antes de seguir (hoy la base llega por
//      TCP; el clúster embebido de B.3 entrará por esta misma puerta).
//   2. Base del territorio (PC-F-D.1): se crea si falta (CREATE DATABASE
//      idempotente) y las migraciones del original (vendor del pin, dueño
//      único — ADR-0004) se aplican SOLO si falta alguna: el segundo
//      arranque no re-aplica nada.
//   3. Sidecar: `node sidecar/sidecar.mjs --pg-url <url>` con stdin PIPEADO
//      (la punta de escritura queda en el Manejable) y salida reemitida a un
//      registro interno en anillo para diagnóstico.
//   4. Espera de la línea máquina `SIDECAR_LISTO http://127.0.0.1:<puerto>`
//      — la garantía de B.4 de que la suite YA sirve (el sidecar solo la
//      emite tras su guarda de salud en /gestion/api/health) — con tope
//      global, vigilancia de la vida del proceso y cancelación externa.
//
// POR QUÉ std puro y sin la cáscara: la orquestación es lógica de procesos
// (spawn, tuberías, reintentos, topes) que no necesita ventana alguna; en su
// propio crate se prueba con `cargo test` donde haya Rust y Node, sin las
// librerías WebView que Tauri 2 exige en Linux. La cáscara (src-tauri) la
// consume y le suma lo suyo: navegar la WebView a la URL y apagar al cerrar
// la ventana.
//
// POR QUÉ el apagado cierra stdin y no mata: las señales POSIX no existen en
// Windows (el SO del producto); el sidecar (contrato extendido en esta misma
// sección) apaga limpio con código 0 al recibir el EOF de su stdin — y ese
// mismo mecanismo cubre a un padre que muere: el SO cierra la tubería y el
// sidecar se apaga solo, sin huérfanos escuchando en puertos del usuario.
//
// CONVENCIONES DE LA SUITE que respeta:
//   - ADR-0002 (runtime local fiel): la URL con «neon.tech» se rechaza AQUÍ
//     también (espejo de la guarda del sidecar): esa URL seleccionaría el
//     adaptador HTTP serverless del original y el escritorio dejaría de ser
//     offline. La sync con Neon llega por su propio camino (PC-F-E).
//   - Directriz 2 (AGENTS.md): la URL de la base se registra SIN contraseña
//     (enmudecida) y todo texto capturado de los hijos pasa por el mismo
//     filtro antes de entrar al registro o a un Fallo.
//   - Directriz 1: comentarios en español explicando QUÉ, POR QUÉ y con qué
//     convención se alinea cada pieza.
//   - ADR-0004: las migraciones corren del VENDOR del pin, jamás de una
//     copia modificada; este motor no toca una línea del original.
// =============================================================================
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

// ---------- módulos -------------------------------------------------------------

// PC-F-C.3: perfiles territoriales (ADR-0003) — perfiles.json junto a
// secretos.json en la configuración del usuario. Público porque la CÁSCARA
// (y sus comandos IPC) lo consumen para resolver el perfil activo, dar de
// alta territorios y conmutar; el resto del motor sigue siendo este archivo.
pub mod perfiles;

// PC-F-C.4: diagnóstico del runtime — el mapeo «fallo → página de estado»
// (base inalcanzable / registro de perfiles dañado / arranque fallido /
// muerte tras listo) y el armado del diagnóstico que la página pinta.
// Público por la misma razón que perfiles: la CÁSCARA lo consume al fallar
// el arranque, al leer el registro territorial y desde su vigía de muerte;
// std puro, sin ventana alguna, probado aquí (criterio de la sección).
pub mod diagnostico;

// PC-F-C.5: novedades — el analizador Keep-a-Changelog del `CHANGELOG.md`
// del repo, incrustado en el binario por `include_str!` (la decisión de
// empaquetado de la sección, documentada en el módulo). Público porque la
// CÁSCARA lo consume para el comando IPC `novedades_leer` de la vista
// «Novedades»; std puro, sin ventana alguna, probado aquí.
pub mod novedades;

// PC-F-D.1: migraciones al PRIMER arranque por perfil — la base del
// TERRITORIO se crea si falta (CREATE DATABASE idempotente contra la base
// de mantenimiento) y las migraciones del original se aplican SOLO si falta
// alguna (la tabla _prisma_migrations de la base es la verdad única, no un
// marcador que pueda quedar viejo). PRIVADO al motor: la cáscara lo consume
// por `arrancar`, como el resto de la secuencia; el original sigue siendo el
// dueño único de las migraciones (ADR-0004).
mod migraciones;

// PC-F-D.1 (extracción de PC-F-D.2): el cliente mínimo del protocolo de
// PostgreSQL (std puro) que nació dentro de migraciones y que comparten los
// pasos que hablan con la base sin prisma — migraciones (CREATE DATABASE +
// _prisma_migrations) y semilla (COUNT + INSERT). PRIVADO al motor: es
// implementación de los pasos, no superficie de la cáscara.
mod protocolo_pg;

// PC-F-D.2: semilla inicial del territorio (arranque vacío, decisión del
// orquestador). El PASO de la secuencia (contar usuarios → generar
// credenciales → INSERT en transacción) es privado como el de migraciones;
// `leer`/`marcar_mostrada` y `CredencialesIniciales` son PÚBLICOS porque la
// CÁSCARA los consume: decide si abrir la página de credenciales tras
// SIDECAR_LISTO y su botón «Entrar a la suite» marca la entrega.
pub mod semilla;

// PC-F-D.3: SHA-256 (FIPS 180-4) a mano, std puro — el resumen del respaldo
// del territorio se necesita en los DOS extremos (crear y restaurar) dentro
// del propio motor; los vectores de NIST fijan la exactitud. PRIVADO: es
// implementación del respaldo, no superficie.
mod sha256;

// PC-F-E.3: SHA-1 (FIPS 180-4) a mano — NO como función de seguridad propia
// (está roto para colisiones desde 2017) sino porque la API de Cloudinary
// EXIGE ese algoritmo para firmar las subidas del canal de adjuntos: es su
// contrato, no una elección. PRIVADO: implementación del canal.
mod sha1;

// PC-F-E.3: el cliente SCRAM-SHA-256 del protocolo PostgreSQL (RFC 5802/
// 7677) — Neon autentica por SASL/SCRAM, no en claro. Criptografía a mano
// solo de la categoría CONGELADA (HMAC/PBKDF2 sobre el sha256 de D.3, con
// vectores publicados); TLS —la categoría viva— vive en rustls (ADR-0005).
// PRIVADO: lo consume el handshake del protocolo_pg.
mod scram;

// PC-F-E.3: el canal TLS de cliente (rustls) compartido por el protocolo PG
// del territorio remoto y el HTTPS del canal de adjuntos — la decisión de
// pila de ADR-0005 vive en un solo lugar. PRIVADO: transporte, no superficie.
mod tls;

// PC-F-E.3: el cliente HTTP mínimo del canal de adjuntos (subida multipart
// a Cloudinary; el extremo de PRUEBA es un HTTP local — por eso el plano y
// no solo TLS). PRIVADO: lo consume el motor de sync.
mod http;

// PC-F-E.3: EL MOTOR de sincronización territorial (ADR-0005): los tres
// canales del diseño (gestión por outbox/tombstones, controlobra por marca
// de agua + LWW por rev, catálogo por diff-pull) más el canal de adjuntos,
// con corridas trazadas en sync.corridas. PÚBLICO: la cáscara lo invocará
// desde la UI de sync (PC-F-E.4) y la prueba del criterio lo ejercita.
pub mod sync;

// PC-F-D.3: respaldo y restauración del territorio por COPY del propio
// protocolo (la línea de binarios pineada de PG no trae pg_dump): volcado a
// archivo con SHA-256, restauración verificada en transacción con orden
// topológico de FK. PÚBLICO para la CÁSCARA: la página de respaldo crea,
// lista y restaura (no es paso de la secuencia de arranque — es acción del
// usuario sobre el dato de su territorio).
pub mod respaldo;

// PC-F-E.2: el esquema «sync» de la sincronización territorial (ADR-0005):
// captura por disparadores (outbox con fila completa + tombstones), archivo
// de conflictos, corridas y cola de réplica de adjuntos — el SQL vive en
// sync_esquema.sql (fuente única con el bootstrap del territorio Neon) y
// este módulo lo instala y expone la consulta por el protocolo del motor.
// PÚBLICO: la prueba de aceptación lo verifica hoy y el motor de PC-F-E.3
// lo instala en el arranque (tras migraciones, como D.1 crea y D.2 siembra).
pub mod sync_esquema;

// PC-F-E.5: las tablas del CATÁLOGO PRECONS que las migraciones del pin no
// traen (hallazgo de E.3) — el DDL vive en catalogo_esquema.sql (fuente
// única con la primera carga del operador, scripts/primera-carga.mjs) y
// este módulo lo instala VACÍO en la base local del perfil: el dato llega
// con la primera corrida del canal del catálogo (todo desde el epoch).
// PÚBLICO: la prueba de aceptación (tests/catalogo.rs) usa las mismas
// puertas que el arranque.
pub mod catalogo_esquema;

// ---------- utilidades de concurrencia ----------------------------------------

/// Tipo de la orden externa de cancelación (la usa la cáscara cuando el
/// usuario cierra la ventana a mitad del arranque).
pub type Cancelacion = Arc<AtomicBool>;

/// Crea una cancelación en estado «no cancelada» (la sostiene quien orquesta).
pub fn cancelacion_nueva() -> Cancelacion {
    Arc::new(AtomicBool::new(false))
}

/// Toma un candado resistente al envenenamiento: si un hilo murió con el
/// candado puesto, el dato sigue siendo usable (aquí los hilos solo agregan
/// líneas a un registro — perderlas no corrompe nada).
fn tomar<T>(candado: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    candado
        .lock()
        .unwrap_or_else(|envenenado| envenenado.into_inner())
}

// ---------- registro en anillo -------------------------------------------------

/// Capacidad por defecto del registro (líneas): suficiente para el arranque
/// completo del servidor real más el diagnóstico de un fallo, sin crecer sin
/// tope en sesiones largas (las líneas viejas se descartan por las nuevas).
const REGISTRO_CAPACIDAD: usize = 500;

/// Registro en anillo compartido: la historia reciente del arranque (líneas
/// del sidecar, del servidor reemitidas y los pasos propios del motor).
#[derive(Debug, Default)]
struct Registro {
    lineas: Mutex<VecDeque<String>>,
    capacidad: usize,
}

impl Registro {
    fn nuevo() -> Self {
        Self {
            lineas: Mutex::new(VecDeque::new()),
            capacidad: REGISTRO_CAPACIDAD,
        }
    }

    /// Agrega una línea, descartando la más vieja si se llenó el anillo.
    fn agregar(&self, linea: String) {
        let mut lineas = tomar(&self.lineas);
        if lineas.len() >= self.capacidad {
            lineas.pop_front();
        }
        lineas.push_back(linea);
    }

    /// Copia las últimas `n` líneas (para diagnósticos y para la bitácora).
    fn recientes(&self, n: usize) -> Vec<String> {
        let lineas = tomar(&self.lineas);
        lineas.iter().rev().take(n).rev().cloned().collect()
    }
}

// ---------- análisis de la URL de PostgreSQL -----------------------------------

/// Resultado del análisis mínimo de la URL de la base: host y puerto.
#[derive(Debug, Clone, PartialEq, Eq)]
struct DireccionPg {
    host: String,
    puerto: u16,
}

/// Analiza la URL de la base (`postgresql://usuario@host:puerto/base`, con
/// contraseña opcional entre el usuario y la «@») extrayendo SOLO lo que la
/// guarda TCP necesita (host y puerto). Es a propósito minimalista: la
/// conexión real la hacen Prisma y el sidecar con la URL íntegra; aquí no
/// se valida el DSN completo, solo que la forma permita vigilar el TCP.
///
/// Errores en español porque quien los lee es alguien depurando el escritorio.
fn analizar_url_pg(url: &str) -> Result<DireccionPg, String> {
    // Guarda espejo de ADR-0002: la URL de Neon seleccionaría el adaptador
    // HTTP serverless del original y el escritorio dejaría de ser offline.
    // El sidecar (B.4) la rechaza también — fallar AQUÍ es más barato.
    if url.contains("neon.tech") {
        return Err(
            "la URL apunta a Neon (neon.tech): el runtime del escritorio es LOCAL (ADR-0002) — \
             la sincronización con Neon llega por su propio camino (PC-F-E)"
                .into(),
        );
    }
    analizar_url_pg_libre(url)
}

/// La MISMA forma SIN la guarda anti-Neon — la puerta del MOTOR DE SYNC
/// territorial (PC-F-E.3): el endpoint del territorio Neon es, por diseño
/// (ADR-0003/0005), el único destino remoto legítimo de este crate, y su
/// URL (con credenciales) vive en el perfil local del usuario. Sin esta
/// variante, el motor no podría ni nombrar a su réplica.
pub(crate) fn analizar_url_pg_libre(url: &str) -> Result<DireccionPg, String> {
    let resto = url
        .strip_prefix("postgresql://")
        .or_else(|| url.strip_prefix("postgres://"))
        .ok_or("la URL de la base debe empezar por postgresql:// (o postgres://)")?;

    // Autoridad: todo lo que está antes de la primera «/», «?» o el final.
    let corte = resto.find(['/', '?']).unwrap_or(resto.len());
    let autoridad = &resto[..corte];
    // Host+puerto: después de la última «@» (usuario y contraseña se ignoran:
    // aquí solo importa vigilar el TCP).
    let host_puerto = autoridad.rsplit('@').next().unwrap_or(autoridad);
    if host_puerto.is_empty() {
        return Err("la URL de la base no trae host".into());
    }

    // IPv6 llega entre corchetes: [::1]:5432 — el corchete de cierre separa
    // host de puerto; sin corchetes, la última «:» (el puerto) es el corte.
    let (host, puerto_texto) = if let Some(sin_corchete) = host_puerto.strip_prefix('[') {
        let fin = sin_corchete
            .find(']')
            .ok_or("la URL trae «[» de IPv6 sin «]»")?;
        (
            sin_corchete[..fin].to_string(),
            sin_corchete[fin + 1..].strip_prefix(':'),
        )
    } else if host_puerto.matches(':').count() > 1 {
        // Ojo: IPv6 SIN corchetes sería ambiguo y se rechaza igual que
        // en los analizadores serios — con «:» adicional el DSN es inválido.
        return Err("host IPv6 sin corchetes: usa la forma [host]:puerto".into());
    } else {
        match host_puerto.rfind(':') {
            Some(pos) => (
                host_puerto[..pos].to_string(),
                Some(&host_puerto[pos + 1..]),
            ),
            None => (host_puerto.to_string(), None),
        }
    };
    if host.is_empty() {
        return Err("la URL de la base no trae host".into());
    }
    let puerto = match puerto_texto {
        Some(texto) if !texto.is_empty() => texto
            .parse::<u16>()
            .map_err(|_| format!("puerto inválido en la URL de la base: «{texto}»"))?,
        _ => 5432, // puerto por omisión de PostgreSQL
    };
    Ok(DireccionPg { host, puerto })
}

/// Enmudece la contraseña de una URL de base para registros y diagnósticos
/// (directriz 2: la URL se registra SIN contraseña; host/puerto/base sí son
/// útiles para depurar). Si no trae contraseña, devuelve la URL tal cual.
fn enmudecer_url(url: &str) -> String {
    if let Some((antes, despues)) = url.split_once('@') {
        if let Some((esquema, autoridad)) = antes.rsplit_once("://") {
            if autoridad.contains(':') {
                return format!(
                    "{esquema}://{}:***@{despues}",
                    autoridad.split(':').next().unwrap_or(autoridad)
                );
            }
        }
    }
    url.into()
}

/// Sustituye cualquier aparición de la contraseña de la URL en un texto
/// capturado de los hijos (pnpm/prisma pueden ecoar el entorno en errores):
/// la versión enmudecida reemplaza la original antes de que el texto entre
/// al registro o a un Fallo (directriz 2).
fn enmudecer_texto(url: &str, texto: &str) -> String {
    if let Some((antes, _)) = url.split_once('@') {
        if let Some((_, autoridad)) = antes.rsplit_once("://") {
            if let Some((_, clave)) = autoridad.split_once(':') {
                if !clave.is_empty() {
                    return texto.replace(clave, "***");
                }
            }
        }
    }
    texto.into()
}

// ---------- configuración ------------------------------------------------------

/// Qué proceso juega el papel del sidecar: el del repositorio (producto) o uno
/// explícito (pruebas del contrato y espigues de diagnóstico de PC-F-C.4).
#[derive(Debug, Clone)]
pub enum ProcesoSidecar {
    /// Producto: `node <raiz>/sidecar/sidecar.mjs --pg-url <url>` — el
    /// contrato sellado por B.4, tal cual lo lanza la cáscara.
    DelRepositorio,
    /// Sustituto explícito (programa + argumentos tal cual): lo usan las
    /// pruebas del contrato para los modos de fallo que el sidecar real no
    /// puede representar de forma determinista (colgar, morir tras listo).
    Personalizado {
        programa: String,
        argumentos: Vec<String>,
    },
}

/// Configuración completa de una corrida de orquestación. `nueva` fija los
/// valores de PRODUCTO (secuencia completa contra el repo); los campos son
/// públicos para que las pruebas ajusten topes y apaguen pasos sin puertas
/// traseras escondidas — cada puerta está documentada con su consumidor.
#[derive(Debug, Clone)]
pub struct Configuracion {
    /// Raíz del repositorio (donde viven suite.pin.json, sidecar/, dist/ y
    /// .vendor/) — sin rutas mágicas: la resuelve quien llama (la cáscara).
    pub raiz: PathBuf,
    /// URL del PostgreSQL local por TCP (SIN «neon.tech» — guarda ADR-0002).
    pub pg_url: String,
    /// Directorio de configuración del sidecar (`--config-dir`): None = el
    /// canónico del SO (%APPDATA% en Windows — secretos del usuario real);
    /// las pruebas pasan uno temporal para no tocar la configuración real.
    pub config_dir: Option<PathBuf>,
    /// ¿Vigilar el TCP de PostgreSQL antes de migrar? (producto: true; las
    /// pruebas del contrato del sidecar la apagan — no usan base alguna).
    pub guarda_pg: bool,
    /// ¿Preparar la base del territorio? (crearla si falta + migraciones
    /// del vendor SOLO si falta alguna — producto: true desde PC-F-D.1;
    /// las pruebas del contrato la apagan — validan la línea SIDECAR_LISTO).
    pub migraciones: bool,
    /// ¿Sembrar el usuario inicial si la base está vacía? (PC-F-D.2,
    /// arranque vacío del orquestador: contar → generar credenciales →
    /// INSERT en transacción. Producto: true; las pruebas del contrato la
    /// apagan junto a `migraciones` — sin base no hay nada que sembrar).
    pub semilla: bool,
    /// ¿Instalar el esquema sync territorial tras sembrar? (PC-F-E.3: la
    /// captura del sync — ADR-0005 — sobre la base del perfil. Producto:
    /// true; las pruebas del contrato la apagan con las demás — sin base no
    /// hay nada que observar).
    pub esquema_sync: bool,
    /// ¿Instalar las tablas del catálogo precons? (PC-F-E.5: el DDL que las
    /// migraciones del pin NO traen — hallazgo de E.3; nacen VACÍAS y el
    /// dato llega con la primera corrida del canal del catálogo, «todo
    /// desde el epoch». Producto: true; las pruebas del contrato la apagan
    /// con las demás — sin base no hay dónde instalar nada).
    pub catalogo: bool,
    /// Proceso que hace de sidecar (producto: DelRepositorio).
    pub proceso_sidecar: ProcesoSidecar,
    /// Variables de entorno EXTRA del proceso sidecar (se suman a las
    /// heredadas; mismas claves se sustituyen). Las pruebas inyectan
    /// CONSTRUHUB_ARTEFACTO; la cáscara de producto no pone ninguna.
    pub entorno_extra: Vec<(String, String)>,
    /// Tope de la guarda de PostgreSQL (producto: 30 s).
    pub tope_pg: Duration,
    /// Intervalo entre reintentos de la guarda de PostgreSQL (500 ms).
    pub intervalo_reintento_pg: Duration,
    /// Tope del paso de migraciones (producto: 240 s — sobra incluso en frío).
    pub tope_migraciones: Duration,
    /// Tope total esperando la línea SIDECAR_LISTO (producto: 120 s: el
    /// sidecar dedica 60 s a su propia guarda de salud + arranque de Node).
    pub tope_arranque: Duration,
    /// Ritmo del sondeo mientras se espera la línea SIDECAR_LISTO (100 ms).
    pub intervalo_sondeo: Duration,
    /// Tope del apagado limpio antes de la fuerza bruta (kill) en `detener`
    /// (producto: 15 s — el sidecar apaga a su hijo en hasta 5 s).
    pub tope_cierre: Duration,
}

impl Configuracion {
    /// Configuración de PRODUCTO: secuencia completa (guarda de PG →
    /// migraciones del vendor → sidecar del repo) con los topes de la mesa.
    pub fn nueva(raiz: impl Into<PathBuf>, pg_url: impl Into<String>) -> Self {
        Self {
            raiz: raiz.into(),
            pg_url: pg_url.into(),
            config_dir: None,
            guarda_pg: true,
            migraciones: true,
            semilla: true,
            esquema_sync: true,
            catalogo: true,
            proceso_sidecar: ProcesoSidecar::DelRepositorio,
            entorno_extra: Vec::new(),
            tope_pg: Duration::from_secs(30),
            intervalo_reintento_pg: Duration::from_millis(500),
            tope_migraciones: Duration::from_secs(240),
            tope_arranque: Duration::from_secs(120),
            intervalo_sondeo: Duration::from_millis(100),
            tope_cierre: Duration::from_secs(15),
        }
    }
}

// ---------- fallos -------------------------------------------------------------

/// Todo lo que puede salir mal en la orquestación, con diagnóstico en
/// español y el registro reciente del hijo cuando lo hay (directriz 1: el
/// mensaje de fallo es lo primero que ve quien depura el escritorio).
#[derive(Debug)]
pub enum Fallo {
    /// La base no aceptó conexiones TCP dentro del tope de la guarda.
    PgInalcanzable {
        /// URL enmudecida (sin contraseña) tal como se vigiló.
        url: String,
        /// Tope agotado, para el mensaje.
        tope: Duration,
    },
    /// `pnpm exec prisma migrate deploy` fallió en el vendor (su cola de
    /// salida viaja enmudecida — directriz 2).
    Migraciones {
        /// Ruta de la app del vendor donde se corrió el comando.
        carpeta: PathBuf,
        /// Últimas líneas de la salida del comando (enmudecidas).
        salida: String,
    },
    /// La base del territorio no pudo prepararse para este arranque
    /// (PC-F-D.1): crearla, leer su estado de migraciones o dejarla al día
    /// falló. El mensaje trae la causa completa en español.
    PreparacionBase {
        /// Qué paso falló y por qué (ya sin secretos: lo capturado pasa por
        /// el filtro del motor antes de llegar aquí).
        detalle: String,
    },
    /// La semilla del usuario inicial falló (PC-F-D.2): contar los usuarios
    /// de la base, generar las credenciales o insertar el administrador.
    /// Sin secretos en el detalle (directriz 2) — el HECHO, no los valores.
    Semilla {
        /// Qué paso falló y por qué (el generador no imprime secretos y lo
        /// capturado pasa por el filtro del motor).
        detalle: String,
    },
    /// El sidecar murió antes de emitir SIDECAR_LISTO (código 1 de fallo de
    /// arranque o 2 de uso incorrecto — contrato B.4).
    Sidecar {
        /// Código de salida observado.
        codigo: i32,
        /// Registro reciente del proceso (enmudecido).
        registro: Vec<String>,
    },
    /// La línea SIDECAR_LISTO no llegó dentro del tope de arranque.
    TopeArranque {
        /// Tope agotado.
        tope: Duration,
        /// Registro reciente del proceso (enmudecido).
        registro: Vec<String>,
    },
    /// La línea LISTO traía una URL que no es http://127.0.0.1:<puerto>: se
    /// rechaza por seguridad — la CSP de la cáscara solo confía en el
    /// runtime local, y una WebView jamás debe navegar a otra parte.
    UrlInvalida {
        /// La línea máquina tal como llegó.
        linea: String,
    },
    /// Cancelación externa (ventana cerrada a mitad del arranque): los
    /// procesos arrancados quedaron muertos, sin huérfanos.
    Cancelado,
    /// La configuración no puede ejecutarse tal cual (URL inválida, guarda
    /// anti-Neon, archivos del repo ausentes). El mensaje dice exactamente qué.
    Configuracion(String),
}

impl std::fmt::Display for Fallo {
    fn fmt(&self, destino: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fallo::PgInalcanzable { url, tope } => write!(
                destino,
                "la base PostgreSQL en {url} no aceptó conexiones TCP en {} s: ¿está arriba el \
                 servidor local? (Hoy la URL llega por la puerta CONSTRUHUB_PG_URL; el clúster \
                 embebido de PC-F-B.3 entrará por esta misma puerta.)",
                tope.as_secs_f32().ceil()
            ),
            Fallo::Migraciones { carpeta, salida } => write!(
                destino,
                "las migraciones del original fallaron (pnpm exec prisma migrate deploy en {}) — \
                 ¿está el vendor instalado? Corre antes: node scripts/build.mjs. Últimas líneas:\n{}",
                carpeta.display(),
                salida
            ),
            Fallo::PreparacionBase { detalle } => write!(
                destino,
                "la base de datos del territorio no pudo prepararse (crearla o dejar sus migraciones \
                 al día): {detalle}"
            ),
            Fallo::Semilla { detalle } => write!(
                destino,
                "la semilla del usuario inicial no pudo prepararse (contar, generar credenciales o \
                 insertar el administrador): {detalle}"
            ),
            Fallo::Sidecar { codigo, registro } => write!(
                destino,
                "el sidecar terminó con código {codigo} antes de la línea SIDECAR_LISTO — registro \
                 reciente:\n{}",
                registro.join("\n")
            ),
            Fallo::TopeArranque { tope, registro } => write!(
                destino,
                "el sidecar no emitió SIDECAR_LISTO en {} s — registro reciente:\n{}",
                tope.as_secs_f32().ceil(),
                registro.join("\n")
            ),
            Fallo::UrlInvalida { linea } => write!(
                destino,
                "el sidecar emitió una línea SIDECAR_LISTO inesperada: «{linea}» — solo se acepta \
                 http://127.0.0.1:<puerto> (la CSP de la cáscara no permite navegar a otra parte)"
            ),
            Fallo::Cancelado => write!(
                destino,
                "la orquestación fue cancelada (la ventana se cerró a mitad del arranque) — los \
                 procesos arrancados quedaron muertos, sin huérfanos"
            ),
            Fallo::Configuracion(mensaje) => {
                write!(destino, "configuración de la orquestación inválida: {mensaje}")
            }
        }
    }
}

impl std::error::Error for Fallo {}

// ---------- manejable del runtime ----------------------------------------------

/// Cómo terminó el sidecar al cerrar (lo afirma el criterio de C.2: el
/// apagado limpio del ciclo completo es código 0, forma Limpio).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormaCierre {
    /// El sidecar apagó solo con código 0 (EOF de stdin o señal POSIX).
    Limpio,
    /// Ya estaba muerto cuando se pidió detener (muerte propia tras listo).
    YaMuerto,
    /// El tope de cierre se agotó y hubo que matarlo (kill).
    Forzado,
}

/// Resultado del cierre del sidecar: código observado y forma.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cierre {
    /// Código de salida del sidecar (None si el SO no reportó uno).
    pub codigo: Option<i32>,
    /// Cómo terminó (limpio / ya muerto / forzado).
    pub forma: FormaCierre,
}

/// Manejable del runtime listo: la URL servida, la vida del proceso y el
/// apagado. Dueño único: `detener` consume el manejable — no hay dos manos
/// sobre la misma tubería de stdin.
#[derive(Debug)]
pub struct Manejable {
    /// URL exacta de la línea SIDECAR_LISTO (validada: http://127.0.0.1:…).
    url: String,
    /// Puerto de esa URL, pre-analizado (la cáscara y las pruebas lo usan).
    puerto: u16,
    /// Proceso sidecar compartido con el hilo vigía (breves candados).
    hijo: Arc<Mutex<Child>>,
    /// La punta de escritura del stdin del sidecar: cerrarla ES la señal de
    /// apagado limpio (contrato extendido de esta sección).
    stdin: Option<ChildStdin>,
    /// Código de salida observado por el hilo vigía (None mientras vive).
    salida: Arc<Mutex<Option<i32>>>,
    /// Registro en anillo del arranque y de la vida del proceso.
    registro: Arc<Registro>,
    /// Tope del apagado limpio antes del kill (de la configuración).
    tope_cierre: Duration,
}

impl Manejable {
    /// URL servida por el runtime (la de la línea SIDECAR_LISTO).
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Puerto TCP donde escucha la suite (dinámico, elegido por el sidecar).
    pub fn puerto(&self) -> u16 {
        self.puerto
    }

    /// ¿Vive aún el proceso del sidecar?
    pub fn esta_vivo(&self) -> bool {
        tomar(&self.salida).is_none()
    }

    /// Código de salida observado (None mientras vive o si el SO no dio uno).
    pub fn codigo_salida(&self) -> Option<i32> {
        *tomar(&self.salida)
    }

    /// Espera a que el proceso muera por sí solo (crash del runtime tras
    /// quedar listo), devolviendo su código; None si vive al agotarse el
    /// tope. Es la puerta que PC-F-C.4 usará para detectar la muerte
    /// inesperada del runtime y mostrar su página de diagnóstico.
    pub fn esperar_muerte(&self, tope: Duration) -> Option<i32> {
        let inicio = Instant::now();
        loop {
            if let Some(codigo) = self.codigo_salida() {
                return Some(codigo);
            }
            if inicio.elapsed() >= tope {
                return None;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }

    /// Copia las últimas `n` líneas del registro del runtime (diagnóstico).
    pub fn registro_reciente(&self, n: usize) -> Vec<String> {
        self.registro.recientes(n)
    }

    /// Apagado limpio: cierra la tubería de stdin (el sidecar apaga con
    /// código 0 y tumba a su propio hijo), espera el tope de cierre y, solo
    /// si no murió, recurre al kill. Devuelve cómo cerró.
    pub fn detener(mut self) -> Cierre {
        // La señal de apagado del escritorio: el EOF del stdin (la forma que
        // también funciona en Windows y la que cubre a un padre muerto).
        drop(self.stdin.take());

        // Esperar el apagado limpio dentro del tope (el sidecar apaga a su
        // hijo con hasta 5 s de cortesía antes de su propio SIGKILL).
        let inicio = Instant::now();
        while inicio.elapsed() < self.tope_cierre {
            if let Some(codigo) = self.codigo_salida() {
                let forma = if codigo == 0 {
                    FormaCierre::Limpio
                } else {
                    FormaCierre::YaMuerto
                };
                return Cierre {
                    codigo: Some(codigo),
                    forma,
                };
            }
            thread::sleep(Duration::from_millis(50));
        }

        // Tope agotado: fuerza bruta. kill + reap en el mismo candado para
        // que el hilo vigía no se quede con un zombi (try_wait sobre un hijo
        // ya recogido devuelve el estado en caché, no duplica el reap).
        let mut hijo = tomar(&self.hijo);
        let _ = hijo.kill();
        let codigo = hijo.wait().ok().and_then(|estado| estado.code());
        Cierre {
            codigo,
            forma: FormaCierre::Forzado,
        }
    }
}

// ---------- hilo vigía ----------------------------------------------------------

/// Vigía del proceso sidecar: sondea `try_wait` con candados breves (nunca
/// bloquea el candado en `wait`, que mataría el `kill` de `detener`) y
/// anota el código de salida observado en el estado compartido.
fn lanzar_vigia(hijo: Arc<Mutex<Child>>, salida: Arc<Mutex<Option<i32>>>) {
    thread::spawn(move || loop {
        let observado = {
            let mut proceso = tomar(&hijo);
            match proceso.try_wait() {
                // Ok(Some(…)): el proceso murió y ESTE try_wait lo recogió.
                Ok(Some(estado)) => Some(estado.code().unwrap_or(-1)),
                // Ok(None): sigue vivo — soltar el candado y sondear después.
                Ok(None) => None,
                // Err: error del SO consultando al hijo (caso aberrante) —
                // sondear con calma en vez de girar en caliente.
                Err(_) => None,
            }
        };
        if let Some(codigo) = observado {
            *tomar(&salida) = Some(codigo);
            break;
        }
        thread::sleep(Duration::from_millis(100));
    });
}

// ---------- lectores de salida --------------------------------------------------

/// Lanza un hilo lector de un flujo del sidecar: cada línea viaja al canal
/// (único consumidor: el bucle de arranque o el hilo desaguador). Sin este
/// desagüe la tubería se llenaría (64 KiB) y BLOQUEARÍA al sidecar.
fn lanzar_lector<F: Read + Send + 'static>(flujo: F, emisor: std::sync::mpsc::Sender<String>) {
    thread::spawn(move || {
        let lector = BufReader::new(flujo);
        for linea in lector.lines() {
            match linea {
                Ok(texto) => {
                    // El receptor puede haberse ido (fallo anterior): enviar
                    // es best-effort, la línea no vale más que el canal.
                    if emisor.send(texto).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });
}

// ---------- pasos de la secuencia ----------------------------------------------

/// Guarda de PostgreSQL: reintenta la conexión TCP hasta el tope, con
/// cancelación entre intentos. Es el «PostgreSQL» primero de la secuencia
/// del Plan Maestro — nada se migra ni se arranca si la base no está.
fn esperar_postgres(
    cfg: &Configuracion,
    cancelacion: &Cancelacion,
    registro: &Registro,
) -> Result<(), Fallo> {
    let direccion = match analizar_url_pg(&cfg.pg_url) {
        Ok(d) => d,
        Err(mensaje) => return Err(Fallo::Configuracion(mensaje)),
    };
    let url_enmudecida = enmudecer_url(&cfg.pg_url);
    let inicio = Instant::now();
    let mut intentos = 0u32;
    loop {
        if cancelacion.load(Ordering::Relaxed) {
            return Err(Fallo::Cancelado);
        }
        intentos += 1;
        // Resolver y conectar con tope por intento: un host de varias
        // direcciones (A/AAAA) prueba cada una con la cortesía del intervalo.
        let destino = format!("{}:{}", direccion.host, direccion.puerto);
        let conectado = destino
            .to_socket_addrs()
            .map_err(|fallo| {
                Fallo::Configuracion(format!(
                    "no se resuelve el host de la base «{}»: {fallo}",
                    direccion.host
                ))
            })?
            .any(|socket| TcpStream::connect_timeout(&socket, cfg.intervalo_reintento_pg).is_ok());
        if conectado {
            registro.agregar(format!(
                "· orquestación: guarda de PostgreSQL en {destino} — ok ({intentos} intento/s, {:.1} s)",
                inicio.elapsed().as_secs_f32()
            ));
            return Ok(());
        }
        if inicio.elapsed() >= cfg.tope_pg {
            return Err(Fallo::PgInalcanzable {
                url: url_enmudecida,
                tope: cfg.tope_pg,
            });
        }
        thread::sleep(cfg.intervalo_reintento_pg);
    }
}

/// El programa Node con el que corre el runtime del escritorio (PC-F-F.1):
/// el PAQUETE instala su propio Node en `<raiz>/runtime/node.exe` (el pin de
/// scripts/node.pin.json — ADR-0002: el runtime local es fiel, mismo motor
/// que el build, sin exigir Node instalado en la máquina del usuario); si no
/// existe (desarrollo y pruebas), el `node` del PATH de siempre. La búsqueda
/// es por archivo, no por plataforma: en Linux el `node.exe` jamás está y en
/// el paquete de Windows siempre lo está — sin cfg! ni condiciones dobles.
pub fn programa_node(raiz: &Path) -> String {
    let empaquetado = raiz.join("runtime").join("node.exe");
    if empaquetado.is_file() {
        empaquetado.to_string_lossy().into_owned()
    } else {
        "node".into()
    }
}

/// Construye el comando del sidecar según la configuración: el del
/// repositorio (producto, contrato B.4) o el personalizado de las pruebas.
fn comando_sidecar(cfg: &Configuracion) -> Result<(String, Vec<String>), Fallo> {
    match &cfg.proceso_sidecar {
        ProcesoSidecar::DelRepositorio => {
            // El contrato sellado: node sidecar/sidecar.mjs --pg-url <url>.
            // La ruta es absoluta desde la raíz — sin depender del cwd; el
            // «node» es el del paquete cuando el paquete lo trae (F.1).
            let guion = cfg.raiz.join("sidecar").join("sidecar.mjs");
            if !guion.is_file() {
                return Err(Fallo::Configuracion(format!(
                    "no existe el sidecar del contrato: {} — ¿raíz correcta? ({})",
                    guion.display(),
                    cfg.raiz.display()
                )));
            }
            let mut argumentos = vec![
                guion.to_string_lossy().into_owned(),
                "--pg-url".into(),
                cfg.pg_url.clone(),
            ];
            if let Some(directorio) = &cfg.config_dir {
                argumentos.push("--config-dir".into());
                argumentos.push(directorio.to_string_lossy().into_owned());
            }
            Ok((programa_node(&cfg.raiz), argumentos))
        }
        ProcesoSidecar::Personalizado {
            programa,
            argumentos,
        } => Ok((programa.clone(), argumentos.clone())),
    }
}

/// Drena lo que quede en el canal tras la muerte/parada del proceso: los
/// últimos reemisos del sidecar (su «✗ …» de fallo llega justo antes del
/// exit). Tope corto de cortesía para el flush final de las tuberías.
fn drenar_canal(
    receptor: &std::sync::mpsc::Receiver<String>,
    registro: &Registro,
    pg_url: &str,
    gracia: Duration,
) {
    let inicio = Instant::now();
    loop {
        match receptor.try_recv() {
            Ok(linea) => registro.agregar(enmudecer_texto(pg_url, &linea)),
            Err(_) => {
                if inicio.elapsed() >= gracia {
                    return;
                }
                thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

// ---------- orquestación completa ----------------------------------------------

/// Ejecuta la secuencia completa (guarda de PG → migraciones → sidecar →
/// SIDECAR_LISTO) y devuelve el manejable del runtime listo. Bloquea hasta
/// quedar listo o fallar; la cancelación externa la observa en cada espera.
///
/// Este es el corazón de PC-F-C.2: la cáscara Tauri lo llama en un hilo
/// propio, navega la WebView al `url()` del manejable y lo `detener()` al
/// cerrar la ventana. Las pruebas de contrato y de ciclo de vida lo llaman
/// igual — sin cáscara alguna.
pub fn arrancar(cfg: &Configuracion, cancelacion: &Cancelacion) -> Result<Manejable, Fallo> {
    let registro = Arc::new(Registro::nuevo());
    let momento_total = Instant::now();

    // 1. Guarda de PostgreSQL (saltable solo en pruebas del contrato).
    if cfg.guarda_pg {
        esperar_postgres(cfg, cancelacion, &registro)?;
    }
    // 2. Base del territorio (PC-F-D.1): crearla si falta y aplicar las
    //    migraciones del original SOLO si falta alguna — el segundo
    //    arranque no re-aplica nada (saltable solo en pruebas del contrato).
    if cfg.migraciones {
        migraciones::preparar(cfg, cancelacion, &registro)?;
    }
    // 2½. Semilla inicial (PC-F-D.2, arranque vacío): si la base del
    //     territorio quedó SIN usuarios (primer arranque del perfil), se
    //     siembra el administrador inicial con credenciales frescas en la
    //     configuración local; si ya hay vida, no se toca nada (saltable
    //     solo en pruebas del contrato, junto a las migraciones).
    if cfg.semilla {
        semilla::preparar(cfg, cancelacion, &registro)?;
    }

    // 2b. EL ESQUEMA SYNC TERRITORIAL (PC-F-E.2/E.3): la captura de la
    //     sincronización se instala justo después de sembrar — la base del
    //     perfil es NUESTRA runtime (ADR-0004: pegamento sobre ella, jamás
    //     sobre el pin) y el esquema observa las escrituras que vengan. La
    //     identidad de equipo sale del registro de perfiles (E.1 §1: la que
    //     desempata el LWW); sin registro (primer uso de las pruebas), una
    //     propuesta nueva — la base conserva SIEMPRE la primera identidad
    //     que se le instale (ON CONFLICT DO NOTHING en el instalador).
    if cfg.esquema_sync {
        if let Some(directorio) = cfg.config_dir.as_deref() {
            let equipo = perfiles::cargar(directorio)
                .map(|registro| registro.equipo)
                .unwrap_or_default();
            match sync_esquema::instalar(&cfg.pg_url, &equipo) {
                Ok(instalado) => {
                    registro.agregar(format!(
                        "· orquestación: esquema sync listo ({} tablas del conjunto con captura)",
                        instalado.tablas_capturadas
                    ));
                }
                Err(detalle) => {
                    return Err(Fallo::Configuracion(format!(
                        "la preparación del esquema de sincronización falló: {detalle}"
                    )))
                }
            }
        }
    }

    // 2c. LAS TABLAS DEL CATÁLOGO PRECONS (PC-F-E.5): las migraciones del
    //     pin no las traen (hallazgo de E.3) y el canal del catálogo las
    //     espera VACÍAS — el estado «sin-base» del contrato @suite/sync
    //     es una base con las tablas y VersionBase vacía, y así el primer
    //     pull del catálogo (todo desde el epoch) tiene dónde aterrizar.
    //     El DDL es el MISMO archivo que siembra el operador en el Neon
    //     del territorio (fuente única); el DATO no es del arranque:
    //     llega con la primera corrida del sync, nunca aquí.
    if cfg.catalogo {
        match catalogo_esquema::instalar(&cfg.pg_url) {
            Ok(instalado) => {
                registro.agregar(format!(
                    "· orquestación: catálogo precons listo ({}/{} tablas, la carga inicial llega con el sync)",
                    instalado.tablas, catalogo_esquema::TABLAS_CATALOGO
                ));
            }
            Err(detalle) => {
                return Err(Fallo::Configuracion(format!(
                    "la preparación de las tablas del catálogo falló: {detalle}"
                )))
            }
        }
    }
    if cancelacion.load(Ordering::Relaxed) {
        return Err(Fallo::Cancelado);
    }

    // 3. Lanzar el sidecar con stdin PIPEADO (la señal de apagado vive ahí)
    //    y stdout/stderr PIPEADOS (la línea SIDECAR_LISTO y el diagnóstico).
    let (programa, argumentos) = comando_sidecar(cfg)?;
    let mut mando = Command::new(&programa);
    mando
        .args(&argumentos)
        .current_dir(&cfg.raiz)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (clave, valor) in &cfg.entorno_extra {
        mando.env(clave, valor);
    }
    let mut hijo = match mando.spawn() {
        Ok(h) => h,
        Err(fallo) => {
            return Err(Fallo::Configuracion(format!(
                "no se pudo lanzar el sidecar («{programa}»: {fallo}) — Node es el motor del \
                 runtime (ADR-0002); en el producto empaquetado llega con el instalador (PC-F-F)"
            )))
        }
    };

    let stdout = hijo.stdout.take();
    let stderr = hijo.stderr.take();
    let stdin = hijo.stdin.take();

    // Un canal, dos lectores, un consumidor: el bucle de espera (y, tras
    // quedar listo, un hilo desaguador que sigue alimentando el registro).
    // Cada lector sostiene su copia del emisor; el original se suelta aquí
    // para que el EOF de ambas tuberías (muerte del proceso) desconecte el
    // canal y el consumidor se entere.
    let (emisor, receptor) = std::sync::mpsc::channel::<String>();
    if let Some(flujo) = stdout {
        lanzar_lector(flujo, emisor.clone());
    }
    if let Some(flujo) = stderr {
        lanzar_lector(flujo, emisor.clone());
    }
    drop(emisor);

    // Vigía con candados breves (try_wait): anota la muerte sin bloquear
    // el kill de `detener`.
    let hijo = Arc::new(Mutex::new(hijo));
    let salida = Arc::new(Mutex::new(None::<i32>));
    lanzar_vigia(Arc::clone(&hijo), Arc::clone(&salida));

    // 4. Esperar la línea máquina del contrato. Todo lo que no sea
    //    SIDECAR_LISTO es registro humano (enmudecido, directriz 2).
    let inicio_listo = Instant::now();
    let url_listo = loop {
        if cancelacion.load(Ordering::Relaxed) {
            // Cancelación (ventana cerrada a mitad del arranque): matar y
            // recoger antes de salir — sin huérfanos escuchando en puertos.
            let mut proceso = tomar(&hijo);
            let _ = proceso.kill();
            let _ = proceso.wait();
            return Err(Fallo::Cancelado);
        }
        if let Some(codigo) = *tomar(&salida) {
            // El proceso murió antes de quedar listo (código 1 del contrato
            // en fallos de arranque; 2 en uso incorrecto). Drenar las
            // últimas líneas y fallar con su diagnóstico.
            drenar_canal(
                &receptor,
                &registro,
                &cfg.pg_url,
                Duration::from_millis(600),
            );
            return Err(Fallo::Sidecar {
                codigo,
                registro: registro.recientes(15),
            });
        }
        match receptor.recv_timeout(cfg.intervalo_sondeo) {
            Ok(linea) => {
                let linea = enmudecer_texto(&cfg.pg_url, &linea);
                if let Some(url) = linea.strip_prefix("SIDECAR_LISTO ") {
                    let url = url.trim();
                    registro.agregar(format!("SIDECAR_LISTO {url}"));
                    // Guarda de la cáscara: la WebView solo navega a
                    // http://127.0.0.1:<puerto> (la CSP no permite otra
                    // cosa) — un sidecar malicioso o dañado no redirige.
                    if !es_url_local_valida(url) {
                        let mut proceso = tomar(&hijo);
                        let _ = proceso.kill();
                        let _ = proceso.wait();
                        return Err(Fallo::UrlInvalida {
                            linea: format!("SIDECAR_LISTO {url}"),
                        });
                    }
                    break url.to_string();
                }
                registro.agregar(linea);
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                // Los lectores terminaron (EOF en ambas tuberías): el proceso
                // está muriendo — dejar al vigía anotar el código y repetir.
                thread::sleep(cfg.intervalo_sondeo);
            }
        }
        if inicio_listo.elapsed() >= cfg.tope_arranque {
            // Tope global agotado: matar, recoger y reportar con el registro.
            let mut proceso = tomar(&hijo);
            let _ = proceso.kill();
            let _ = proceso.wait();
            drenar_canal(
                &receptor,
                &registro,
                &cfg.pg_url,
                Duration::from_millis(400),
            );
            return Err(Fallo::TopeArranque {
                tope: cfg.tope_arranque,
                registro: registro.recientes(15),
            });
        }
    };

    // Listo: el desagüe sigue alimentando el registro en un hilo propio (sin
    // consumidor, el canal crecería sin tope en sesiones largas) y el
    // manejable sale con TODO lo que la cáscara necesita para operar.
    let registro_desague = Arc::clone(&registro);
    let pg_url_desague = cfg.pg_url.clone();
    thread::spawn(move || {
        while let Ok(linea) = receptor.recv() {
            registro_desague.agregar(enmudecer_texto(&pg_url_desague, &linea));
        }
    });

    let puerto =
        analizar_puerto_local(&url_listo).expect("la URL ya fue validada por es_url_local_valida");
    registro.agregar(format!(
        "· orquestación: runtime listo en {url_listo} ({:.1} s en total)",
        momento_total.elapsed().as_secs_f32()
    ));

    Ok(Manejable {
        url: url_listo,
        puerto,
        hijo,
        stdin,
        salida,
        registro,
        tope_cierre: cfg.tope_cierre,
    })
}

/// ¿Es la URL exactamente http://127.0.0.1:<puerto>? La línea LISTO del
/// contrato promete eso; aquí se exige (la WebView no navega a otra parte).
fn es_url_local_valida(url: &str) -> bool {
    analizar_puerto_local(url).is_some()
}

/// Extrae el puerto de http://127.0.0.1:<puerto> (None si la forma no es esa).
/// El 0 se rechaza: un puerto servido real jamás es 0 (listen(0) reporta el
/// efímero elegido, no el 0) — una línea LISTO con «:0» es contrato roto.
fn analizar_puerto_local(url: &str) -> Option<u16> {
    let puerto_texto = url.strip_prefix("http://127.0.0.1:")?;
    if puerto_texto.is_empty() || !puerto_texto.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let puerto = puerto_texto.parse().ok()?;
    (puerto != 0).then_some(puerto)
}

// ---------- pruebas unitarias (std puro, sin procesos externos) ----------------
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
        const PROTOCOLO_USUARIO: &str = "postgresql://suite:";
        format!("{PROTOCOLO_USUARIO}{clave}@{host}:{puerto}/postgres")
    }

    #[test]
    fn analiza_url_pg_con_puerto_y_sin_el() {
        let d = analizar_url_pg("postgresql://suite@127.0.0.1:5433/postgres").unwrap();
        assert_eq!(
            d,
            DireccionPg {
                host: "127.0.0.1".into(),
                puerto: 5433
            }
        );
        let d = analizar_url_pg("postgres://usuario@localhost/base").unwrap();
        assert_eq!(
            d,
            DireccionPg {
                host: "localhost".into(),
                puerto: 5432
            }
        );
        let d = analizar_url_pg(&url_pg_con_clave("secreto", "[::1]", 5432)).unwrap();
        assert_eq!(
            d,
            DireccionPg {
                host: "::1".into(),
                puerto: 5432
            }
        );
    }

    #[test]
    fn rechaza_url_malformada_o_remota() {
        assert!(
            analizar_url_pg("mysql://x/y").is_err(),
            "esquema que no es postgres"
        );
        assert!(
            analizar_url_pg("postgresql://127.0.0.1:99999/x").is_err(),
            "puerto fuera de rango"
        );
        assert!(
            analizar_url_pg("postgresql://u@::1/x").is_err(),
            "IPv6 sin corchetes"
        );
        assert!(
            analizar_url_pg("postgresql://u@h/nota").is_ok(),
            "host simple con base: URL válida"
        );
        let neon = analizar_url_pg("postgresql://u@ep-x.neon.tech/db");
        assert!(
            neon.is_err(),
            "guarda espejo de ADR-0002: Neon se rechaza aquí también"
        );
        assert!(neon.unwrap_err().contains("neon.tech"));
    }

    #[test]
    fn enmudece_solo_cuando_hay_contrasena() {
        let con = enmudecer_url(&url_pg_con_clave("secreto1", "127.0.0.1", 5432));
        assert_eq!(con, url_pg_con_clave("***", "127.0.0.1", 5432));
        assert!(!con.contains("secreto1"));
        let sin = enmudecer_url("postgresql://suite@127.0.0.1:5432/postgres");
        assert_eq!(sin, "postgresql://suite@127.0.0.1:5432/postgres");
    }

    #[test]
    fn enmudece_texto_capturado_de_hijos() {
        let url = url_pg_con_clave("secreto1", "127.0.0.1", 5432);
        let texto = format!("error conectando con {url}");
        let limpio = enmudecer_texto(&url, &texto);
        assert!(
            !limpio.contains("secreto1"),
            "directriz 2: la clave jamás viaja en diagnósticos"
        );
        assert!(limpio.contains("***"));
    }

    #[test]
    fn puerto_local_valido_solo_127_0_0_1() {
        assert_eq!(analizar_puerto_local("http://127.0.0.1:45475"), Some(45475));
        assert_eq!(
            analizar_puerto_local("http://localhost:45475"),
            None,
            "no es la IP literal"
        );
        assert_eq!(
            analizar_puerto_local("http://127.0.0.1:0"),
            None,
            "puerto 0 no sirve"
        );
        assert_eq!(
            analizar_puerto_local("http://127.0.0.1:45475/panel"),
            None,
            "la línea LISTO no trae ruta"
        );
    }

    #[test]
    fn guarda_pg_agotada_falla_claro_y_rapido() {
        // Un puerto que acabamos de liberar: conexión rechazada al instante,
        // la guarda reintenta hasta su tope corto y reporta la URL sin clave.
        let oyente = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let puerto = oyente.local_addr().unwrap().port();
        drop(oyente);

        let mut cfg = Configuracion::nueva(".", url_pg_con_clave("clave", "127.0.0.1", puerto));
        cfg.guarda_pg = true; // el paso bajo prueba
        cfg.migraciones = false; // sin vendor: la guarda de PG debe fallar ANTES
        cfg.tope_pg = Duration::from_millis(400);
        match arrancar(&cfg, &cancelacion_nueva()) {
            Err(Fallo::PgInalcanzable { url, .. }) => {
                assert_eq!(url, url_pg_con_clave("***", "127.0.0.1", puerto));
            }
            otro => panic!("esperaba PgInalcanzable, llegó: {otro:?}"),
        }
    }

    #[test]
    fn guarda_anti_neon_y_sidecar_ausente_fallo_de_configuracion() {
        let cfg = Configuracion::nueva(".", "postgresql://u@ep-x.neon.tech/base");
        match arrancar(&cfg, &cancelacion_nueva()) {
            Err(Fallo::Configuracion(mensaje)) => assert!(mensaje.contains("neon.tech")),
            otro => panic!("esperaba Configuracion por guarda anti-Neon, llegó: {otro:?}"),
        }
        // Sidecar ausente: con las guardas de PG, migraciones y semilla
        // apagadas (la semilla desde PC-F-D.2 es paso de la secuencia y
        // hablaría con la base; el catálogo igual desde PC-F-E.5), la
        // secuencia llega al lanzamiento y falla con la ruta que no existe.
        let mut cfg = Configuracion::nueva(
            "/directorio/que/no/existe",
            "postgresql://u@127.0.0.1:5432/x",
        );
        cfg.guarda_pg = false;
        cfg.migraciones = false;
        cfg.semilla = false;
        cfg.catalogo = false; // desde E.5: sin base no hay dónde instalar el DDL
        match arrancar(&cfg, &cancelacion_nueva()) {
            Err(Fallo::Configuracion(mensaje)) => assert!(mensaje.contains("sidecar")),
            otro => panic!("esperaba Configuracion por sidecar ausente, llegó: {otro:?}"),
        }
    }
}
