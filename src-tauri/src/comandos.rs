// =============================================================================
// COMANDOS IPC DE LA CÁSCARA — superficie de perfiles y conmutación (PC-F-C.3)
// =============================================================================
// QUÉ HACE: los comandos que invocan las páginas LOCALES de la cáscara (el
// asistente de primer uso y la página de territorios) para operar el modelo
// territorial del ADR-0003:
//
//   perfiles_listar   — la lista para la página de territorios.
//   perfiles_alta     — alta de territorio (nombre + URL de base local +
//                       endpoint Neon opcional) y queda ACTIVO: el flujo del
//                       asistente («crear y activar»).
//   perfiles_activar  — conmutación de territorio SIN crear: mueve el
//                       apuntador activo del registro.
//   runtime_conmutar  — detiene el runtime actual y lo arranca con el perfil
//                       ACTIVO de perfiles.json (con reinicio, no en caliente:
//                       el aislamiento por territorio lo exige el ADR-0003).
//   runtime_url       — la URL donde sirve el runtime actual (o None si no
//                       hay): el botón «Volver a la suite» de la página.
//
// PC-F-C.4 suma el comando de las páginas de estado y diagnóstico:
//   diagnostico_leer  — el último diagnóstico guardado por la cáscara al
//                       fallar el arranque, el registro de perfiles o al
//                       morir el runtime: la página de fallo que le
//                       corresponde lo pinta (título, detalle, registro).
//
// PC-F-C.5 suma el comando de la vista «Novedades» (directriz 5):
//   novedades_leer    — las versiones del CHANGELOG del repo, incrustado en
//                       el binario por include_str! (la decisión de
//                       empaquetado de la sección), ya analizadas Keep-a-
//                       Changelog por el motor: la página local las pinta
//                       sección a sección, la más reciente primero.
//
// PC-F-D.2 suma los comandos de la ENTREGA DE CREDENCIALES INICIALES (la
// decisión de arranque vacío del orquestador: el primer arranque del
// territorio siembra al administrador y sus credenciales se entregan POR
// PANTALLA, una sola vez):
//   semilla_leer      — las credenciales del territorio ACTIVO (None si no
//                       hay semilla pendiente de mostrar): lo pinta la
//                       página de credenciales.
//   semilla_mostrada  — el botón «Entrar a la suite» las marca entregadas
//                       (el flag mostrada del registro local del usuario).
//   runtime_navegar   — apunta la WebView al runtime ACTUAL (la MISMA
//                       lógica del menú «Volver a la suite», puesta al
//                       alcance de las páginas locales): la página de
//                       credenciales entra a la suite con él.
//
// PC-F-D.3 suma los comandos del RESPALDO DEL TERRITORIO (volcado a archivo
// con SHA-256 y restauración verificada — el patrón F-0.3 del original):
//   respaldo_crear     — vuelca el territorio ACTIVO a un archivo nuevo en
//                        la carpeta de respaldos de la configuración local.
//   respaldos_listar   — los archivos *.respaldo con su verificación SHA
//                        (los corruptos viajan con su error: la página los
//                        pinta como están, jamás se restauran en silencio).
//   respaldo_restaurar — restaura un archivo verificado en el territorio
//                        ACTIVO (transacción completa: o todo o nada) y
//                        marca las credenciales de la semilla como mostradas
//                        — tras restaurar, las credenciales vigentes son las
//                        del MOMENTO DEL RESPALDO, no las recién sembradas.
//   respaldo_contar    — el conteo por tabla del territorio ACTIVO: el
//                        estado actual del dato para la pantalla.
//
// PC-F-E.4 suma los comandos de la SINCRONIZACIÓN TERRITORIAL (el estado, la
// acción manual y la decisión asistida — las MISMAS puertas del motor que la
// prueba de aceptación):
//   sync_estado             — la foto del sync del territorio ACTIVO:
//                            identidad, extremo remoto (enmudecido), última
//                            corrida, cola pendiente y conflictos.
//   sync_correr             — «Sincronizar ahora»: UNA corrida manual con la
//                            MISMA llave del disparador automático (try_lock:
//                            una corrida viva se reporta, jamás se encola).
//   sync_conflicto_resolver — la decisión asistida: «mantener» (el LWW ya
//                            decidió) o «restaurar» (la perdedora vuelve
//                            como escritura nueva y gana por ser la más
//                            nueva — el patrón de la suite: nada se pierde
//                            silenciosamente).
//
// POR QUÉ la guarda de origen local en TODOS los comandos: la WebView de la
// ventana «principal» sirve DOS clases de página — las locales de la cáscara
// (asistente/territorios, origen del protocolo de assets de Tauri) y la SUITE
// servida por el sidecar en http://127.0.0.1:<puerto>. El IPC de la cáscara
// es asunto de SUS páginas, no de la suite: un comando de perfiles invocado
// desde la suite sería la suite manipulando territorios — fuera de contrato
// (la suite no sabe que existen: ADR-0002, la lógica no se bifurca). La
// guarda rechaza todo origen que no sea la cáscara, aunque el campo sea
// inofensivo: mínimo privilegio, permiso a permiso (capacidad «principal»).
//
// POR QUÉ serializan con serde y no con la vista del motor: el motor sigue
// std puro (cero dependencias — PC-F-C.2); la cáscara YA depende de serde y
// serde_json por el propio Tauri (mismo grafo, cero crates nuevos), así que
// aquí traducir Perfil → PerfilVista es pegamento de la cáscara, no del motor.
//
// CONVENCIONES: nombres de comando y de argumentos DE UNA SOLA PALABRA
// (nombre, url, neon, id) para que la forma de invocación en JS sea idéntica
// a la de Rust sin depender de la política de renombrado de argumentos de
// Tauri; errores como String (el diagnóstico en español es lo que la página
// muestra al usuario — directriz 1).
// =============================================================================
use construchub_orquestacion::diagnostico::PaginaEstado;
use construchub_orquestacion::novedades as novedades_del_motor;
use construchub_orquestacion::perfiles::{
    cargar, directorio_config as dir_config_del_usuario, guardar, url_base_activa,
};
use construchub_orquestacion::respaldo;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State, Url, WebviewWindow};

use crate::EstadoArranque;

// ---------- la vista serializable para las páginas ------------------------------

/// Perfil tal como lo pintan las páginas (orden y nombres estables en JSON).
#[derive(serde::Serialize)]
pub struct PerfilVista {
    /// Id del perfil (slug del nombre).
    pub id: String,
    /// Nombre visible del territorio.
    pub nombre: String,
    /// URL de la base local, con la contraseña enmudecida para la pantalla
    /// (directriz 2: el registro en la página no enseña la clave — la URL
    /// íntegra vive en perfiles.json, no en la interfaz).
    pub url: String,
    /// Endpoint Neon vinculado (None si no).
    pub neon: Option<String>,
    /// ¿Es el perfil activo (el que sirve el runtime ahora)?
    pub activo: bool,
}

// ---------- guarda de origen local ------------------------------------------------

/// ¿La página que invoca el comando es de la cáscara (protocolo de assets
/// locales de Tauri) y no la suite servida en 127.0.0.1? En Windows los
/// assets locales se sirven en http://tauri.localhost y en el resto en el
/// esquema propio tauri:// — la suite vive en http://127.0.0.1:<puerto>.
fn pagina_local(vista: &WebviewWindow) -> Result<(), String> {
    let url = vista
        .url()
        .map_err(|fallo| format!("sin URL de la página: {fallo}"))?;
    let es_local = url.scheme() == "tauri"
        || (url.scheme() == "http" && url.host_str() == Some("tauri.localhost"));
    if es_local {
        Ok(())
    } else {
        Err(
            "los comandos de la cáscara solo los invocan sus páginas locales (asistente, \
             territorios) — no la suite servida por el runtime"
                .into(),
        )
    }
}

/** Enmudece la contraseña de una URL de base para mostrarla en pantalla. */
fn enmudecer(url: &str) -> String {
    if let Some((antes, despues)) = url.split_once('@') {
        if let Some((esquema, autoridad)) = antes.rsplit_once("://") {
            if let Some((usuario, clave)) = autoridad.split_once(':') {
                if !clave.is_empty() {
                    return format!("{esquema}://{usuario}:***@{despues}");
                }
            }
            return format!("{esquema}://{autoridad}@{despues}");
        }
    }
    url.into()
}

// ---------- comandos ----------------------------------------------------------------

/// Lista de perfiles (id, nombre, url enmudecida, neon, activo) — la tabla de
/// la página de territorios.
#[tauri::command]
pub fn perfiles_listar(vista: WebviewWindow) -> Result<Vec<PerfilVista>, String> {
    pagina_local(&vista)?;
    let dir = dir_config_del_usuario().map_err(|fallo| fallo.to_string())?;
    let registro = cargar(&dir).map_err(|fallo| fallo.to_string())?;
    let activo = registro.activo.clone();
    Ok(registro
        .perfiles
        .iter()
        .map(|p| PerfilVista {
            id: p.id.clone(),
            nombre: p.nombre.clone(),
            url: enmudecer(&p.url_base),
            neon: p.endpoint_neon.clone(),
            activo: Some(p.id.clone()) == activo,
        })
        .collect())
}

/// Alta de territorio desde el asistente o la página de territorios: crea el
/// perfil, lo deja ACTIVO y lo persiste en perfiles.json. Quien llama decide
/// después si reinicia el runtime (runtime_conmutar) — el asistente siempre;
/// la página de territorios con el botón «Activar».
#[tauri::command]
pub fn perfiles_alta(
    vista: WebviewWindow,
    nombre: String,
    url: String,
    neon: Option<String>,
) -> Result<PerfilVista, String> {
    pagina_local(&vista)?;
    let dir = dir_config_del_usuario().map_err(|fallo| fallo.to_string())?;
    // PC-F-F.1 — URL VACÍA = LA BASE EMBEBIDA DEL PAQUETE: el producto
    // instala su propio PostgreSQL y el usuario del escritorio no tiene por
    // qué saber de URLs — el asistente deja el campo vacío y AQUÍ se
    // compone la URL del territorio (el nombre de la base sale del nombre
    // del territorio; el puerto es un interín que el clúster refresca en
    // cada arranque). Si el paquete no trae clúster (desarrollo), la URL
    // vacía se rechaza como antes: sin clúster propio no hay nada que
    // componer.
    let url = if url.trim().is_empty() {
        let semilla = format!(
            "postgresql://suite@127.0.0.1:5432/{}",
            nombre_base_del_territorio(&nombre)
        );
        let (url_real, aseguro) =
            crate::asegurar_cluster_embebido(&dir, &semilla).map_err(|fallo| fallo.to_string())?;
        if !aseguro {
            return Err(
                "la URL de la base local no puede quedar vacía: esta instalación no trae el \
                 clúster embebido del paquete (desarrollo) — escribe la URL de tu base local"
                    .into(),
            );
        }
        url_real
    } else {
        url.trim().to_string()
    };
    let mut registro = cargar(&dir).map_err(|fallo| fallo.to_string())?;
    let perfil = registro
        .dar_alta(&nombre, &url, neon.as_deref())
        .map_err(|fallo| fallo.to_string())?;
    let vista = PerfilVista {
        id: perfil.id.clone(),
        nombre: perfil.nombre.clone(),
        url: enmudecer(&perfil.url_base),
        neon: perfil.endpoint_neon.clone(),
        activo: true,
    };
    guardar(&dir, &registro).map_err(|fallo| fallo.to_string())?;
    Ok(vista)
}

/// Activación de un territorio existente (conmutación SIN crear): mueve el
/// apuntador activo y lo persiste. La conmutación del RUNTIME (detener el
/// actual y arrancar con la URL nueva) la dispara la misma página con
/// runtime_conmutar — separados a propósito: el registro queda consistente
/// aunque el runtime no pueda reiniciarse (y a la inversa).
#[tauri::command]
pub fn perfiles_activar(vista: WebviewWindow, id: String) -> Result<(), String> {
    pagina_local(&vista)?;
    let dir = dir_config_del_usuario().map_err(|fallo| fallo.to_string())?;
    let mut registro = cargar(&dir).map_err(|fallo| fallo.to_string())?;
    registro.activar(&id).map_err(|fallo| fallo.to_string())?;
    guardar(&dir, &registro).map_err(|fallo| fallo.to_string())
}

/// Detiene el runtime actual (si vive) y arranca con el perfil ACTIVO de
/// perfiles.json — el COMIENZO de la conmutación en la cáscara; devuelve
/// apenas el trabajo está en marcha: la página navega a la de arranque y el
/// hilo de arranque apunta la WebView a la suite cuando SIDECAR_LISTO llegue.
#[tauri::command]
pub fn runtime_conmutar(vista: WebviewWindow, manejador: AppHandle) -> Result<(), String> {
    pagina_local(&vista)?;
    // ¿Hay perfil activo antes de tumbar nada? Mejor el diagnóstico temprano
    // que una ventana clavada en la página de arranque sin runtime detrás.
    let dir = dir_config_del_usuario().map_err(|fallo| fallo.to_string())?;
    if cargar(&dir)
        .map_err(|fallo| fallo.to_string())?
        .perfil_activo()
        .is_none()
    {
        return Err(
            "no hay territorio activo en perfiles.json — de un alta primero en el asistente o \
             la página de territorios"
                .into(),
        );
    }
    crate::conmutar(&manejador);
    Ok(())
}

/// URL donde sirve el runtime ACTUAL (None si no hay runtime listo): el botón
/// «Volver a la suite» de la página de territorios navega ahí sin recargar
/// ni reiniciar nada.
#[tauri::command]
pub fn runtime_url(vista: WebviewWindow, manejador: AppHandle) -> Result<Option<String>, String> {
    pagina_local(&vista)?;
    let estado: State<'_, EstadoArranque> = manejador.state();
    let guardia = estado
        .manejable
        .lock()
        .unwrap_or_else(|envenenado| envenenado.into_inner());
    Ok(guardia
        .as_ref()
        .map(|manejable| manejable.url().to_string()))
}

// ---------- diagnóstico de estado (PC-F-C.4) ------------------------------------

/// Diagnóstico tal como lo pintan las páginas de estado (PC-F-C.4): la
/// traducción serializable del `Diagnostico` del motor — clase de página,
/// título, detalle íntegro, código de la muerte, registro reciente y
/// territorio que arrancaba. La clase viaja como texto corto («arranque» /
/// «base» / «perfiles» / «muerte») para que la página la registre junto a
/// su propia identidad en cualquier reporte del usuario.
#[derive(serde::Serialize)]
pub struct DiagnosticoVista {
    /// Clase de la página de estado a la que pertenece el diagnóstico.
    pub tipo: String,
    /// Título humano del diagnóstico (el de la página).
    pub titulo: String,
    /// Diagnóstico íntegro en español (el `Display` del fallo del motor o el
    /// armado de la muerte — ya enmudecido por el motor, directriz 2).
    pub detalle: String,
    /// Código de salida de la muerte tras listo (None en el resto).
    pub codigo: Option<i32>,
    /// Últimas líneas del registro del runtime (la muerte las trae).
    pub registro: Vec<String>,
    /// Territorio que arrancaba o servía (None si ni siquiera se pudo leer).
    pub territorio: Option<String>,
}

/// El último diagnóstico de estado guardado por la cáscara (PC-F-C.4): lo
/// pinta la página local de fallo que le corresponde según su clase — lo
/// guarda quien falla (el arranque del runtime, el registro de perfiles o
/// el vigía de muerte) y cada intento de arranque nuevo lo limpia. None =
/// sin fallo vigente (la página avisa «no hay diagnóstico guardado»).
#[tauri::command]
pub fn diagnostico_leer(
    vista: WebviewWindow,
    manejador: AppHandle,
) -> Result<Option<DiagnosticoVista>, String> {
    pagina_local(&vista)?;
    let estado: State<'_, EstadoArranque> = manejador.state();
    let guardia = estado
        .diagnostico
        .lock()
        .unwrap_or_else(|envenenado| envenenado.into_inner());
    Ok(guardia.as_ref().map(|diagnostico| {
        // La clase de página en texto corto: la MISMA decisión del mapeo del
        // motor (diagnostico.rs) — aquí solo se traduce para la página.
        let tipo = match diagnostico.pagina {
            PaginaEstado::ArranqueFallido => "arranque",
            PaginaEstado::BaseInalcanzable => "base",
            PaginaEstado::PerfilesDanados => "perfiles",
            PaginaEstado::RuntimeMuerto => "muerte",
        };
        DiagnosticoVista {
            tipo: tipo.into(),
            titulo: diagnostico.titulo.clone(),
            detalle: diagnostico.detalle.clone(),
            codigo: diagnostico.codigo,
            registro: diagnostico.registro.clone(),
            territorio: diagnostico.territorio.clone(),
        }
    }))
}

// ---------- credenciales iniciales del territorio (PC-F-D.2) --------------------

/// Las credenciales tal como las pinta la página: correo y contraseña del
/// administrador que el PRIMER arranque del territorio sembró (arranque
/// vacío, decisión del orquestador) — el registro local del usuario es el
/// archivo semilla-<base>.json de su configuración, jamás el repo.
#[derive(serde::Serialize)]
pub struct CredencialesVista {
    /// Correo del administrador inicial (admin@construchub.local).
    pub correo: String,
    /// Contraseña generada al primer arranque (legible, 4 grupos con guiones).
    pub contrasena: String,
}

/// Las credenciales iniciales del territorio ACTIVO (None si este
/// territorio no tiene semilla — ya entró de otra forma, o su registro local
/// se perdió): lo pinta la página de credenciales. La puerta es la MISMA
/// del motor (`semilla::leer`) con la URL del perfil ACTIVO leída del
/// disco — la página no sabe de URLs, sabe del territorio que sirve.
#[tauri::command]
pub fn semilla_leer(vista: WebviewWindow) -> Result<Option<CredencialesVista>, String> {
    pagina_local(&vista)?;
    let dir = dir_config_del_usuario().map_err(|fallo| fallo.to_string())?;
    let Some(url) = url_base_activa(&dir).map_err(|fallo| fallo.to_string())? else {
        return Ok(None); // sin perfil activo no hay semilla que mostrar
    };
    Ok(
        construchub_orquestacion::semilla::leer(&dir, &url).map(|credenciales| CredencialesVista {
            correo: credenciales.correo,
            contrasena: credenciales.contrasena,
        }),
    )
}

/// Marca las credenciales del territorio ACTIVO como ENTREGADAS (el botón
/// «Entrar a la suite» de la página): la próxima corrida no vuelve a
/// mostrarlas — el flag mostrada del registro local del usuario.
#[tauri::command]
pub fn semilla_mostrada(vista: WebviewWindow) -> Result<(), String> {
    pagina_local(&vista)?;
    let dir = dir_config_del_usuario().map_err(|fallo| fallo.to_string())?;
    let url = url_base_activa(&dir)
        .map_err(|fallo| fallo.to_string())?
        .ok_or("no hay territorio activo en perfiles.json — no hay semilla que marcar")?;
    construchub_orquestacion::semilla::marcar_mostrada(&dir, &url)
}

/// Apunta la WebView al runtime ACTUAL — la MISMA navegación del menú
/// «Volver a la suite» (Rust navega; la página jamás inventa URLs absolutas
/// de plataforma), puesta al alcance de las páginas locales: la página de
/// credenciales entra a la suite con este comando tras marcar la entrega.
#[tauri::command]
pub fn runtime_navegar(vista: WebviewWindow, manejador: AppHandle) -> Result<(), String> {
    pagina_local(&vista)?;
    let Some(ventana) = manejador.get_webview_window("principal") else {
        return Err("la ventana «principal» ya no existe".into());
    };
    let estado: State<'_, EstadoArranque> = manejador.state();
    let url = {
        let guardia = estado
            .manejable
            .lock()
            .unwrap_or_else(|envenenado| envenenado.into_inner());
        guardia
            .as_ref()
            .map(|manejable| manejable.url().to_string())
    };
    let Some(url) = url else {
        return Err(
            "no hay runtime vivo — la página de territorios o el asistente saben arrancarlo".into(),
        );
    };
    let destino = Url::parse(&url).map_err(|fallo| fallo.to_string())?;
    ventana.navigate(destino).map_err(|fallo| fallo.to_string())
}

// ---------- respaldo del territorio (PC-F-D.3) -----------------------------------

/// Un respaldo tal como lo pinta la página: la identidad del archivo, su
/// contenido en números y su SHA-256 (la página lo recorta para la vista).
#[derive(serde::Serialize)]
pub struct RespaldoVista {
    /// Nombre del archivo (sin carpeta — la página jamás ve rutas).
    pub nombre: String,
    /// Fecha ISO del respaldo (el sello del archivo).
    pub fecha: String,
    /// Territorio que el respaldo capturó.
    pub territorio: String,
    /// Tablas capturadas.
    pub tablas: usize,
    /// Filas capturadas (todas las tablas).
    pub filas: u64,
    /// SHA-256 del contenido (hex de 64 — la página pinta el recorte).
    pub sha256: String,
    /// ¿El archivo verificó su SHA-256? (los corruptos viajan con su error).
    pub valido: bool,
    /// El diagnóstico de la verificación cuando NO es válido.
    pub error: Option<String>,
}

/// La carpeta de respaldos del usuario: <config>/respaldos — junto a
/// perfiles.json y secretos.json (la MISMA configuración local de siempre;
/// el usuario puede copiar los archivos a donde quiera: son suyos).
fn carpeta_respaldo() -> Result<PathBuf, String> {
    let dir = dir_config_del_usuario().map_err(|fallo| fallo.to_string())?;
    Ok(dir.join("respaldos"))
}

/// La URL de la base del territorio ACTIVO (la misma pregunta del arranque).
fn url_activa() -> Result<String, String> {
    let dir = dir_config_del_usuario().map_err(|fallo| fallo.to_string())?;
    url_base_activa(&dir)
        .map_err(|fallo| fallo.to_string())?
        .ok_or_else(|| {
            "no hay territorio activo en perfiles.json — el asistente de primer uso lo crea".into()
        })
}

/// Crea un respaldo del territorio ACTIVO: el motor vuelca TODAS las tablas
/// de datos a un archivo nuevo (nombre con fecha, SHA-256 al pie, permiso de
/// usuario) en la carpeta de respaldos de la configuración local.
#[tauri::command]
pub fn respaldo_crear(vista: WebviewWindow) -> Result<RespaldoVista, String> {
    pagina_local(&vista)?;
    let url = url_activa()?;
    let resumen = construchub_orquestacion::respaldo::respaldar(&url, &carpeta_respaldo()?)?;
    Ok(RespaldoVista {
        nombre: resumen
            .ruta
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        fecha: resumen.fecha,
        territorio: resumen.territorio,
        tablas: resumen.tablas,
        filas: resumen.filas,
        sha256: resumen.sha256,
        valido: true,
        error: None,
    })
}

/// Los respaldos de la carpeta local, del más nuevo al más viejo, con su
/// verificación SHA-256: los corruptos viajan con su error y la página los
/// muestra como están — jamás se restauran en silencio.
#[tauri::command]
pub fn respaldos_listar(vista: WebviewWindow) -> Result<Vec<RespaldoVista>, String> {
    pagina_local(&vista)?;
    let carpeta = carpeta_respaldo()?;
    Ok(construchub_orquestacion::respaldo::listar(&carpeta)
        .into_iter()
        .map(|(nombre, verificacion)| match verificacion {
            Ok(resumen) => RespaldoVista {
                nombre,
                fecha: resumen.fecha,
                territorio: resumen.territorio,
                tablas: resumen.tablas,
                filas: resumen.filas,
                sha256: resumen.sha256,
                valido: true,
                error: None,
            },
            Err(error) => RespaldoVista {
                nombre,
                fecha: String::new(),
                territorio: String::new(),
                tablas: 0,
                filas: 0,
                sha256: String::new(),
                valido: false,
                error: Some(error),
            },
        })
        .collect())
}

/// Restaura un respaldo en el territorio ACTIVO: el motor verifica el
/// SHA-256 del archivo, vacía las tablas del respaldo y las repuebla TODO en
/// una transacción (o entra entero o no entra nada). Tras la restauración,
/// las credenciales vigentes son las DEL MOMENTO DEL RESPALDO — el comando
/// marca la semilla local como mostrada para que la página de credenciales
/// no enseñe unas contraseñas recién sembradas que ya no valen.
#[tauri::command]
pub fn respaldo_restaurar(vista: WebviewWindow, nombre: String) -> Result<RespaldoVista, String> {
    pagina_local(&vista)?;
    // El nombre es un NOMBRE DE ARCHIVO, no una ruta: la página no elige
    // carpetas — cualquier separador o fuga de directorio se rechaza.
    if nombre.is_empty()
        || nombre.contains('/')
        || nombre.contains('\\')
        || nombre.contains("..")
        || !nombre.ends_with(".respaldo")
    {
        return Err(format!("«{nombre}» no es un nombre de respaldo válido"));
    }
    let url = url_activa()?;
    let carpeta = carpeta_respaldo()?;
    let resumen = construchub_orquestacion::respaldo::restaurar(&url, &carpeta.join(&nombre))?;
    // Las credenciales de la semilla local quedaron viejas (el respaldo
    // trae las suyas del momento en que se tomó): marcarlas mostradas evita
    // que la página de credenciales enseñe unas que ya no valen. Fallar
    // aquí NO deshace la restauración — el dato ya está; solo se avisa.
    if let Ok(dir) = dir_config_del_usuario() {
        let _ = construchub_orquestacion::semilla::marcar_mostrada(&dir, &url);
    }
    Ok(RespaldoVista {
        nombre,
        fecha: resumen.fecha,
        territorio: resumen.territorio,
        tablas: resumen.tablas,
        filas: resumen.filas,
        sha256: resumen.sha256,
        valido: true,
        error: None,
    })
}

/// El conteo por tabla del territorio ACTIVO: el estado actual del dato
/// (la página lo pinta antes y después de operar — el usuario VE lo que
/// tiene y lo que le devolvió la restauración).
#[tauri::command]
pub fn respaldo_contar(vista: WebviewWindow) -> Result<Vec<(String, u64)>, String> {
    pagina_local(&vista)?;
    respaldo::contar_filas(&url_activa()?)
}

// ---------- novedades de la vista (PC-F-C.5) ------------------------------------

/// Sección de una versión tal como la pinta la vista «Novedades»: su nombre
/// («Agregado», «Cambiado», «Planificado (…)») y las entradas ya despojadas
/// de Markdown por el MOTOR (texto plano pintable bajo la CSP).
#[derive(serde::Serialize)]
pub struct SeccionVista {
    /// Nombre de la sección (el encabezado «### …» del CHANGELOG).
    pub nombre: String,
    /// Entradas de la sección, con las subviñetas unidas a su entrada madre.
    pub entradas: Vec<String>,
}

/// Versión del CHANGELOG tal como la pinta la vista «Novedades»: ident,
/// fecha opcional y sus secciones — la más reciente primera (el orden del
/// archivo, que es la convención del repo y del patrón `changelog.ts` del
/// original).
#[derive(serde::Serialize)]
pub struct VersionVista {
    /// Identificador de la versión («Sin publicar», «0.1.0», …).
    pub version: String,
    /// Fecha de la versión (None si el encabezado no la trae).
    pub fecha: Option<String>,
    /// Secciones de la versión en el orden del archivo.
    pub secciones: Vec<SeccionVista>,
}

/// Las versiones del `CHANGELOG.md` del repo para la vista «Novedades»
/// (directriz 5: el historial «se enlaza desde la app»). El motor analiza
/// el texto incrustado en el binario (include_str! — decisión de empaquetado
/// de PC-F-C.5, documentada en novedades.rs): este comando SOLO traduce los
/// tipos del motor a los serializables de la página. Cero estado: el
/// CHANGELOG no cambia con la app abierta — y si se reconstruye el binario,
/// trae el texto nuevo de fábrica.
#[tauri::command]
pub fn novedades_leer(vista: WebviewWindow) -> Result<Vec<VersionVista>, String> {
    pagina_local(&vista)?;
    Ok(novedades_del_motor::novedades()
        .into_iter()
        .map(|version| VersionVista {
            version: version.version,
            fecha: version.fecha,
            secciones: version
                .secciones
                .into_iter()
                .map(|seccion| SeccionVista {
                    nombre: seccion.nombre,
                    entradas: seccion.entradas,
                })
                .collect(),
        })
        .collect())
}

// ---------- comandos de la sincronización territorial (PC-F-E.4) ----------------
//
// La página local «Sincronización…» (hermana de respaldo) pinta el estado del
// territorio, la cola pendiente y los conflictos con decisión asistida. La
// acción del usuario («Sincronizar ahora») comparte la MISMA llave que el
// disparador automático (§9 del diseño: jamás dos corridas vivas — el
// try_lock lo garantiza sin esperas ni carreras).

/// La última corrida tal como la pinta la página.
#[derive(serde::Serialize)]
pub struct CorridaVista {
    pub id: String,
    pub iniciada: String,
    pub fin: Option<String>,
    pub direcciones: String,
    pub conteos: String,
    pub error: Option<String>,
}

/// Un conflicto sin resolver con AMBAS filas (la decisión asistida se toma
/// con los datos a la vista — el patrón de la suite: nunca pierde datos
/// silenciosamente).
#[derive(serde::Serialize)]
pub struct ConflictoVista {
    pub uuid: String,
    pub tabla: String,
    pub fila: String,
    pub detectada: String,
    pub perdedora: String,
    pub ganadora: String,
}

/// El estado completo del sync del territorio (lo que pinta la página).
#[derive(serde::Serialize)]
pub struct SyncEstadoVista {
    /// El nombre visible del territorio activo.
    pub territorio: String,
    /// La identidad de equipo de ESTA instalación (la que desempata el LWW).
    pub equipo: String,
    /// El extremo remoto del territorio, enmudecido para la pantalla
    /// (directriz 2: la URL íntegra vive en perfiles.json, no en la página).
    pub remoto: Option<String>,
    /// ¿El disparador automático está vivo para este territorio? (Solo lo
    /// está si el perfil trae extremo remoto — sin él no hay nada que
    /// sincronizar automáticamente.)
    pub automatico: bool,
    pub ultima: Option<CorridaVista>,
    /// La cola de gestión pendiente de empuje, por tabla.
    pub pendientes: Vec<(String, u64)>,
    /// Borrados pendientes de empuje.
    pub tombstones: u64,
    /// Adjuntos esperando réplica a la nube.
    pub adjuntos: u64,
    pub conflictos: Vec<ConflictoVista>,
}

/** El perfil ACTIVO del registro (del disco, siempre — la misma verdad que
 *  la conmutación lee) para los comandos de sync. */
fn perfil_activo_sync() -> Result<construchub_orquestacion::perfiles::Perfil, String> {
    let dir = dir_config_del_usuario().map_err(|fallo| fallo.to_string())?;
    let registro = cargar(&dir).map_err(|fallo| fallo.to_string())?;
    registro.perfil_activo().cloned().ok_or_else(|| {
        "no hay territorio activo en perfiles.json — el asistente de primer uso lo crea".into()
    })
}

/// El estado del sync del territorio ACTIVO: identidad, extremo remoto,
/// última corrida, cola pendiente y conflictos — las MISMAS puertas del
/// motor que la prueba de aceptación (sin caminos paralelos).
#[tauri::command]
pub fn sync_estado(vista: WebviewWindow, manejador: AppHandle) -> Result<SyncEstadoVista, String> {
    pagina_local(&vista)?;
    let perfil = perfil_activo_sync()?;
    let estado = construchub_orquestacion::sync::estado(&perfil.url_base)?;
    let automatico = {
        let estado_app = manejador.state::<crate::EstadoArranque>();
        let disparador = estado_app
            .disparador
            .lock()
            .unwrap_or_else(|envenenado| envenenado.into_inner());
        disparador.as_ref().is_some_and(|d| !d.cancelado())
    };
    Ok(SyncEstadoVista {
        territorio: perfil.nombre,
        equipo: estado.equipo,
        remoto: perfil.endpoint_neon.as_deref().map(enmudecer),
        automatico,
        ultima: estado.ultima_corrida.map(|corrida| CorridaVista {
            id: corrida.id,
            iniciada: corrida.iniciada_en,
            fin: corrida.fin_en,
            direcciones: corrida.direcciones,
            conteos: corrida.conteos,
            error: corrida.error,
        }),
        pendientes: estado
            .pendientes
            .into_iter()
            .map(|p| (p.tabla, p.filas))
            .collect(),
        tombstones: estado.tombstones_pendientes,
        adjuntos: estado.adjuntos_pendientes,
        conflictos: estado
            .conflictos
            .into_iter()
            .map(|conflicto| ConflictoVista {
                uuid: conflicto.uuid,
                tabla: conflicto.tabla,
                fila: conflicto.id_fila,
                detectada: conflicto.detectado_en,
                perdedora: conflicto.fila_perdedora,
                ganadora: conflicto.fila_ganadora,
            })
            .collect(),
    })
}

/// «Sincronizar ahora»: UNA corrida manual del motor contra el extremo del
/// territorio ACTIVO, con la MISMA llave del disparador automático (try_lock:
/// si otra corrida vive, se le dice al usuario — sin colas ni esperas). La
/// ConfigSync la arma el motor desde el perfil (una sola forma de armarla).
#[tauri::command]
pub fn sync_correr(vista: WebviewWindow, manejador: AppHandle) -> Result<String, String> {
    pagina_local(&vista)?;
    let perfil = perfil_activo_sync()?;
    if perfil.endpoint_neon.is_none() {
        return Err(
            "el territorio no tiene extremo de sincronización configurado — se vincula en la página de territorios".into(),
        );
    }
    // La llave compartida con el disparador automático (§9): try_lock NUNCA
    // espera — una corrida viva (manual o automática) se reporta tal cual.
    // El Arc se liga a SU variable antes del try_lock: la guardia vive hasta
    // el final del comando y un temporal moriría antes (E0716, cobrado por
    // la CI — la cáscara no compila en el entorno del agente).
    let llave = {
        let estado = manejador.state::<crate::EstadoArranque>();
        estado.llave_sync.clone()
    };
    let _toma = llave
        .try_lock()
        .map_err(|_| "ya hay una sincronización en curso — espere a que termine".to_string())?;
    let dir = dir_config_del_usuario().map_err(|fallo| fallo.to_string())?;
    let cfg = construchub_orquestacion::sync::config_del_perfil(&dir, &perfil);
    let resumen = construchub_orquestacion::sync::sincronizar(&cfg)?;
    Ok(resumen.a_texto())
}

/// La decisión asistida sobre un conflicto: «mantener» (el LWW ya decidió —
/// solo se archiva) o «restaurar» (la fila perdedora vuelve como escritura
/// nueva del usuario y GANA en la próxima corrida por ser la más nueva).
#[tauri::command]
pub fn sync_conflicto_resolver(
    vista: WebviewWindow,
    uuid: String,
    decision: String,
) -> Result<(), String> {
    pagina_local(&vista)?;
    let decision = match decision.as_str() {
        "mantener" => construchub_orquestacion::sync::DecisionConflicto::MantenerGanadora,
        "restaurar" => construchub_orquestacion::sync::DecisionConflicto::RestaurarPerdedora,
        otra => {
            return Err(format!(
                "la decisión del conflicto no es válida («{otra}»): mantener o restaurar"
            ))
        }
    };
    let perfil = perfil_activo_sync()?;
    construchub_orquestacion::sync::resolver_conflicto(&perfil.url_base, &uuid, decision)
}

/** El nombre de BASE de DATOS del territorio (PC-F-F.1): `territorio_<slug>`
 *  con el slug ASCII del nombre — minúsculas, dígitos y guiones bajos; los
 *  caracteres acentuados y extranjeros se omiten (la normalización Unicode
 *  no existe en std y una base con acentos no es portable entre clústeres).
 *  La forma es la MISMA que exigen las URLs del territorio de siempre
 *  (isla_juventud, cayo_largo…): el asistente ya la usaba como ejemplo. */
fn nombre_base_del_territorio(nombre: &str) -> String {
    let mut slug = String::new();
    for caracter in nombre.chars() {
        if caracter.is_ascii_alphanumeric() {
            slug.push(caracter.to_ascii_lowercase());
        } else if caracter.is_ascii_whitespace() || caracter == '-' || caracter == '_' {
            slug.push('_');
        }
        // lo demás (acentos, signos) se omite — ver el comentario de arriba
    }
    let slug: String = slug
        .split('_')
        .filter(|trozo| !trozo.is_empty())
        .collect::<Vec<_>>()
        .join("_");
    if slug.is_empty() {
        "territorio".into()
    } else {
        format!("territorio_{slug}")
    }
}
