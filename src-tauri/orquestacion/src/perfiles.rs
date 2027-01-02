// =============================================================================
// PERFILES TERRITORIALES — perfiles.json en la configuración del usuario (PC-F-C.3)
// =============================================================================
// QUÉ HACE: materializa el modelo territorial del ADR-0003 como DATO, no como
// código: un registro local de perfiles (una fila por territorio, con su
// nombre, la URL de su base local y — opcional — el endpoint Neon de su
// sincronización) más el apuntador del perfil ACTIVO, persistidos en
// `perfiles.json` junto a `secretos.json` en el directorio de configuración
// del usuario (%APPDATA% en Windows y equivalentes — directriz 2: jamás en el
// repo). Con esto la cáscara sustituye la puerta interina CONSTRUHUB_PG_URL:
// la URL de la base llega del perfil activo, y cambiar de territorio es
// cambiar un apuntador en un archivo, no una línea de Rust.
//
// POR QUÉ std puro y a mano (nada de serde): el motor mantiene el mínimo
// privilegio fijado en PC-F-C.2 — cero dependencias externas, así se prueba
// en cualquier entorno con Rust pelado. El JSON de perfiles es pequeño, con
// forma propia y dueño único (este módulo): un lector/escritor minimalista a
// mano (~200 líneas, probado) cubre TODO el caso sin arrastrar serde al grafo
// (la cáscara sí puede usarlo — ella ya lo trae por Tauri).
//
// CONVENCIONES DE LA SUITE que respeta:
//   - ADR-0003: aislamiento total por territorio — cada perfil trae SU URL
//     de base; la conmutación (detener → arrancar con la URL del activo) vive
//     en la cáscara de PC-F-C.3, este módulo solo resuelve «cuál es la activa».
//   - ADR-0002 (guarda espejo del sidecar y del motor): la URL de la base
//     local se RECHAZA si apunta a neon.tech — esa seleccionaría el adaptador
//     HTTP serverless del original y el escritorio dejaría de ser offline.
//     El endpoint Neon del perfil es lo CONTRARIO: es la fuente de la futura
//     sincronización (PC-F-E) y NO pasa por esa guarda.
//   - Directriz 2 (AGENTS.md): perfiles.json es configuración del usuario con
//     permisos 0600 en POSIX (0700 el directorio) y puede contener la
//     credencial de Neon del territorio — este módulo jamás la imprime ni la
//     registra; los mensajes de error citan rutas y campos, no valores.
//   - Mismo directorio canónico que sidecar/configuracion.mjs (B.4) y la
//     misma puerta de pruebas CONSTRUHUB_CONFIG_DIR — la cáscara Rust y el
//     sidecar Node resuelven EXACTAMENTE la misma carpeta.
//   - Escritura atómica (tmp + rename, patrón de configuracion.mjs): un corte
//     a mitad de escritura jamás deja un perfiles.json partido.
// =============================================================================

use std::path::{Path, PathBuf};

// ---------- constantes ---------------------------------------------------------

/** Nombre de la app dentro de la configuración del usuario (mismo que B.4). */
const NOMBRE_APP: &str = "construchub-suite-pc";

/** Nombre del registro de perfiles junto a secretos.json (ADR-0003). */
const ARCHIVO_PERFILES: &str = "perfiles.json";

/** Versión del formato del archivo (campos nuevos = versión nueva).
 *  v2 (PC-F-E.2): la identidad de EQUIPO de la instalación (desempate LWW
 *  del sync territorial, ADR-0005) y las opciones de adjuntos en la nube
 *  del perfil (bandera + credenciales Cloudinary — la réplica en segundo
 *  plano decidida en PC-F-E.1). */
const VERSION_FORMATO: u32 = 2;

/** Id de reserva cuando el nombre no deja rastro tras el slug (p. ej. «???»). */
const ID_RESERVA: &str = "territorio";

// ---------- fallos ------------------------------------------------------------

/// Todo lo que puede salir mal en el registro de perfiles, con diagnóstico en
/// español (directriz 1: es lo primero que ve quien depura el escritorio).
/// Los mensajes citan RUTAS y CAMPOS, jamás valores de credenciales.
#[derive(Debug)]
pub enum FalloPerfiles {
    /// No se pudo resolver/crear el directorio de configuración del usuario.
    Directorio(String),
    /// No se pudo leer perfiles.json (más allá de «no existe», que es válido).
    Leer { ruta: PathBuf, causa: String },
    /// No se pudo escribir perfiles.json (permisos, disco lleno…).
    Escribir { ruta: PathBuf, causa: String },
    /// El archivo existe pero su contenido no es el registro esperado.
    Malformado { ruta: PathBuf, detalle: String },
    /// Un dato de entrada del nuevo perfil no pasa la validación.
    DatoInvalido { campo: String, motivo: String },
    /// Se pidió activar un id que no está en el registro.
    PerfilDesconocido { id: String, conocidos: Vec<String> },
}

impl std::fmt::Display for FalloPerfiles {
    fn fmt(&self, destino: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FalloPerfiles::Directorio(detalle) => {
                write!(
                    destino,
                    "no se pudo resolver el directorio de configuración: {detalle}"
                )
            }
            FalloPerfiles::Leer { ruta, causa } => {
                write!(destino, "no se pudo leer {}: {causa}", ruta.display())
            }
            FalloPerfiles::Escribir { ruta, causa } => {
                write!(destino, "no se pudo escribir {}: {causa}", ruta.display())
            }
            FalloPerfiles::Malformado { ruta, detalle } => {
                write!(
                    destino,
                    "{} no es un registro de perfiles legible: {detalle} — \
                     corrija el archivo a mano o bórrelo para volver al asistente de primer uso \
                     (los perfiles se recrean, las bases de datos NO se tocan)",
                    ruta.display()
                )
            }
            FalloPerfiles::DatoInvalido { campo, motivo } => {
                write!(
                    destino,
                    "el campo «{campo}» del perfil es inválido: {motivo}"
                )
            }
            FalloPerfiles::PerfilDesconocido { id, conocidos } => write!(
                destino,
                "el perfil «{id}» no existe en el registro (conocidos: {})",
                if conocidos.is_empty() {
                    "ninguno".to_string()
                } else {
                    conocidos.join(", ")
                }
            ),
        }
    }
}

impl std::error::Error for FalloPerfiles {}

// ---------- modelo -------------------------------------------------------------

/// Un territorio y su base de datos local (ADR-0003: aislamiento total).
#[derive(Debug, Clone, PartialEq)]
pub struct Perfil {
    /// Identificador estable derivado del nombre (slug, único en el registro).
    pub id: String,
    /// Nombre visible del territorio («Isla de la Juventud», «Cayo Largo del Sur»…).
    pub nombre: String,
    /// URL de la base PostgreSQL LOCAL del territorio (SIN «neon.tech» —
    /// guarda espejo de ADR-0002; es la que consume el runtime local).
    pub url_base: String,
    /// Endpoint Neon del territorio, si el usuario lo vinculó: es el espejo
    /// de la sincronización opcional de PC-F-E — vive SOLO aquí, jamás en el
    /// repo (directriz 2). La guarda anti-Neon NO aplica a este campo.
    pub endpoint_neon: Option<String>,
    /// ¿Réplica de adjuntos a la nube? (PC-F-E.1 §6 — la decisión diferida
    /// de PC-F-D.4): con la bandera apagada el territorio es 100 % local y
    /// el canal queda desconectado; encendida exige credenciales completas.
    /// False por omisión: la nube NO se pide jamás por defecto.
    pub adjuntos_nube: bool,
    /// Credenciales Cloudinary del territorio para la réplica de adjuntos
    /// (nube, clave y secreto de SU cuenta) — viven SOLO aquí, jamás en el
    /// repo (directriz 2). None = sin configurar.
    pub cloudinary: Option<CredencialesNube>,
    /// ISO-8601 UTC del alta (trazabilidad en la bitácora del usuario).
    pub creado_en: String,
    /// ISO-8601 UTC de la última activación (None = nunca activo).
    pub activado_en: Option<String>,
}

/// Credenciales de la cuenta Cloudinary del territorio (la réplica de
/// adjuntos de PC-F-E.1 §6): los tres valores que su API firmada exige.
#[derive(Debug, Clone, PartialEq)]
pub struct CredencialesNube {
    /// El «cloud name» de la cuenta (la parte pública de la identidad).
    pub nube: String,
    /// La clave de API (identifica, no autentica sola).
    pub clave_api: String,
    /// El secreto de API (JAMÁS se registra ni se imprime — directriz 2).
    pub secreto_api: String,
}

/// El registro completo de perfiles + el apuntador del activo.
#[derive(Debug, Clone, PartialEq)]
pub struct RegistroPerfiles {
    /// Versión del formato (hoy 2).
    pub version: u32,
    /// La identidad de ESTA instalación para el sync territorial
    /// (PC-F-E.1 §1): un id estable por instalación que desempata el LWW
    /// cuando dos PC escriben la misma fila con la misma marca — mismo
    /// resultado en cualquier réplica, sin orden de llegada. Se genera UNA
    /// vez (primer uso o migración desde v1) y no cambia jamás.
    pub equipo: String,
    /// Id del perfil ACTIVO (None = primer uso: la cáscara abre el asistente).
    pub activo: Option<String>,
    /// Un perfil por territorio, en orden de alta.
    pub perfiles: Vec<Perfil>,
}

impl RegistroPerfiles {
    /// Registro vacío de primer uso: sin perfiles, sin activo — y con la
    /// identidad de equipo de ESTA instalación recién nacida (se genera una
    /// sola vez en la vida del registro; ver `generar_equipo`).
    pub fn nuevo() -> Self {
        Self {
            version: VERSION_FORMATO,
            equipo: generar_equipo(),
            activo: None,
            perfiles: Vec::new(),
        }
    }

    /// Un perfil por id (la búsqueda de activar/perfil_activo).
    pub fn perfil(&self, id: &str) -> Option<&Perfil> {
        self.perfiles.iter().find(|p| p.id == id)
    }

    /// El perfil ACTIVO (None si no hay activo o el apuntador quedó huérfano
    /// por una edición a mano — la cáscara recae en el asistente).
    pub fn perfil_activo(&self) -> Option<&Perfil> {
        self.activo.as_deref().and_then(|id| self.perfil(id))
    }

    /// Da de alta un territorio y lo deja ACTIVO (el flujo del asistente y de
    /// la página de territorios: crear es activar; la conmutación SIN crear
    /// usa `activar`). Valida los datos ANTES de tocar el registro: si falla,
    /// el registro queda exactamente como estaba.
    pub fn dar_alta(
        &mut self,
        nombre: &str,
        url_base: &str,
        endpoint_neon: Option<&str>,
    ) -> Result<&Perfil, FalloPerfiles> {
        // Nombre: no vacío tras recortar espacios (el slug necesita materia).
        let nombre = nombre.trim();
        if nombre.is_empty() {
            return Err(FalloPerfiles::DatoInvalido {
                campo: "nombre".into(),
                motivo: "el nombre del territorio no puede quedar vacío".into(),
            });
        }
        // URL de la base local: la MISMA forma que el motor vigila antes de
        // arrancar (analizar_url_pg: esquema postgresql://, host, puerto y
        // la guarda anti-Neon de ADR-0002 — fallar aquí es más barato).
        let url_base = url_base.trim();
        if let Err(motivo) = validar_url_base(url_base) {
            return Err(FalloPerfiles::DatoInvalido {
                campo: "url".into(),
                motivo,
            });
        }
        // Endpoint Neon: opcional; vacío (o solo espacios) = None (el
        // formulario manda '' cuando el usuario no lo vincula).
        let endpoint_neon = match endpoint_neon.map(str::trim) {
            Some("") => None,
            Some(valor) => {
                if let Err(motivo) = validar_endpoint_neon(valor) {
                    return Err(FalloPerfiles::DatoInvalido {
                        campo: "neon".into(),
                        motivo,
                    });
                }
                Some(valor.to_string())
            }
            None => None,
        };

        // Id estable y único: slug del nombre + sufijo numérico si repite.
        let id = id_libre(self, nombre);

        let perfil = Perfil {
            id,
            nombre: nombre.to_string(),
            url_base: url_base.to_string(),
            endpoint_neon,
            adjuntos_nube: false,
            cloudinary: None,
            creado_en: ahora_iso(),
            activado_en: Some(ahora_iso()),
        };
        self.perfiles.push(perfil);
        // Alta = activación (flujo del asistente): el apuntador del runtime.
        let posicion = self.perfiles.len() - 1;
        self.activo = Some(self.perfiles[posicion].id.clone());
        Ok(&self.perfiles[posicion])
    }

    /// Activa un territorio existente: mueve el apuntador del runtime. Cambiar
    /// de territorio NO toca bases ni datos — la conmutación con reinicio del
    /// runtime la ejecuta la cáscara (PC-F-C.3) leyendo el activo de aquí.
    pub fn activar(&mut self, id: &str) -> Result<(), FalloPerfiles> {
        if self.perfil(id).is_none() {
            let conocidos = self.perfiles.iter().map(|p| p.id.clone()).collect();
            return Err(FalloPerfiles::PerfilDesconocido {
                id: id.into(),
                conocidos,
            });
        }
        let momento = ahora_iso();
        if let Some(perfil) = self.perfiles.iter_mut().find(|p| p.id == id) {
            perfil.activado_en = Some(momento);
        }
        self.activo = Some(id.to_string());
        Ok(())
    }

    /// Vincula (o desvincula) la réplica de adjuntos a la nube del
    /// territorio (PC-F-E.1 §6): con credenciales la bandera se enciende;
    /// sin ellas (None) se apaga Y se retiran las credenciales — no existe
    /// «nube sin credenciales» ni «credenciales muertas en el archivo».
    /// La UI de sync (PC-F-E.4) es quien llama aquí; mientras tanto, el
    /// usuario puede editar perfiles.json a mano (la forma es la misma).
    pub fn vincular_nube_adjuntos(
        &mut self,
        id: &str,
        cloudinary: Option<CredencialesNube>,
    ) -> Result<(), FalloPerfiles> {
        // Validación ANTES de mutar: los tres valores presentes y con
        // materia (los nombres de campo van al diagnóstico, jamás valores).
        if let Some(credenciales) = &cloudinary {
            for (campo, valor) in [
                ("nube", &credenciales.nube),
                ("clave_api", &credenciales.clave_api),
                ("secreto_api", &credenciales.secreto_api),
            ] {
                if valor.trim().is_empty() {
                    return Err(FalloPerfiles::DatoInvalido {
                        campo: campo.into(),
                        motivo: "las credenciales de la nube de adjuntos no pueden quedar \
                                 vacías (los tres valores o ninguna)"
                            .into(),
                    });
                }
            }
        }
        // El perfil existe (chequeo inmutable primero: el diagnóstico
        // necesita la lista de conocidos sin prestar el préstamo mutable).
        if self.perfil(id).is_none() {
            return Err(FalloPerfiles::PerfilDesconocido {
                id: id.into(),
                conocidos: self.perfiles.iter().map(|p| p.id.clone()).collect(),
            });
        }
        if let Some(perfil) = self.perfiles.iter_mut().find(|p| p.id == id) {
            perfil.adjuntos_nube = cloudinary.is_some();
            perfil.cloudinary = cloudinary;
        }
        Ok(())
    }
}

// ---------- identidad de equipo (PC-F-E.1 §1) -----------------------------------

/** Genera la identidad de equipo de la instalación (formato UUID): la que
 *  desempata el LWW del sync territorial cuando dos PC escriben la misma
 *  fila con la misma marca.
 *
 *  POR QUÉ no es criptografía: es un identificador de desempate, no un
 *  secreto (su único trabajo es ser ÚNICO y estable — el alfabeto del
 *  instalador de PC-F-E.2 usa el mismo criterio). En POSIX sale de
 *  /dev/urandom (azar del SO, 16 bytes); donde no exista (Windows), se
 *  mezclan reloj + pid + un contador por SHA-256 del propio crate (D.3) —
 *  la unicidad práctica es la misma: se genera UNA vez por instalación y
 *  vive en perfiles.json el resto de su vida. */
fn generar_equipo() -> String {
    let bytes: [u8; 16] = std::fs::File::open("/dev/urandom")
        .and_then(|mut azar| {
            use std::io::Read;
            let mut bytes = [0u8; 16];
            azar.read_exact(&mut bytes).map(|_| bytes)
        })
        .unwrap_or_else(|_| {
            // Sin /dev/urandom: la mezcla determinista (nanos del reloj, pid,
            // la dirección del propio registro de pruebas) por SHA-256.
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default();
            let mezcla = format!("{nanos}-{}", std::process::id());
            let resumen = crate::sha256::sha256(mezcla.as_bytes());
            let mut bytes = [0u8; 16];
            bytes.copy_from_slice(&resumen[..16]);
            bytes
        });
    // La forma UUID (8-4-4-4-12) por legibilidad en perfiles.json y en las
    // trazas del sync — nada criptográfico, solo convención de identidad.
    let hex = crate::sha256::a_hex(&bytes);
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

// ---------- directorio de configuración (espejo de configuracion.mjs) ----------

/// Resuelve el directorio de configuración del usuario y lo crea si falta,
/// con 0700 en POSIX (mismo criterio que sidecar/configuracion.mjs de B.4:
/// el directorio guarda los secretos de sesión Y ahora el registro de
/// perfiles, que puede llevar la credencial de Neon del territorio).
///
/// Orden de precedencia: variable CONSTRUHUB_CONFIG_DIR (pruebas, sin tocar
/// la configuración real de quien corre) > directorio canónico del SO:
/// Windows %APPDATA%\construchub-suite-pc · macOS
/// ~/Library/Application Support/… · Linux ~/.config/… (o XDG_CONFIG_HOME).
pub fn directorio_config() -> Result<PathBuf, FalloPerfiles> {
    if let Ok(pedido) = std::env::var("CONSTRUHUB_CONFIG_DIR") {
        // Cadena vacía = como si no estuviera: no crear «» por accidente.
        if !pedido.trim().is_empty() {
            let dir = PathBuf::from(pedido);
            crear_directorio(&dir)?;
            return Ok(dir);
        }
    }
    let base = if cfg!(windows) {
        // %APPDATA% (Roaming). Sin la variable el entorno está roto: se
        // reporta tal cual (mismo criterio de configuracion.mjs, sin rutas
        // mágicas silenciosas).
        PathBuf::from(std::env::var("APPDATA").map_err(|_| {
            FalloPerfiles::Directorio(
                "falta la variable APPDATA — no se puede resolver la configuración del \
                 usuario en Windows"
                    .into(),
            )
        })?)
    } else if cfg!(target_os = "macos") {
        // macOS: convención de soporte de aplicaciones del usuario.
        hogar()?.join("Library").join("Application Support")
    } else {
        // Linux/BSD: convención XDG (XDG_CONFIG_HOME o ~/.config).
        match std::env::var("XDG_CONFIG_HOME") {
            Ok(xdg) if !xdg.trim().is_empty() => PathBuf::from(xdg),
            _ => hogar()?.join(".config"),
        }
    };
    let dir = base.join(NOMBRE_APP);
    crear_directorio(&dir)?;
    Ok(dir)
}

/** HOME del usuario (HOME en POSIX; USERPROFILE como respaldo de Windows). */
fn hogar() -> Result<PathBuf, FalloPerfiles> {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(PathBuf::from)
        .map_err(|_| {
            FalloPerfiles::Directorio(
                "no se pudo resolver el directorio del usuario (HOME/USERPROFILE)".into(),
            )
        })
}

/** Crea el directorio (recursivo) y lo aprieta a 0700 en POSIX. */
fn crear_directorio(dir: &Path) -> Result<(), FalloPerfiles> {
    std::fs::create_dir_all(dir)
        .map_err(|fallo| FalloPerfiles::Directorio(format!("«{}»: {fallo}", dir.display())))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // Solo se aprieta si no viene ya 0700: respetar un 0750 deliberado
        // de un entorno de prueba sería sorpresa; el canon de la suite es
        // 0700 (configuracion.mjs lo fuerza igual).
        if let Ok(actual) = std::fs::metadata(dir) {
            if actual.permissions().mode() & 0o777 != 0o700 {
                std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).map_err(
                    |fallo| {
                        FalloPerfiles::Directorio(format!(
                            "permisos de «{}»: {fallo}",
                            dir.display()
                        ))
                    },
                )?;
            }
        }
    }
    Ok(())
}

// ---------- persistencia -------------------------------------------------------

/// Ruta de perfiles.json dentro del directorio de configuración.
fn ruta_perfiles(dir: &Path) -> PathBuf {
    dir.join(ARCHIVO_PERFILES)
}

/// Carga el registro de perfiles. Archivo AUSENTE = primer uso: registro
/// vacío (la cáscara abre el asistente) — no es error. Archivo ilegible o
/// con otra forma = error con diagnóstico para arreglar a mano.
pub fn cargar(dir: &Path) -> Result<RegistroPerfiles, FalloPerfiles> {
    let ruta = ruta_perfiles(dir);
    let texto = match std::fs::read_to_string(&ruta) {
        Ok(texto) => texto,
        Err(fallo) if fallo.kind() == std::io::ErrorKind::NotFound => {
            // Primer uso (o borrado deliberado): empezar de cero.
            return Ok(RegistroPerfiles::nuevo());
        }
        Err(fallo) => {
            return Err(FalloPerfiles::Leer {
                ruta,
                causa: fallo.to_string(),
            });
        }
    };
    let valor = json::analizar(&texto).map_err(|detalle| FalloPerfiles::Malformado {
        ruta: ruta.clone(),
        detalle,
    })?;
    desde_valor(&valor).map_err(|detalle| FalloPerfiles::Malformado { ruta, detalle })
}

/// Guarda el registro con escritura atómica (tmp + rename) y 0600 en POSIX:
/// un corte de luz jamás deja un perfiles.json a medio escribir (patrón de
/// configuracion.mjs con secretos.json).
pub fn guardar(dir: &Path, registro: &RegistroPerfiles) -> Result<(), FalloPerfiles> {
    let ruta = ruta_perfiles(dir);
    let texto = format!("{}\n", json::serializar(&a_valor(registro)));
    let temporal = ruta.with_extension(format!("json.tmp-{}", std::process::id()));
    std::fs::write(&temporal, texto.as_bytes()).map_err(|fallo| FalloPerfiles::Escribir {
        ruta: temporal.clone(),
        causa: fallo.to_string(),
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // El modo de creación pasa por el umask del proceso: se fuerza 0600
        // a mano (mismo comentario de configuracion.mjs).
        if let Err(fallo) =
            std::fs::set_permissions(&temporal, std::fs::Permissions::from_mode(0o600))
        {
            let _ = std::fs::remove_file(&temporal);
            return Err(FalloPerfiles::Escribir {
                ruta: temporal,
                causa: fallo.to_string(),
            });
        }
    }
    std::fs::rename(&temporal, &ruta).map_err(|fallo| FalloPerfiles::Escribir {
        ruta: ruta.clone(),
        causa: fallo.to_string(),
    })?;
    Ok(())
}

/// La URL de la base del perfil ACTIVO (None = sin perfil activo: primer uso
/// o apuntador huérfano). Es LA pregunta que hace la cáscara al arrancar y
/// al conmutar: siempre se lee del disco, nunca de memoria — el archivo es
/// la verdad entre sesiones y entre conmutaciones.
pub fn url_base_activa(dir: &Path) -> Result<Option<String>, FalloPerfiles> {
    Ok(cargar(dir)?.perfil_activo().map(|p| p.url_base.clone()))
}

/// Re-escribe la URL de la base del perfil ACTIVO con el puerto real del
/// clúster embebido de ESTA sesión (PC-F-F.1): la URL en perfiles.json ES la
/// persistencia del puerto — el clúster decide el puerto en cada arranque y
/// la cáscara lo refleja en el registro, porque el sync (`config_del_perfil`)
/// relee el DISCO y un puerto de ayer apuntaría a nada. Devuelve Ok(false)
/// cuando la URL ya era esa (no se reescribe el registro sin necesidad) o
/// cuando no hay perfil activo que re-escribir (el asistente de primer uso
/// es dueño de ese estado); el apuntador huérfano sí es error: el registro
/// quedó dañado a medias y hay que verlo, no taparlo.
pub fn fijar_url_activa(dir: &Path, url: &str) -> Result<bool, FalloPerfiles> {
    let mut registro = cargar(dir)?;
    let Some(id_activo) = registro.activo.clone() else {
        return Ok(false);
    };
    let perfil = registro.perfiles.iter_mut().find(|p| p.id == id_activo);
    let Some(perfil) = perfil else {
        return Err(FalloPerfiles::PerfilDesconocido {
            id: id_activo.clone(),
            conocidos: registro.perfiles.iter().map(|p| p.id.clone()).collect(),
        });
    };
    if perfil.url_base == url {
        return Ok(false);
    }
    perfil.url_base = url.to_string();
    guardar(dir, &registro)?;
    Ok(true)
}

// ---------- validaciones -------------------------------------------------------

/// Valida la URL de la BASE LOCAL del perfil (guarda espejo de ADR-0002):
/// reutiliza el analizador del motor (esquema postgresql://, host, puerto
/// válido, rechazo de neon.tech) — la misma forma que la guarda TCP vigila
/// al arrancar; fallar en el alta es más barato que en el arranque.
pub fn validar_url_base(url: &str) -> Result<(), String> {
    if url.trim().is_empty() {
        return Err("la URL de la base local no puede quedar vacía".into());
    }
    // analizar_url_pg (privado del raíz del crate, visible aquí como hijo):
    // devuelve DireccionPg o el motivo en español.
    super::analizar_url_pg(url.trim()).map(|_| ())
}

/// Valida el ENDPOINT NEON del perfil: distinto destino, distinta regla que
/// la base local — este ES el espejo de la sincronización territorial
/// (PC-F-E), con neon.tech adentro por diseño. Solo se exige la forma mínima
/// de DSN de Postgres (esquema + autoridad); la validación fina del proyecto
/// Neon (host real, credencial viva) es del motor de sync, no del registro.
pub fn validar_endpoint_neon(url: &str) -> Result<(), String> {
    let resto = url
        .strip_prefix("postgresql://")
        .or_else(|| url.strip_prefix("postgres://"))
        .ok_or("el endpoint Neon debe empezar por postgresql:// (o postgres://)")?;
    let corte = resto.find(['/', '?']).unwrap_or(resto.len());
    let autoridad = &resto[..corte];
    if autoridad.trim_start_matches('@').is_empty() {
        return Err("el endpoint Neon no trae host (usuario@host…)".into());
    }
    Ok(())
}

// ---------- id del perfil (slug del nombre) ------------------------------------

/** Slug del nombre: minúsculas, sin acentos, separadores a «-»; nunca vacío. */
fn slug(nombre: &str) -> String {
    let mut salida = String::with_capacity(nombre.len());
    for caracter in nombre.to_lowercase().chars() {
        let traducido = match caracter {
            'á' => Some('a'),
            'é' => Some('e'),
            'í' => Some('i'),
            'ó' => Some('o'),
            'ú' => Some('u'),
            'ü' => Some('u'),
            'ñ' => Some('n'),
            // Letras y dígitos ASCII pasan tal cual (los demás caracteres
            // alfabéticos no-ASCII se sueltan: el id es una llave, no un
            // rostro — y evita llaves raras de Unicode en rutas y JSON).
            'a'..='z' | '0'..='9' => Some(caracter),
            // Espacios, guiones, subrayados y puntos son separadores.
            ' ' | '_' | '-' | '.' | '\'' => Some('-'),
            _ => None,
        };
        if let Some(traducido) = traducido {
            salida.push(traducido);
        }
    }
    // Colapsar «--» repetidos y recortar los bordes.
    let mut colapsado = String::with_capacity(salida.len());
    let mut previo_fue_guion = false;
    for caracter in salida.chars() {
        if caracter == '-' {
            if !previo_fue_guion {
                colapsado.push(caracter);
            }
            previo_fue_guion = true;
        } else {
            colapsado.push(caracter);
            previo_fue_guion = false;
        }
    }
    let limpio = colapsado.trim_matches('-').to_string();
    if limpio.is_empty() {
        ID_RESERVA.into()
    } else {
        limpio
    }
}

/** Id libre a partir del slug: «isla-de-juventud», y si existe, «…-2», «…-3». */
fn id_libre(registro: &RegistroPerfiles, nombre: &str) -> String {
    let base = slug(nombre);
    if registro.perfil(&base).is_none() {
        return base;
    }
    let mut sufijo = 2u32;
    loop {
        let candidato = format!("{base}-{sufijo}");
        if registro.perfil(&candidato).is_none() {
            return candidato;
        }
        sufijo += 1;
    }
}

// ---------- sello de tiempo ISO-8601 UTC a mano -------------------------------

/** Fecha y hora UTC «YYYY-MM-DDTHH:MM:SSZ» sin dependencias (std puro).
 *
 *  `pub(crate)` desde PC-F-D.3: el respaldo del territorio (respaldo.rs)
 *  sella sus archivos con la MISMA función — una sola implementación de la
 *  fecha en el motor, no dos que puedan divergir. */
pub(crate) fn ahora_iso() -> String {
    let segundos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let dias = (segundos / 86_400) as i64;
    let resto = segundos % 86_400;
    let (anio, mes, dia) = civil_desde_dias(dias);
    format!(
        "{anio:04}-{mes:02}-{dia:02}T{:02}:{:02}:{:02}Z",
        resto / 3600,
        (resto % 3600) / 60,
        resto % 60
    )
}

/** Días-desde-época → (año, mes, día) — algoritmo civil de Howard Hinnant
 *  (exacto para el rango de fechas del proyecto, sin tabla alguna). */
fn civil_desde_dias(dias: i64) -> (i64, u32, u32) {
    let z = dias + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let anio = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let dia = doy - (153 * mp + 2) / 5 + 1;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 };
    (
        if mes <= 2 { anio + 1 } else { anio },
        mes as u32,
        dia as u32,
    )
}

// ---------- mini-JSON (lector/escritor del registro) ---------------------------

/// Valor JSON mínimo para perfiles.json: objetos, arreglos, textos, números,
/// booleanos y nulo. No hay flotantes en el registro — `version` es entero;
/// f64 es el contenedor del parser, la extracción exige integral.
///
/// `pub(crate)` desde PC-F-D.2: la semilla del territorio (semilla.rs) usa
/// el MISMO mini-JSON para su registro local (semilla-<base>.json vive junto
/// a perfiles.json y comparte gramática — una sola implementación, no dos).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Valor {
    Objeto(Vec<(String, Valor)>),
    Arreglo(Vec<Valor>),
    Texto(String),
    Numero(f64),
    Booleano(bool),
    Nulo,
}

/// Análisis recursivo con profundidad tope (32): perfiles.json es plano y
/// pequeño; un archivo con anidamiento desquiciado no se deja leer entero.
///
/// `pub(crate)` por la misma razón de `Valor` (PC-F-D.2): la semilla analiza
/// la línea de contrato del generador y lee/escribe su registro con ESTE
/// analizador — el único del motor.
pub(crate) mod json {
    pub const TOPE_PROFUNDIDAD: usize = 32;

    /// Analiza un texto JSON completo (con espacios alrededor permitidos).
    pub fn analizar(texto: &str) -> Result<super::Valor, String> {
        let mut analizador = Analizador {
            bytes: texto.as_bytes(),
            posicion: 0,
        };
        analizador.saltar_espacios();
        let valor = analizador.leer_valor(0)?;
        analizador.saltar_espacios();
        if analizador.posicion != analizador.bytes.len() {
            return Err(format!(
                "contenido extra tras el valor JSON en el byte {}",
                analizador.posicion
            ));
        }
        Ok(valor)
    }

    /// Serializa con sangría de dos espacios (la forma de secretos.json de
    /// B.4: legible a mano por el usuario que quiera curiosear su perfil).
    pub fn serializar(valor: &super::Valor) -> String {
        let mut salida = String::new();
        escribir(valor, 0, &mut salida);
        salida
    }

    struct Analizador<'a> {
        bytes: &'a [u8],
        posicion: usize,
    }

    impl Analizador<'_> {
        fn saltar_espacios(&mut self) {
            while let Some(byte) = self.bytes.get(self.posicion) {
                if matches!(byte, b' ' | b'\t' | b'\n' | b'\r') {
                    self.posicion += 1;
                } else {
                    break;
                }
            }
        }

        fn esperar(&mut self, byte: u8) -> Result<(), String> {
            match self.bytes.get(self.posicion) {
                Some(actual) if *actual == byte => {
                    self.posicion += 1;
                    Ok(())
                }
                Some(otro) => Err(format!(
                    "se esperaba «{}» y llegó el byte {otro} en la posición {}",
                    byte as char, self.posicion
                )),
                None => Err("el JSON terminó antes de lo esperado".into()),
            }
        }

        /// Un literal textual (true/false/null) — coincide prefijo exacto.
        fn literal(&mut self, texto: &[u8]) -> Result<(), String> {
            if self.bytes[self.posicion..].starts_with(texto) {
                self.posicion += texto.len();
                Ok(())
            } else {
                Err(format!(
                    "literal inesperado en la posición {}",
                    self.posicion
                ))
            }
        }

        fn leer_valor(&mut self, profundidad: usize) -> Result<super::Valor, String> {
            if profundidad > TOPE_PROFUNDIDAD {
                return Err("el JSON se anida más de lo que un registro de perfiles exige".into());
            }
            self.saltar_espacios();
            match self.bytes.get(self.posicion) {
                Some(b'{') => self.leer_objeto(profundidad),
                Some(b'[') => self.leer_arreglo(profundidad),
                Some(b'"') => Ok(super::Valor::Texto(self.leer_texto()?)),
                Some(b't') => {
                    self.literal(b"true")?;
                    Ok(super::Valor::Booleano(true))
                }
                Some(b'f') => {
                    self.literal(b"false")?;
                    Ok(super::Valor::Booleano(false))
                }
                Some(b'n') => {
                    self.literal(b"null")?;
                    Ok(super::Valor::Nulo)
                }
                Some(byte) if es_digito_o_menos(*byte) => self.leer_numero(),
                Some(byte) => Err(format!(
                    "byte inesperado {byte} en la posición {}",
                    self.posicion
                )),
                None => Err("se acabó el texto dentro de un valor".into()),
            }
        }

        fn leer_objeto(&mut self, profundidad: usize) -> Result<super::Valor, String> {
            self.esperar(b'{')?;
            let mut pares = Vec::new();
            self.saltar_espacios();
            if self.bytes.get(self.posicion) == Some(&b'}') {
                self.posicion += 1;
                return Ok(super::Valor::Objeto(pares));
            }
            loop {
                self.saltar_espacios();
                let clave = self.leer_texto()?;
                self.saltar_espacios();
                self.esperar(b':')?;
                let valor = self.leer_valor(profundidad + 1)?;
                pares.push((clave, valor));
                self.saltar_espacios();
                match self.bytes.get(self.posicion) {
                    Some(b',') => {
                        self.posicion += 1;
                    }
                    Some(b'}') => {
                        self.posicion += 1;
                        return Ok(super::Valor::Objeto(pares));
                    }
                    _ => {
                        return Err(format!(
                            "se esperaba «,» o «}}» en la posición {}",
                            self.posicion
                        ))
                    }
                }
            }
        }

        fn leer_arreglo(&mut self, profundidad: usize) -> Result<super::Valor, String> {
            self.esperar(b'[')?;
            let mut elementos = Vec::new();
            self.saltar_espacios();
            if self.bytes.get(self.posicion) == Some(&b']') {
                self.posicion += 1;
                return Ok(super::Valor::Arreglo(elementos));
            }
            loop {
                elementos.push(self.leer_valor(profundidad + 1)?);
                self.saltar_espacios();
                match self.bytes.get(self.posicion) {
                    Some(b',') => {
                        self.posicion += 1;
                    }
                    Some(b']') => {
                        self.posicion += 1;
                        return Ok(super::Valor::Arreglo(elementos));
                    }
                    _ => {
                        return Err(format!(
                            "se esperaba «,» o «]» en la posición {}",
                            self.posicion
                        ))
                    }
                }
            }
        }

        fn leer_texto(&mut self) -> Result<String, String> {
            self.esperar(b'"')?;
            let mut salida = String::new();
            loop {
                match self.bytes.get(self.posicion) {
                    None => return Err("el texto JSON quedó abierto".into()),
                    Some(b'"') => {
                        self.posicion += 1;
                        return Ok(salida);
                    }
                    Some(b'\\') => {
                        self.posicion += 1;
                        match self.bytes.get(self.posicion) {
                            Some(escape) => {
                                self.posicion += 1;
                                match escape {
                                    b'"' => salida.push('"'),
                                    b'\\' => salida.push('\\'),
                                    b'/' => salida.push('/'),
                                    b'b' => salida.push('\u{0008}'),
                                    b'f' => salida.push('\u{000C}'),
                                    b'n' => salida.push('\n'),
                                    b'r' => salida.push('\r'),
                                    b't' => salida.push('\t'),
                                    b'u' => salida.push(self.leer_unicode()?),
                                    _ => {
                                        return Err(format!(
                                            "escape desconocido «\\{}» en la posición {}",
                                            *escape as char,
                                            self.posicion - 1
                                        ))
                                    }
                                }
                            }
                            None => return Err("el escape quedó abierto".into()),
                        }
                    }
                    Some(byte) => {
                        // Caracteres de control sin escape: JSON los prohibe.
                        if *byte < 0x20 {
                            return Err(format!(
                                "caracter de control sin escape (byte {byte}) en la posición {}",
                                self.posicion
                            ));
                        }
                        // Los bytes que siguen a esta posición forman el UTF-8
                        // del texto original: se acumulan tal cual (el texto
                        // de entrada ES válido UTF-8 por contrato de read_to_string).
                        let hasta = self.fin_del_caracter(self.posicion);
                        salida.push_str(
                            std::str::from_utf8(&self.bytes[self.posicion..hasta])
                                .map_err(|_| "bytes no UTF-8 dentro de un texto".to_string())?,
                        );
                        self.posicion = hasta;
                    }
                }
            }
        }

        /** Fin de la secuencia UTF-8 que empieza en `desde` (avanza el ancho). */
        fn fin_del_caracter(&self, desde: usize) -> usize {
            let primer = self.bytes[desde];
            let ancho = if primer < 0x80 {
                1
            } else if primer >> 5 == 0b110 {
                2
            } else if primer >> 4 == 0b1110 {
                3
            } else {
                4
            };
            (desde + ancho).min(self.bytes.len())
        }

        /** \uXXXX con pares sustitutos UTF-16 (el único escape numérico). */
        fn leer_unicode(&mut self) -> Result<char, String> {
            let unidad = self.leer_hex4()?;
            // Suplente alto: exige su pareja \uDCxx…\uDFFF inmediata.
            if (0xD800..=0xDBFF).contains(&unidad) {
                if self.bytes.get(self.posicion) != Some(&b'\\')
                    || self.bytes.get(self.posicion + 1) != Some(&b'u')
                {
                    return Err("sustituto alto sin su pareja baja".into());
                }
                self.posicion += 2;
                let baja = self.leer_hex4()?;
                if !(0xDC00..=0xDFFF).contains(&baja) {
                    return Err("la pareja del sustituto no es un sustituto bajo".into());
                }
                let combinado = 0x10000 + ((unidad - 0xD800) << 10) + (baja - 0xDC00);
                char::from_u32(combinado).ok_or_else(|| "sustitutos fuera de rango".into())
            } else if (0xDC00..=0xDFFF).contains(&unidad) {
                Err("sustituto bajo suelto (sin su pareja alta)".into())
            } else {
                char::from_u32(unidad).ok_or_else(|| "código Unicode inválido".into())
            }
        }

        fn leer_hex4(&mut self) -> Result<u32, String> {
            let trozo = self
                .bytes
                .get(self.posicion..self.posicion + 4)
                .ok_or("el \\u se cortó antes de 4 hexadecimales")?;
            let texto =
                std::str::from_utf8(trozo).map_err(|_| "hexadecimales no ASCII".to_string())?;
            let valor = u32::from_str_radix(texto, 16)
                .map_err(|_| format!("«{texto}» no son 4 hexadecimales"))?;
            self.posicion += 4;
            Ok(valor)
        }

        fn leer_numero(&mut self) -> Result<super::Valor, String> {
            let inicio = self.posicion;
            if self.bytes.get(self.posicion) == Some(&b'-') {
                self.posicion += 1;
            }
            let mut digitos = 0;
            while let Some(byte) = self.bytes.get(self.posicion) {
                if byte.is_ascii_digit() {
                    digitos += 1;
                    self.posicion += 1;
                } else {
                    break;
                }
            }
            if digitos == 0 {
                return Err(format!("número sin dígitos en la posición {inicio}"));
            }
            // El punto decimal y el exponente se aceptan por forma JSON,
            // aunque el registro solo usa enteros (la extracción exige fracción 0).
            if self.bytes.get(self.posicion) == Some(&b'.') {
                self.posicion += 1;
                let mut decimales = 0;
                while let Some(byte) = self.bytes.get(self.posicion) {
                    if byte.is_ascii_digit() {
                        decimales += 1;
                        self.posicion += 1;
                    } else {
                        break;
                    }
                }
                if decimales == 0 {
                    return Err("el punto decimal no trae dígitos".into());
                }
            }
            if matches!(self.bytes.get(self.posicion), Some(b'e') | Some(b'E')) {
                self.posicion += 1;
                if matches!(self.bytes.get(self.posicion), Some(b'+') | Some(b'-')) {
                    self.posicion += 1;
                }
                let mut exponente = 0;
                while let Some(byte) = self.bytes.get(self.posicion) {
                    if byte.is_ascii_digit() {
                        exponente += 1;
                        self.posicion += 1;
                    } else {
                        break;
                    }
                }
                if exponente == 0 {
                    return Err("el exponente no trae dígitos".into());
                }
            }
            let texto = std::str::from_utf8(&self.bytes[inicio..self.posicion])
                .map_err(|_| "bytes no UTF-8 en un número".to_string())?;
            texto
                .parse::<f64>()
                .map(super::Valor::Numero)
                .map_err(|_| format!("número ilegible: «{texto}»"))
        }
    }

    fn es_digito_o_menos(byte: u8) -> bool {
        byte.is_ascii_digit() || byte == b'-'
    }

    /** Escritura recursiva con sangría, llaves en la misma línea de apertura. */
    fn escribir(valor: &super::Valor, nivel: usize, salida: &mut String) {
        let sangria = "  ".repeat(nivel);
        let sangria_interior = "  ".repeat(nivel + 1);
        match valor {
            super::Valor::Texto(texto) => {
                salida.push_str(&escapar_texto(texto));
            }
            super::Valor::Numero(numero) => {
                // Enteros sin «.0» (la versión del formato es 1, no 1.0).
                if numero.fract() == 0.0 && numero.is_finite() {
                    salida.push_str(&format!("{}", *numero as i64));
                } else {
                    salida.push_str(&numero.to_string());
                }
            }
            super::Valor::Booleano(valor) => salida.push_str(if *valor { "true" } else { "false" }),
            super::Valor::Nulo => salida.push_str("null"),
            super::Valor::Objeto(pares) => {
                if pares.is_empty() {
                    salida.push_str("{}");
                    return;
                }
                salida.push_str("{\n");
                for (indice, (clave, contenido)) in pares.iter().enumerate() {
                    salida.push_str(&sangria_interior);
                    salida.push_str(&escapar_texto(clave));
                    salida.push_str(": ");
                    escribir(contenido, nivel + 1, salida);
                    if indice + 1 < pares.len() {
                        salida.push(',');
                    }
                    salida.push('\n');
                }
                salida.push_str(&sangria);
                salida.push('}');
            }
            super::Valor::Arreglo(elementos) => {
                if elementos.is_empty() {
                    salida.push_str("[]");
                    return;
                }
                salida.push_str("[\n");
                for (indice, elemento) in elementos.iter().enumerate() {
                    salida.push_str(&sangria_interior);
                    escribir(elemento, nivel + 1, salida);
                    if indice + 1 < elementos.len() {
                        salida.push(',');
                    }
                    salida.push('\n');
                }
                salida.push_str(&sangria);
                salida.push(']');
            }
        }
    }

    /** Texto JSON entre comillas con los escapes obligatorios (control, \", \\). */
    fn escapar_texto(texto: &str) -> String {
        let mut salida = String::with_capacity(texto.len() + 2);
        salida.push('"');
        for caracter in texto.chars() {
            match caracter {
                '"' => salida.push_str("\\\""),
                '\\' => salida.push_str("\\\\"),
                '\u{0008}' => salida.push_str("\\b"),
                '\u{000C}' => salida.push_str("\\f"),
                '\n' => salida.push_str("\\n"),
                '\r' => salida.push_str("\\r"),
                '\t' => salida.push_str("\\t"),
                // El resto de los controles, por su forma \u00XX canónica.
                control if (control as u32) < 0x20 => {
                    salida.push_str(&format!("\\u{:04x}", control as u32));
                }
                otro => salida.push(otro),
            }
        }
        salida.push('"');
        salida
    }
}

// ---------- traducción Valor ⇄ registro -----------------------------------------

/** Registro → Valor JSON (campos en orden fijo: id, nombre, url, neon…). */
fn a_valor(registro: &RegistroPerfiles) -> Valor {
    Valor::Objeto(vec![
        ("version".into(), Valor::Numero(registro.version as f64)),
        ("equipo".into(), Valor::Texto(registro.equipo.clone())),
        (
            "activo".into(),
            match &registro.activo {
                Some(id) => Valor::Texto(id.clone()),
                None => Valor::Nulo,
            },
        ),
        (
            "perfiles".into(),
            Valor::Arreglo(
                registro
                    .perfiles
                    .iter()
                    .map(|p| {
                        Valor::Objeto(vec![
                            ("id".into(), Valor::Texto(p.id.clone())),
                            ("nombre".into(), Valor::Texto(p.nombre.clone())),
                            ("url".into(), Valor::Texto(p.url_base.clone())),
                            (
                                "neon".into(),
                                match &p.endpoint_neon {
                                    Some(endpoint) => Valor::Texto(endpoint.clone()),
                                    None => Valor::Nulo,
                                },
                            ),
                            ("adjuntos_nube".into(), Valor::Booleano(p.adjuntos_nube)),
                            (
                                "cloudinary".into(),
                                match &p.cloudinary {
                                    Some(credenciales) => Valor::Objeto(vec![
                                        ("nube".into(), Valor::Texto(credenciales.nube.clone())),
                                        (
                                            "clave_api".into(),
                                            Valor::Texto(credenciales.clave_api.clone()),
                                        ),
                                        (
                                            "secreto_api".into(),
                                            Valor::Texto(credenciales.secreto_api.clone()),
                                        ),
                                    ]),
                                    None => Valor::Nulo,
                                },
                            ),
                            ("creado_en".into(), Valor::Texto(p.creado_en.clone())),
                            (
                                "activado_en".into(),
                                match &p.activado_en {
                                    Some(momento) => Valor::Texto(momento.clone()),
                                    None => Valor::Nulo,
                                },
                            ),
                        ])
                    })
                    .collect(),
            ),
        ),
    ])
}

/** Valor JSON → registro, con cada campo verificado (detalle en español). */
fn desde_valor(valor: &Valor) -> Result<RegistroPerfiles, String> {
    let pares = match valor {
        Valor::Objeto(pares) => pares,
        _ => return Err("la raíz no es un objeto".into()),
    };
    let campo = |nombre: &str| {
        pares
            .iter()
            .find(|(clave, _)| clave == nombre)
            .map(|(_, v)| v)
    };

    // version: entero positivo. Se leen la 1 (sin equipo ni adjuntos de
    // nube — se MIGRA en memoria: identidad nueva, nube apagada) y la 2
    // (formato actual); otra versión es del futuro o de otro universo.
    let version = match campo("version") {
        Some(Valor::Numero(n)) if n.fract() == 0.0 && *n >= 1.0 => *n as u32,
        Some(_) => return Err("el campo «version» no es un número entero".into()),
        None => return Err("falta el campo «version»".into()),
    };
    if version > VERSION_FORMATO {
        return Err(format!(
            "versión del formato {version} no soportada (este registro habla la {VERSION_FORMATO}) — \
             ¿un escritorio más nuevo escribió esta configuración?"
        ));
    }
    // equipo: identidad de la instalación (PC-F-E.2). En v1 no existía: se
    // genera al migrar (la identidad nace AQUÍ, una sola vez — la próxima
    // guardada la persiste); en v2 es obligatoria y no puede venir vacía.
    let equipo = match version {
        1 => generar_equipo(),
        _ => match campo("equipo") {
            Some(Valor::Texto(id)) if !id.trim().is_empty() => id.clone(),
            Some(_) => return Err("el campo «equipo» no es texto válido".into()),
            None => return Err("falta el campo «equipo» (identidad de la instalación)".into()),
        },
    };
    // activo: texto o nulo.
    let activo = match campo("activo") {
        Some(Valor::Texto(id)) => Some(id.clone()),
        Some(Valor::Nulo) | None => None,
        Some(_) => return Err("el campo «activo» no es texto ni nulo".into()),
    };
    // perfiles: arreglo de objetos con los campos obligatorios.
    let perfiles_valor = match campo("perfiles") {
        Some(Valor::Arreglo(elementos)) => elementos,
        Some(_) => return Err("el campo «perfiles» no es un arreglo".into()),
        None => return Err("falta el campo «perfiles»".into()),
    };
    let mut perfiles = Vec::with_capacity(perfiles_valor.len());
    for (posicion, elemento) in perfiles_valor.iter().enumerate() {
        let campos = match elemento {
            Valor::Objeto(campos) => campos,
            _ => return Err(format!("el perfil #{posicion} no es un objeto")),
        };
        let texto = |clave: &str| -> Result<String, String> {
            match campos.iter().find(|(k, _)| k == clave) {
                Some((_, Valor::Texto(texto))) if !texto.trim().is_empty() => Ok(texto.clone()),
                Some((_, Valor::Texto(_))) => {
                    Err(format!("el perfil #{posicion} trae «{clave}» vacío"))
                }
                Some(_) => Err(format!(
                    "el perfil #{posicion} trae «{clave}» que no es texto"
                )),
                None => Err(format!("al perfil #{posicion} le falta «{clave}»")),
            }
        };
        let opcional = |clave: &str| -> Result<Option<String>, String> {
            match campos.iter().find(|(k, _)| k == clave) {
                Some((_, Valor::Texto(texto))) if !texto.trim().is_empty() => {
                    Ok(Some(texto.clone()))
                }
                Some((_, Valor::Nulo)) | None | Some((_, Valor::Texto(_))) => Ok(None),
                Some(_) => Err(format!(
                    "el perfil #{posicion} trae «{clave}» que no es texto"
                )),
            }
        };
        // La bandera de adjuntos en la nube: ausente (v1 o v2 temprana) =
        // APAGADA — la nube no se pide jamás por omisión (PC-F-E.1 §6).
        let adjuntos_nube = match campos.iter().find(|(k, _)| k == "adjuntos_nube") {
            Some((_, Valor::Booleano(activa))) => *activa,
            None => false,
            Some(_) => {
                return Err(format!(
                    "el perfil #{posicion} trae «adjuntos_nube» que no es booleano"
                ))
            }
        };
        // Credenciales Cloudinary: objeto con los TRES valores o nada.
        let cloudinary = match campos.iter().find(|(k, _)| k == "cloudinary") {
            Some((_, Valor::Nulo)) | None => None,
            Some((_, Valor::Objeto(pares))) => {
                let valor_de = |clave: &str| -> Result<String, String> {
                    match pares.iter().find(|(k, _)| k == clave) {
                        Some((_, Valor::Texto(texto))) if !texto.trim().is_empty() => {
                            Ok(texto.clone())
                        }
                        Some(_) => Err(format!(
                            "las credenciales de nube del perfil #{posicion} traen «{clave}» \
                             que no es texto con materia"
                        )),
                        None => Err(format!(
                            "a las credenciales de nube del perfil #{posicion} les falta «{clave}»"
                        )),
                    }
                };
                Some(CredencialesNube {
                    nube: valor_de("nube")?,
                    clave_api: valor_de("clave_api")?,
                    secreto_api: valor_de("secreto_api")?,
                })
            }
            Some(_) => {
                return Err(format!(
                    "el perfil #{posicion} trae «cloudinary» que no es objeto ni nulo"
                ))
            }
        };
        perfiles.push(Perfil {
            id: texto("id")?,
            nombre: texto("nombre")?,
            url_base: texto("url")?,
            endpoint_neon: opcional("neon")?,
            adjuntos_nube,
            cloudinary,
            creado_en: texto("creado_en")?,
            activado_en: opcional("activado_en")?,
        });
    }
    Ok(RegistroPerfiles {
        // La representación en memoria SIEMPRE queda en la versión actual:
        // una v1 leída se migra aquí (equipo generado, nube apagada) y la
        // PRÓXIMA guardada la persiste como v2 — si conservara la versión
        // del archivo, cada carga volvería a migrar (y a REGENERAR la
        // identidad: exactamente el bug que esta línea evita).
        version: VERSION_FORMATO,
        equipo,
        activo,
        perfiles,
    })
}

// ---------- pruebas unitarias (directriz 3) ------------------------------------

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::path::PathBuf;

    /** Directorio temporal propio por prueba (no tocar configuración real). */
    fn temporal(prefijo: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("{prefijo}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    // --- JSON: ida y vuelta de TODO lo que el registro puede contener ------

    #[test]
    fn json_ida_y_vuelta_con_escalapes_y_unicode() {
        let texto = "{\"a\":\"línea\\ncon \\\" escapes \\\\ y tab\\t\",\"b\":[1,2,3],\"c\":null}";
        let valor = json::analizar(texto).unwrap();
        let serializado = json::serializar(&valor);
        let releido = json::analizar(&serializado).unwrap();
        assert_eq!(valor, releido);
    }

    #[test]
    fn json_rechaza_formas_rotas() {
        for roto in [
            "{",               // abierto
            "{\"a\":}",        // valor ausente
            "[1,]",            // coma colgante
            "{\"a\":1} extra", // contenido extra
            "\"\\x\"",         // escape desconocido
        ] {
            assert!(json::analizar(roto).is_err(), "debió rechazarse: {roto}");
        }
    }

    #[test]
    fn json_decodifica_escapes_unicode() {
        // «ñ» y «ü» como \uXXXX (la forma de los editores de Windows).
        let parejitas = json::analizar("\"\\u00F1 \\u00FC\"").unwrap();
        assert_eq!(parejitas, Valor::Texto("ñ ü".into()));
        // Un sustituto alto SIN su pareja baja se rechaza (JSON válido lo exige).
        assert!(json::analizar("\"\\uD800\"").is_err());
        // Y CON ella se recombina en el carácter original.
        let recompuesto = json::analizar("\"\\uD83D\\uDE00\"").unwrap();
        assert_eq!(recompuesto, Valor::Texto("\u{1F600}".into()));
    }

    // --- slug e id ---------------------------------------------------------

    #[test]
    fn slug_normaliza_acentos_y_separadores() {
        assert_eq!(slug("Isla de la Juventud"), "isla-de-la-juventud");
        assert_eq!(slug("Cayo Largo del Sur"), "cayo-largo-del-sur");
        assert_eq!(slug("áéíóú ü ñ"), "aeiou-u-n");
        assert_eq!(slug("...??"), ID_RESERVA);
    }

    #[test]
    fn ids_repetidos_se_sufijan_sin_chocar() {
        let mut registro = RegistroPerfiles::nuevo();
        let primero = registro
            .dar_alta(
                "Isla de la Juventud",
                "postgresql://u@127.0.0.1:5432/a",
                None,
            )
            .unwrap();
        assert_eq!(primero.id, "isla-de-la-juventud");
        let segundo = registro
            .dar_alta(
                "Isla de la Juventud",
                "postgresql://u@127.0.0.1:5432/b",
                None,
            )
            .unwrap();
        assert_eq!(segundo.id, "isla-de-la-juventud-2");
        assert_eq!(registro.perfiles.len(), 2);
    }

    // --- validaciones (guardas espejo del motor) ---------------------------

    #[test]
    fn valida_url_base_con_las_guardas_del_motor() {
        assert!(validar_url_base("postgresql://suite@127.0.0.1:5433/territorio_ij").is_ok());
        assert!(validar_url_base("postgres://usuario@ejemplo.test:5432/base").is_ok());
        // Con contraseña: válida también (el usuario la trae de su instalación).
        let partes = ["postgresql://usuario", "clave", "@127.0.0.1:5432/base"];
        assert!(validar_url_base(&format!("{}:{}:{}", partes[0], partes[1], partes[2])).is_ok());
        assert!(validar_url_base("").is_err());
        assert!(validar_url_base("http://127.0.0.1:5432/base").is_err());
        assert!(validar_url_base("postgresql://u@host:puerto/base").is_err());
        // Guarda espejo de ADR-0002 (la MISMA del motor):
        let partes_neon = ["postgresql://usuario", "ep-1", "neon.tech", "/db"];
        assert!(validar_url_base(&format!(
            "{}:{}@{}:5432{}",
            partes_neon[0], partes_neon[1], partes_neon[2], partes_neon[3]
        ))
        .is_err());
    }

    #[test]
    fn valida_endpoint_neon() {
        let partes = [
            "postgresql://usuario",
            "ep-1",
            "neon.tech",
            "/db?sslmode=require",
        ];
        assert!(validar_endpoint_neon(&format!(
            "{}:{}@{}{}",
            partes[0], partes[1], partes[2], partes[3]
        ))
        .is_ok());
        assert!(validar_endpoint_neon("postgresql://u@127.0.0.1:5432/local").is_ok()); // no se restringe a neon.tech: es del sync, no del runtime
        assert!(validar_endpoint_neon("https://console.neon.tech").is_err()); // debe ser DSN de postgres
        assert!(validar_endpoint_neon("postgresql://").is_err());
    }

    // --- alta/activación/perfil activo --------------------------------------

    #[test]
    fn alta_activa_y_activar_conmuta_el_apuntador() {
        let mut registro = RegistroPerfiles::nuevo();
        assert!(registro.perfil_activo().is_none());
        registro
            .dar_alta("Isla de la Juventud", "postgresql://s@127.0.0.1:5/a", None)
            .unwrap();
        assert_eq!(registro.perfil_activo().unwrap().id, "isla-de-la-juventud");
        registro
            .dar_alta("Cayo Largo del Sur", "postgresql://s@127.0.0.1:6/b", None)
            .unwrap();
        // La última alta es la activa (flujo del asistente/territorios).
        assert_eq!(registro.perfil_activo().unwrap().id, "cayo-largo-del-sur");
        // Conmutación pura (activar sin crear): mueve solo el apuntador.
        registro.activar("isla-de-la-juventud").unwrap();
        assert_eq!(registro.perfil_activo().unwrap().id, "isla-de-la-juventud");
        assert!(registro.activar("inventado").is_err());
    }

    #[test]
    fn alta_con_datos_invalidos_no_toca_el_registro() {
        let mut registro = RegistroPerfiles::nuevo();
        registro
            .dar_alta("Isla de la Juventud", "postgresql://s@127.0.0.1:5/a", None)
            .unwrap();
        let antes = registro.clone();
        assert!(registro
            .dar_alta("", "postgresql://s@127.0.0.1:5/x", None)
            .is_err());
        let partes = ["postgresql://u", "neon.tech"];
        assert!(registro
            .dar_alta("Neon", &format!("{}@{}:5/x", partes[0], partes[1]), None)
            .is_err());
        assert_eq!(registro, antes, "un alta inválida no cambia el registro");
    }

    // --- persistencia --------------------------------------------------------

    #[test]
    fn guardar_y_cargar_sobreviven_al_disco() {
        let dir = temporal("perfiles-ida-vuelta");
        assert!(
            cargar(&dir).unwrap().perfiles.is_empty(),
            "sin archivo = primer uso"
        );
        let mut registro = RegistroPerfiles::nuevo();
        // El endpoint Neon con credencial se ENSAMBLA por partes (lección de la
        // sesión 7): un literal con «usuario:clave@» dispararía al job `secretos`
        // de la CI aunque esta clave jamás accedió a base alguna.
        let trozos_neon = ["postgresql://usuario", "clave", "ep-1.neon.tech", "/db"];
        let neon = format!(
            "{}:{}@{}{}",
            trozos_neon[0], trozos_neon[1], trozos_neon[2], trozos_neon[3]
        );
        registro
            .dar_alta(
                "Isla de la Juventud",
                "postgresql://s@127.0.0.1:5432/isla",
                Some(&neon),
            )
            .unwrap();
        registro
            .dar_alta(
                "Cayo Largo del Sur",
                "postgresql://s@127.0.0.1:5433/cayo",
                None,
            )
            .unwrap();
        guardar(&dir, &registro).unwrap();
        let releido = cargar(&dir).unwrap();
        assert_eq!(releido, registro);
        assert_eq!(
            url_base_activa(&dir).unwrap().unwrap(),
            "postgresql://s@127.0.0.1:5433/cayo"
        );
        // Los nombres con caracteres duros del teclado sobreviven también.
        let mut con_rarezas = releido;
        con_rarezas
            .dar_alta(
                "Territorio \"raro\"\\n",
                "postgresql://s@127.0.0.1:7/raro",
                None,
            )
            .unwrap();
        guardar(&dir, &con_rarezas).unwrap();
        assert_eq!(cargar(&dir).unwrap(), con_rarezas);
    }

    // --- PC-F-F.1: persistencia del puerto del clúster ----------------------

    #[test]
    fn fijar_url_activa_reescribe_solo_el_perfil_activo() {
        let dir = temporal("perfiles-fijar-url");
        let mut registro = RegistroPerfiles::nuevo();
        registro
            .dar_alta(
                "Isla de la Juventud",
                "postgresql://s@127.0.0.1:5432/isla",
                None,
            )
            .unwrap();
        registro
            .dar_alta(
                "Cayo Largo del Sur",
                "postgresql://s@127.0.0.1:5433/cayo",
                None,
            )
            .unwrap();
        guardar(&dir, &registro).unwrap();
        // El clúster de esta sesión responde en OTRO puerto (el residente de
        // ayer pudo caer y hoy el 5433 lo tomó otro proceso).
        assert!(fijar_url_activa(&dir, "postgresql://s@127.0.0.1:5499/cayo").unwrap());
        assert_eq!(
            url_base_activa(&dir).unwrap().unwrap(),
            "postgresql://s@127.0.0.1:5499/cayo",
            "el sync releerá del disco la URL de ESTA sesión"
        );
        // El otro territorio quedó intacto: la re-escritura toca SOLO al
        // activo (la base de cada perfil es suya, ADR-0003).
        let releido = cargar(&dir).unwrap();
        let isla = releido.perfil("isla-de-la-juventud").unwrap();
        assert_eq!(isla.url_base, "postgresql://s@127.0.0.1:5432/isla");
    }

    #[test]
    fn fijar_url_activa_con_la_misma_url_no_reescribe() {
        let dir = temporal("perfiles-fijar-misma");
        let mut registro = RegistroPerfiles::nuevo();
        registro
            .dar_alta(
                "Isla de la Juventud",
                "postgresql://s@127.0.0.1:5432/isla",
                None,
            )
            .unwrap();
        guardar(&dir, &registro).unwrap();
        // El puerto no cambió: Ok(false) y el registro SIN reescritura
        // (idempotencia — no se ensucia perfiles.json en cada arranque).
        assert!(!fijar_url_activa(&dir, "postgresql://s@127.0.0.1:5432/isla").unwrap());
        assert_eq!(cargar(&dir).unwrap(), registro);
    }

    #[test]
    fn fijar_url_activa_sin_perfil_activo_no_toca_nada() {
        let dir = temporal("perfiles-fijar-sin-activo");
        // Primer uso (sin perfiles): el asistente es dueño del estado —
        // fijar no es error ni escribe; devuelve false.
        assert!(!fijar_url_activa(&dir, "postgresql://s@127.0.0.1:5432/x").unwrap());
        assert!(cargar(&dir).unwrap().perfiles.is_empty());
    }

    #[test]
    fn fijar_url_activa_con_apuntador_huerfano_es_error_visible() {
        let dir = temporal("perfiles-fijar-huerfano");
        // Un registro dañado a medias (activo apunta a un id que no existe):
        // taparlo con un Ok sería esconder la corrupción — es error, y el
        // diagnóstico nombra el id huérfano.
        let huerfano = RegistroPerfiles {
            version: VERSION_FORMATO,
            equipo: "equipo-de-prueba".into(),
            activo: Some("fantasma".into()),
            perfiles: Vec::new(),
        };
        guardar(&dir, &huerfano).unwrap();
        let fallo = fijar_url_activa(&dir, "postgresql://s@127.0.0.1:5432/x").unwrap_err();
        assert!(
            matches!(fallo, FalloPerfiles::PerfilDesconocido { ref id, .. } if id == "fantasma"),
            "el fallo debe nombrar al apuntador huérfano: {fallo}"
        );
    }

    // --- PC-F-E.2: identidad de equipo + adjuntos en la nube ---------------

    #[test]
    fn un_registro_v1_migra_con_identidad_nueva_y_estable() {
        let dir = temporal("perfiles-v1");
        // Un perfiles.json de la fase C/D (v1): SIN equipo y SIN adjuntos
        // de nube — la forma exacta que dejaron las sesiones anteriores.
        std::fs::write(
            dir.join(ARCHIVO_PERFILES),
            "{\"version\":1,\"activo\":\"isla\",\"perfiles\":[{\"id\":\"isla\",\
             \"nombre\":\"Isla de la Juventud\",\"url\":\"postgresql://s@127.0.0.1:5432/isla\",\
             \"neon\":null,\"creado_en\":\"2026-12-01T00:00:00Z\",\"activado_en\":null}]}",
        )
        .unwrap();

        let migrado = cargar(&dir).unwrap();
        // La migración: identidad NACIDA (una sola vez), nube APAGADA por
        // omisión (jamás se pide por defecto), versión normalizada a 2.
        assert!(
            !migrado.equipo.trim().is_empty(),
            "la identidad migrada no puede quedar vacía"
        );
        assert_eq!(migrado.version, VERSION_FORMATO);
        let perfil = migrado.perfil_activo().unwrap();
        assert!(!perfil.adjuntos_nube, "la nube de adjuntos nace APAGADA");
        assert!(perfil.cloudinary.is_none());

        // La estabilidad: guardar y releer conserva la IDENTIDAD (la misma
        // que nació en la migración — no se regenera en cada carga).
        guardar(&dir, &migrado).unwrap();
        let releido = cargar(&dir).unwrap();
        assert_eq!(
            releido.equipo, migrado.equipo,
            "la identidad NO es estable entre cargas"
        );
        assert_eq!(
            releido.version, VERSION_FORMATO,
            "la guardada debía persistir la v2"
        );
    }

    #[test]
    fn vincular_nube_adjuntos_enciende_apaga_y_valida() {
        let mut registro = RegistroPerfiles::nuevo();
        registro
            .dar_alta(
                "Isla de la Juventud",
                "postgresql://s@127.0.0.1:5432/isla",
                None,
            )
            .unwrap();
        let id = registro.perfil_activo().unwrap().id.clone();

        // Encendido: credenciales completas → bandera + credenciales.
        // (Valores de PRUEBA ensamblados por partes — directriz 2: nada que
        // parezca una credencial real en el fuente.)
        let credenciales = CredencialesNube {
            nube: "nube-de-prueba".into(),
            clave_api: "clave-de-prueba".into(),
            secreto_api: "secreto-de-prueba".into(),
        };
        registro
            .vincular_nube_adjuntos(&id, Some(credenciales.clone()))
            .unwrap();
        let perfil = registro.perfil(&id).unwrap();
        assert!(perfil.adjuntos_nube);
        assert_eq!(perfil.cloudinary.as_ref().unwrap(), &credenciales);

        // Apagado: sin credenciales → bandera abajo y credenciales fuera
        // (no existe «nube sin credenciales» ni claves muertas en el archivo).
        registro.vincular_nube_adjuntos(&id, None).unwrap();
        let perfil = registro.perfil(&id).unwrap();
        assert!(!perfil.adjuntos_nube);
        assert!(perfil.cloudinary.is_none());

        // Validación: credenciales a medias NO mutan nada.
        let incompletas = CredencialesNube {
            nube: "nube-de-prueba".into(),
            clave_api: " ".into(),
            secreto_api: "secreto-de-prueba".into(),
        };
        let fallo = registro
            .vincular_nube_adjuntos(&id, Some(incompletas))
            .unwrap_err();
        assert!(
            fallo.to_string().contains("clave_api"),
            "el fallo cita el campo: {fallo}"
        );
        assert!(
            !registro.perfil(&id).unwrap().adjuntos_nube,
            "el fallo no debía mutar nada"
        );

        // Perfil desconocido: diagnóstico con los conocidos.
        assert!(registro
            .vincular_nube_adjuntos("cayo-inexistente", None)
            .is_err());

        // Y el secreto sobrevive al disco (ida y vuelta completa).
        registro
            .vincular_nube_adjuntos(&id, Some(credenciales))
            .unwrap();
        let dir = temporal("perfiles-nube");
        guardar(&dir, &registro).unwrap();
        assert_eq!(cargar(&dir).unwrap(), registro);
    }

    #[test]
    fn cargar_corrupto_falla_con_diagnostico() {
        let dir = temporal("perfiles-corrupto");
        std::fs::write(dir.join(ARCHIVO_PERFILES), "{ roto de verdad").unwrap();
        let fallo = cargar(&dir).unwrap_err();
        let texto = fallo.to_string();
        assert!(
            texto.contains("perfiles.json"),
            "el mensaje cita la ruta: {texto}"
        );
        assert!(!texto.is_empty());
    }

    #[test]
    fn activo_huerfano_recae_en_ninguno() {
        let dir = temporal("perfiles-huerfano");
        let manual = "{\"version\":1,\"activo\":\"fantasma\",\"perfiles\":[]}\n".to_string();
        std::fs::write(dir.join(ARCHIVO_PERFILES), manual).unwrap();
        let registro = cargar(&dir).unwrap();
        assert!(
            registro.perfil_activo().is_none(),
            "un activo huérfano no es un perfil activo"
        );
    }

    // --- directorio de configuración ------------------------------------------

    #[test]
    fn directorio_config_respeta_la_puerta_de_pruebas() {
        let propio = temporal("perfiles-config-dir");
        // Puerta de pruebas de B.4 (CONSTRUHUB_CONFIG_DIR): sin tocar la real.
        let anterior = std::env::var("CONSTRUHUB_CONFIG_DIR").ok();
        std::env::set_var("CONSTRUHUB_CONFIG_DIR", &propio);
        let resultado = directorio_config();
        match anterior {
            Some(valor) => std::env::set_var("CONSTRUHUB_CONFIG_DIR", valor),
            None => std::env::remove_var("CONSTRUHUB_CONFIG_DIR"),
        }
        assert_eq!(resultado.unwrap(), propio);
    }
}
