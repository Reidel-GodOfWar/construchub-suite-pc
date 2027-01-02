// =============================================================================
// CÁSCARA TAURI 2 DE CONSTRUCHUB SUITE PC — librería de la cáscara (PC-F-C.1/C.2/C.3/C.4/C.5)
// =============================================================================
// QUÉ: aquí vive el ciclo de vida de la aplicación de escritorio: abrir la
// ventana nativa (WebView2, 1440×900 con mínimo 1024×700) sirviendo las
// páginas locales de la cáscara desde `paginas/`, bajo la CSP apretada de
// `tauri.conf.json` (solo assets locales y `127.0.0.1`).
// POR QUÉ: la UI y la lógica de la suite NO viven en este binario — se
// sirven del artefacto standalone del pin (ADR-0004) en `127.0.0.1:<puerto
// dinámico>`; esta capa es pegamento nativo y nada más (directriz operativa
// 1-2 de AGENTS.md: la lógica de negocio no se reescribe).
// CONVENCIÓN: comentarios en español explicando QUÉ y POR QUÉ (directriz 1
// de AGENTS.md).
//
// PC-F-C.2 (orquestación del runtime): la secuencia PG → migraciones →
// sidecar → SIDECAR_LISTO vive en el crate `construchub_orquestacion` (std
// puro, sin WebView); ESTE archivo es su pegamento con la ventana.
//
// PC-F-C.3 (perfiles territoriales, ADR-0003): la puerta interina
// CONSTRUHUB_PG_URL se SUSTITUYE por el perfil ACTIVO de perfiles.json (la
// configuración local del usuario, junto a los secretos de sesión de B.4):
//   1. `setup` lanza la conmutación inicial: perfil activo → arranque del
//      runtime en hilo propio; SIN perfiles → asistente de primer uso
//      (paginas/asistente) que da de alta el territorio inicial («Isla de
//      la Juventud», el del día uno del encargo).
//   2. El MENÚ nativo «Territorios» abre la página de territorios
//      (paginas/territorios): listar, dar de alta, activar — cada territorio
//      con su base local aislada; alta de territorio es DATO, no código.
//   3. `conmutar` detiene el runtime actual (Manejable::detener) y arranca
//      con la URL del perfil activo RELEÍDA del disco: la conmutación de
//      territorio es un REINICIO del runtime (aislamiento ADR-0003), no un
//      intercambio en caliente.
//   4. Los comandos IPC de las páginas viven en `comandos.rs`, con guarda de
//      origen local: la suite servida en 127.0.0.1 no manipula perfiles.
//
// PC-F-C.4 (páginas de estado y diagnóstico): los fallos que antes solo
// quedaban en el registro de la cáscara (`eprintln!`) ahora muestran SU
// página local al usuario — hermanas de paginas/arranque/, estáticas bajo la
// misma CSP:
//   1. Fallo del registro territorial (perfiles.json dañado) → página
//      «fallo-perfiles» con la ruta del archivo y su guía de reparación.
//   2. Fallo de la orquestación (`arrancar`) → «fallo-base» si la base del
//      territorio no aceptó TCP (guía de la base de datos) o «fallo-arranque»
//      para el resto (diagnóstico íntegro del motor). La cancelación no
//      tiene página: es un apagado pedido a propósito.
//   3. Vigía de muerte: tras quedar listo, un hilo vigila el runtime
//      (`esta_vivo`, la misma señal de `esperar_muerte`) y a la muerte NO
//      intencional pinta «fallo-muerte» con el código y el registro reciente.
//   4. Las páginas leen el diagnóstico por IPC (`diagnostico_leer`) con la
//      misma guarda de origen local — y la página de arranque muestra el
//      TERRITORIO que arranca (pendiente de la sesión 8, resuelta aquí).
//
// PC-F-C.5 (vista «Novedades», directriz 5): el MENÚ nativo «Novedades…» —
//      junto a «Territorios…» — abre la página local paginas/novedades,
//      que pinta el `CHANGELOG.md` del repo sección a sección
//      (Keep-a-Changelog, la más reciente primero, patrón changelog.ts del
//      módulo Control de Obra del original). El CHANGELOG llega al binario
//      incrustado por include_str! en el MOTOR (novedades.rs — la decisión
//      de empaquetado de la sección): una sola fuente de la verdad, sin
//      leer disco a tiempo de ejecución. La suite NO se toca (ADR-0004).
// =============================================================================

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::thread::JoinHandle;
use std::time::Duration;

use construchub_orquestacion::diagnostico::{
    diagnostico_de_fallo, diagnostico_de_muerte, diagnostico_de_perfiles, Diagnostico,
};
use construchub_orquestacion::{
    arrancar, cancelacion_nueva, Cancelacion, Configuracion, Fallo, Manejable,
};
use tauri::menu::{Menu, MenuItem};
use tauri::{AppHandle, Manager, RunEvent, Url};

// Comandos IPC de las páginas locales (asistente de primer uso,
// territorios, páginas de estado y novedades) — la superficie de perfiles,
// conmutación, diagnóstico (PC-F-C.3/C.4) y novedades (PC-F-C.5).
mod comandos;

// ---------- estado compartido del arranque -------------------------------------

/// Lo que el ciclo de vida comparte entre el hilo de arranque, el menú y el
/// cierre de la ventana.
///
/// PC-F-C.3: la cancelación y el hilo son RE-ARMABLES (Mutex, no valores
/// fijos): la conmutación de territorio tumba el arranque/hilo/runtime
/// actuales y arma los suyos; `origen_local` es el origen de las páginas
/// LOCALES de la cáscara (capturado al abrir la ventana en /arranque/) —
/// conmutar su camino es cómo el menú llega a las páginas sin URL absoluta
/// de plataforma alguna (tauri:// en Linux, tauri.localhost en Windows).
struct EstadoArranque {
    /// Cancelación del arranque en curso (re-armable: cada arranque trae la
    /// suya; el cierre de ventana cancela la vigente).
    cancelacion: Mutex<Cancelacion>,
    /// Hilo del arranque en curso (se une al salir: sin hilos vivos tras el
    /// cierre; re-armable por cada conmutación).
    hilo: Mutex<Option<JoinHandle<()>>>,
    /// El runtime listo (alguien tiene que tumbarlo al cerrar la ventana).
    manejable: Mutex<Option<Manejable>>,
    /// Origen de las páginas locales de la cáscara (para navegar a
    /// asistente/territorios desde el menú o el primer uso).
    origen_local: Mutex<Option<Url>>,
    /// Último diagnóstico de estado (PC-F-C.4): lo guarda quien falla (el
    /// arranque, el registro de perfiles o el vigía de muerte) y lo lee la
    /// página local por IPC (`diagnostico_leer`). None = sin fallo vigente.
    diagnostico: Mutex<Option<Diagnostico>>,
    /// La LLAVE del sync territorial (PC-F-E.4): el «Sincronizar ahora» de
    /// la página y el disparador automático comparten ESTE mutex (try_lock:
    /// jamás dos corridas vivas — §9 del diseño). Una para toda la vida de
    /// la app: hay UN territorio activo a la vez y las corridas del
    /// anterior terminan con sus propios topes (la llave las protege del
    /// solape con las nuevas).
    llave_sync: std::sync::Arc<std::sync::Mutex<()>>,
    /// El disparador automático del sync VIGENTE (PC-F-E.4): lo arma el
    /// arranque cuando el territorio trae extremo remoto y lo tumba la
    /// conmutación (el Drop activa la cancelación cooperativa — el hilo
    /// muere solo en su próximo tramo de sueño, sin esperar nadie).
    /// El CLÚSTER EMBEBIDO que esta sesión dejó arriba (PC-F-F.1): (raíz
    /// del paquete, carpeta de datos). Al salir, la app lo baja con la
    /// misma puerta del gobierno (pg-embebido --parar) — la disciplina de
    /// C.2 («sin huérfanos tras el cierre») aplicada al clúster del
    /// producto. None = esta sesión no lo aseguró (desarrollo sin paquete).
    disparador: Mutex<Option<construchub_orquestacion::sync::DisparadorSync>>,
    cluster: Mutex<Option<(PathBuf, PathBuf)>>,
}

// ---------- resolución de la configuración -------------------------------------

/// Resuelve la raíz del repositorio (donde viven suite.pin.json, sidecar/ y
/// dist/): variable `CONSTRUHUB_RAIZ` si está (desarrollo y pruebas) y, si
/// no, se sube desde el ejecutable y desde el directorio actual buscando la
/// marca `suite.pin.json` + `sidecar/sidecar.mjs`.
///
/// POR QUÉ sin rutas mágicas: el criterio de C.2 exige que el artefacto
/// llegue por `dist/plataforma-standalone-<sha12>` del pin y la base por el
/// perfil activo de C.3 — la raíz es la única coordenada que falta y se
/// resuelve con marcas visibles del propio repo. En el producto empaquetado
/// (PC-F-F) los recursos viajarán junto al binario y esta función
/// encontrará las marcas igual; hasta entonces, la app de desarrollo corre
/// desde el repo.
pub(crate) fn resolver_raiz() -> Option<PathBuf> {
    if let Ok(raiz) = std::env::var("CONSTRUHUB_RAIZ") {
        let raiz = PathBuf::from(raiz);
        return raiz_es_de_repo(&raiz).then_some(raiz);
    }
    // Subir por los ancestros de dos puntos de partida conocidos: dónde está
    // el binario (cargo target/ o el instalado) y dónde se lanzó (cwd).
    let binario = std::env::current_exe().ok()?;
    for base in [
        binario.parent()?.to_path_buf(),
        std::env::current_dir().ok()?,
    ] {
        let mut actual: Option<&Path> = Some(&base);
        while let Some(carpeta) = actual {
            if raiz_es_de_repo(carpeta) {
                return Some(carpeta.to_path_buf());
            }
            actual = carpeta.parent();
        }
    }
    None
}

/// ¿La carpeta tiene la forma del repo (pin + sidecar del contrato)? En el
/// PAQUETE instalado (PC-F-F.1) la misma forma la tiende el instalador junto
/// al exe (suite.pin.json + sidecar/ + dist/ + migraciones/ + pg/ + runtime/)
/// — así `resolver_raiz` no distingue desarrollo de producto.
fn raiz_es_de_repo(carpeta: &Path) -> bool {
    carpeta.join("suite.pin.json").is_file()
        && carpeta.join("sidecar").join("sidecar.mjs").is_file()
}

// ---------- el clúster embebido del paquete (PC-F-F.1) ---------------------------

/** Asegura el CLÚSTER EMBEBIDO del paquete antes de un arranque local.
 *
 * QUÉ: cuando el paquete instala su propio PostgreSQL (`<raiz>/pg`, los
 * binarios pineados de scripts/pg.pin.json materializados por el staging) y
 * la URL del perfil apunta a 127.0.0.1/localhost, corre el gobierno del
 * clúster (`scripts/pg-embebido.mjs --arrancar`: initdb la primera vez, el
 * RESIDENTE de una sesión anterior si sigue vivo — idempotente), lee la
 * URL que imprime y REFRESCA la URL del perfil con el host:puerto real de
 * esta sesión, conservando el NOMBRE DE LA BASE del perfil (la pieza que
 * identifica al territorio — ADR-0003).
 *
 * Devuelve (URL real, aseguró): `aseguró` = true cuando el paquete trae
 * clúster y la URL es local (la sesión que llama decide qué hacer: el
 * arranque normal marca el estado para bajarlo al salir; el alta del
 * asistente usa la URL devuelta tal cual).
 *
 * POR QUÉ por el guion de pg-embebido y no en Rust directo: el gobierno del
 * clúster ya existe y está PROBADO (B.3: initdb/pg_ctl/registros.log, la
 * trampa del demonio resuelta) — duplicarlo en Rust sería bifurcar el
 * pegamento. El guion corre con el Node del paquete (`programa_node` del
 * motor): la máquina del usuario no necesita Node instalado.
 *
 * POR QUÉ el puerto se REFRESCA cada vez y no se persiste una vez: un
 * puerto que fue libre ayer puede estar tomado hoy; el clúster elige el suyo
 * en cada arranque y la URL del perfil se re-escribe — jamás hay una URL
 * vieja apuntando a un puerto ajeno (la alternativa «puerto fijo elegido en
 * el alta» falla el día que otro proceso lo toma, y falla EN el usuario). */
pub(crate) fn asegurar_cluster_embebido(
    dir_config: &Path,
    pg_url: &str,
) -> Result<(String, bool), String> {
    // ¿URL local? Sin motor de URLs en la cáscara: la forma de las URLs del
    // perfil la conoce el motor (analizar_dsn re-valida en el arranque);
    // aquí basta el heurístico de la autoridad — usuario@127.0.0.1:puerto.
    let local = pg_url.contains("@127.0.0.1:") || pg_url.contains("@localhost:");
    if !local {
        return Ok((pg_url.to_string(), false));
    }
    // ¿El paquete trae clúster? Sin <raiz>/pg es desarrollo: nada que
    // asegurar (la URL del perfil pasa intacta — el clúster de desarrollo
    // lo levanta quien lo levantó siempre).
    let Some(raiz) = resolver_raiz() else {
        return Ok((pg_url.to_string(), false));
    };
    let binarios = raiz.join("pg");
    if !binarios.join("bin").is_dir() {
        return Ok((pg_url.to_string(), false));
    }

    // El gobierno del clúster: --arrancar es idempotente (initdb si falta,
    // residente si vive) y su URL por stdout es la puerta que B.3 dejó.
    let guion = raiz.join("scripts").join("pg-embebido.mjs");
    if !guion.is_file() {
        return Err(format!(
            "el paquete trae el clúster ({}) pero no su gobierno ({}) — instalación a medias, reinstalar",
            binarios.display(),
            guion.display()
        ));
    }
    let datos = dir_config.join("pg-datos");
    let salida = std::process::Command::new(construchub_orquestacion::programa_node(&raiz))
        .arg(&guion)
        .args(["--arrancar", "--binarios"])
        .arg(&binarios)
        .arg("--datos")
        .arg(&datos)
        .output()
        .map_err(|fallo| format!("no se pudo lanzar el gobierno del clúster ({fallo})"))?;
    if !salida.status.success() {
        let texto = format!(
            "{}{}",
            String::from_utf8_lossy(&salida.stdout),
            String::from_utf8_lossy(&salida.stderr)
        );
        let lineas: Vec<&str> = texto.lines().collect();
        let desde = lineas.len().saturating_sub(12);
        return Err(format!(
            "el clúster embebido no arrancó:\n{}",
            lineas[desde..].join("\n")
        ));
    }
    // La URL viva del clúster: la línea «postgresql://…» de la salida (la
    // MISMA puerta que B.3 documentó para el motor).
    let texto = String::from_utf8_lossy(&salida.stdout);
    let Some(linea_url) = texto
        .lines()
        .rev()
        .find(|linea| linea.contains("postgresql://"))
    else {
        return Err(
            "el gobierno del clúster no reportó su URL (falta la línea postgresql://) — revisar \
             la instalación"
                .into(),
        );
    };
    let cluster_url = linea_url
        .split("postgresql://")
        .nth(1)
        .unwrap_or_default()
        .trim();
    let Some((host_puerto, _base)) = cluster_url.split_once('/') else {
        return Err("la URL del clúster no tiene la forma esperada".into());
    };
    let url_real = sustituir_autoridad(pg_url, host_puerto);
    eprintln!(
        "· clúster embebido: asegurado — URL del territorio refrescada con el puerto de esta \
         sesión",
    );
    Ok((url_real, true))
}

/** Sustituye la AUTORIDAD (usuario@host:puerto) de una URL postgresql,
 *  conservando esquema, base y query — la pieza que `asegurar_cluster…`
 *  usa para poner el host:puerto vivo del clúster en la URL del perfil. */
fn sustituir_autoridad(url: &str, host_puerto_nuevo: &str) -> String {
    let Some(pos_autoridad) = url.find("://").map(|pos| pos + "://".len()) else {
        return url.to_string();
    };
    let resto = &url[pos_autoridad..];
    let hasta_base = resto.find('/').unwrap_or(resto.len());
    let autoridad = &resto[..hasta_base];
    let usuario = autoridad.split('@').next().unwrap_or_default();
    let nueva = if autoridad.contains('@') {
        format!("{usuario}@{host_puerto_nuevo}")
    } else {
        host_puerto_nuevo.to_string()
    };
    format!("{}//{nueva}{}", &url[..pos_autoridad], &resto[hasta_base..])
}

/** Baja el clúster embebido que esta sesión dejó arriba (PC-F-F.1): la
 *  MISMA puerta del gobierno en modo parada (`pg_ctl stop -m fast`, con su
 *  checkpoint limpio — B.3). Best-effort al cierre: un fallo se registra y
 *  la salida continúa (el residente de un cierre sucio lo reutiliza el
 *  próximo arranque — la idempotencia de --arrancar lo tolera). */
fn detener_cluster_embebido(raiz: &Path, datos: &Path) {
    let guion = raiz.join("scripts").join("pg-embebido.mjs");
    let binarios = raiz.join("pg");
    if !guion.is_file() {
        return;
    }
    let salida = std::process::Command::new(construchub_orquestacion::programa_node(raiz))
        .arg(&guion)
        .args(["--parar", "--binarios"])
        .arg(&binarios)
        .arg("--datos")
        .arg(datos)
        .output();
    match salida {
        Ok(salida) if salida.status.success() => {
            eprintln!("· cáscara: clúster embebido detenido al cerrar (pg_ctl stop -m fast)")
        }
        Ok(salida) => eprintln!(
            "· cáscara: el clúster embebido no se pudo detener al cerrar (código {}) — el \
             próximo arranque reutiliza el residente",
            salida.status.code().unwrap_or(-1)
        ),
        Err(fallo) => {
            eprintln!("· cáscara: no se pudo lanzar la parada del clúster ({fallo})")
        }
    }
}

// ---------- diagnóstico: guardar y navegar a SU página (PC-F-C.4) ----------------

/// Guarda el diagnóstico en el estado compartido (lo leerá la página con
/// `diagnostico_leer`) y navega la WebView a la página que le corresponde
/// según su clase (`PaginaEstado::camino` del motor — el mapeo «fallo →
/// página» es lógica probada del motor, la cáscara solo navega).
///
/// POR QUÉ el `eprintln!` se conserva en quien llama: el registro de la
/// cáscara sigue siendo la evidencia de las sesiones de trabajo (directriz
/// 6); la página es lo mismo, puesto en manos del usuario.
fn registrar_diagnostico(manejador: &AppHandle, diagnostico: Diagnostico) {
    // El camino se toma ANTES de mover el diagnóstico al estado: `camino()`
    // es Copy sobre la clase de página, pero el struct ya viaja entero.
    let pagina = diagnostico.pagina;
    {
        let estado = manejador.state::<EstadoArranque>();
        let mut guardia = estado
            .diagnostico
            .lock()
            .unwrap_or_else(|envenenado| envenenado.into_inner());
        *guardia = Some(diagnostico);
    }
    navegar_local(manejador, pagina.camino());
}

// ---------- navegación de las páginas locales -----------------------------------

/// Navega la WebView a una PÁGINA LOCAL de la cáscara (asistente,
/// territorios) cambiando el camino del origen local capturado al abrir la
/// ventana: jamás una URL absoluta de plataforma (tauri:// vs
/// tauri.localhost) — el origen ya es el correcto, solo cambia la ruta.
fn navegar_local(manejador: &AppHandle, camino: &str) {
    let Some(ventana) = manejador.get_webview_window("principal") else {
        eprintln!("· cáscara: la ventana «principal» ya no existe");
        return;
    };
    let origen = {
        let estado = manejador.state::<EstadoArranque>();
        let guardia = estado
            .origen_local
            .lock()
            .unwrap_or_else(|envenenado| envenenado.into_inner());
        guardia.clone()
    };
    let Some(mut destino) = origen else {
        eprintln!("✗ cáscara: sin origen local capturado — no se puede navegar a {camino}");
        return;
    };
    destino.set_path(camino);
    if let Err(fallo) = ventana.navigate(destino) {
        eprintln!("✗ cáscara: no se pudo navegar a {camino} ({fallo})");
    }
}

/// Navega la WebView a la SUITE (el runtime listo actual) — «Volver a la
/// suite» del menú. Sin runtime vivo no navega: el diagnóstico queda en el
/// registro y la página de territorios (desde donde se llegó) sigue siendo
/// la superficie correcta para arrancarlo de nuevo.
fn navegar_suite(manejador: &AppHandle) {
    let Some(ventana) = manejador.get_webview_window("principal") else {
        return;
    };
    let url = {
        let estado = manejador.state::<EstadoArranque>();
        let guardia = estado
            .manejable
            .lock()
            .unwrap_or_else(|envenenado| envenenado.into_inner());
        guardia.as_ref().map(|runtime| runtime.url().to_string())
    };
    match url {
        Some(url) => {
            // La URL del runtime ya llegó validada por el motor (solo
            // http://127.0.0.1:<puerto>): si el parse fallara igual, se
            // reporta y la WebView se queda donde está — sin panic.
            let destino = Url::parse(&url).inspect_err(|fallo| {
                eprintln!("✗ cáscara: la URL del runtime no es navegable ({fallo}) — {url}");
            });
            if let Ok(destino) = destino {
                if let Err(fallo) = ventana.navigate(destino) {
                    eprintln!("✗ cáscara: no se pudo volver a la suite ({fallo}) — {url}");
                }
            }
        }
        None => {
            eprintln!(
                "· menú: no hay runtime vivo — la página de territorios o el asistente saben \
                 arrancarlo"
            );
        }
    }
}

// ---------- conmutación de territorio (PC-F-C.3) --------------------------------

/// Detiene el runtime actual (si vive) y arranca con el perfil ACTIVO de
/// perfiles.json — o abre el asistente de primer uso si no hay perfiles.
///
/// Es la ÚNICA vía de arranque de la cáscara: la usa el `setup` inicial y la
/// usa el comando `runtime_conmutar` de la páginas (la conmutación de
/// territorio con REINICIO del runtime: parar el Manejable actual → arrancar
/// con la URL del perfil activo — el motor de C.2 ya exponía detener/arrancar).
/// El trabajo corre en un hilo propio: detener espera el cierre limpio del
/// contrato (tope de 15 s del motor) y la interfaz no se congela.
///
/// SECUENCIA (mismo orden que el cierre de la ventana — sin carreras):
///   1. Cancelar el arranque en curso y UNIR su hilo (ya sea porque terminó
///      por la cancelación o porque guardó su manejable, aquí no sigue vivo
///      ninguno de la conmutación anterior).
///   2. Detener el runtime listo: cierre de stdin (EOF → código 0); kill
///      solo si el tope vence — nunca la primera opción.
///   3. Releer perfiles.json DEL DISCO (la verdad entre conmutaciones) y
///      armar el arranque nuevo; sin perfil activo → asistente.
fn conmutar(manejador: &AppHandle) {
    let manejador = manejador.clone();
    std::thread::spawn(move || {
        let estado = manejador.state::<EstadoArranque>();

        // 1. Cancelar y unir el arranque anterior (candado solo el take).
        let cancelacion_previa = {
            let guardia = estado
                .cancelacion
                .lock()
                .unwrap_or_else(|envenenado| envenenado.into_inner());
            guardia.clone()
        };
        cancelacion_previa.store(true, Ordering::Relaxed);
        let hilo_previo = {
            let mut guardia = estado
                .hilo
                .lock()
                .unwrap_or_else(|envenenado| envenenado.into_inner());
            guardia.take()
        };
        if let Some(hilo) = hilo_previo {
            let _ = hilo.join();
        }

        // 1½. Tumbar el disparador automático del sync (PC-F-E.4): el Drop
        //     activa la cancelación cooperativa — el hilo muere solo en su
        //     próximo tramo de sueño, sin esperar nadie (una corrida ya en
        //     vuelo contra el territorio ANTERIOR termina con sus propios
        //     topes: la llave compartida impide que el disparador nuevo
        //     solape nada mientras tanto).
        {
            let mut guardia = estado
                .disparador
                .lock()
                .unwrap_or_else(|envenenado| envenenado.into_inner());
            *guardia = None;
        }

        // 2. Detener el runtime listo (el candado solo envuelve el take —
        //    detener corre fuera de él).
        let runtime_previo = {
            let mut guardia = estado
                .manejable
                .lock()
                .unwrap_or_else(|envenenado| envenenado.into_inner());
            guardia.take()
        };
        if let Some(runtime) = runtime_previo {
            let cierre = runtime.detener();
            eprintln!(
                "· conmutación: runtime del territorio anterior detenido (código {}, forma {:?})",
                cierre
                    .codigo
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "sin reportar".to_string()),
                cierre.forma
            );
        }

        // 3. Arrancar con el perfil activo (o abrir el asistente).
        lanzar_con_perfil_activo(&manejador);
    });
}

/// Lee el perfil ACTIVO de perfiles.json (del disco, siempre) y arma el
/// arranque del runtime con su URL; sin perfil activo abre el asistente de
/// primer uso — la primera pantalla que ve quien instala la app. Si el
/// registro mismo está dañado, la página de perfiles con su guía de
/// reparación (PC-F-C.4) — el diagnóstico del análisis viaja al estado.
fn lanzar_con_perfil_activo(manejador: &AppHandle) {
    // El latido de la CONMUTACIÓN: el registro de la cáscara se lee como
    // una historia (proceso → ventana → conmutación → clúster → migraciones
    // → sidecar → WebView) — esta línea abre el capítulo del perfil activo.
    eprintln!("· cáscara: conmutando al perfil activo (leyendo perfiles.json)");
    // Limpiar el diagnóstico del intento anterior (PC-F-C.4): la página de
    // estado que se abra ahora pintará el fallo de ESTE arranque, no el de
    // una conmutación ya superada.
    {
        let estado = manejador.state::<EstadoArranque>();
        let mut guardia = estado
            .diagnostico
            .lock()
            .unwrap_or_else(|envenenado| envenenado.into_inner());
        *guardia = None;
    }
    // El directorio de configuración del usuario (mismo que el sidecar resuelve
    // para los secretos — perfiles.json vive junto a secretos.json, ADR-0003).
    let dir_config = match construchub_orquestacion::perfiles::directorio_config() {
        Ok(dir) => dir,
        Err(fallo) => {
            eprintln!("✗ perfiles: {fallo}");
            registrar_diagnostico(manejador, diagnostico_de_perfiles(&fallo));
            return;
        }
    };
    let pg_url = match construchub_orquestacion::perfiles::url_base_activa(&dir_config) {
        Ok(Some(url)) => url,
        Ok(None) => {
            eprintln!("· perfiles: sin territorio activo — abriendo el asistente de primer uso");
            navegar_local(manejador, "/asistente/index.html");
            return;
        }
        Err(fallo) => {
            // Registro dañado: diagnóstico íntegro al registro de la cáscara Y
            // página «fallo-perfiles» con la ruta y la guía de reparación
            // (PC-F-C.4 — antes quedaba solo en el `eprintln!`).
            eprintln!("✗ perfiles: {fallo}");
            registrar_diagnostico(manejador, diagnostico_de_perfiles(&fallo));
            return;
        }
    };
    // Territorio que arranca (PC-F-C.4): releído del MISMO registro — lo
    // pintan la página de arranque y cualquier diagnóstico de fallo; si la
    // releitura fallara (registro dañado a medias), None y las páginas lo
    // omiten: no se inventa un territorio.
    let territorio = construchub_orquestacion::perfiles::cargar(&dir_config)
        .ok()
        .and_then(|registro| registro.perfil_activo().map(|perfil| perfil.nombre.clone()));

    // PC-F-F.1 — EL CABLEADO DEL CLÚSTER EMBEBIDO: si el paquete instala su
    // propio PostgreSQL (<raiz>/pg del instalador) y la URL del perfil
    // apunta a la máquina local, el clúster del escritorio se ASEGURA antes
    // del arranque (initdb la primera vez; el residente de una sesión
    // anterior, si vive) y la URL del perfil se REFRESCA con el puerto real
    // de esta sesión — la URL en perfiles.json ES la persistencia del
    // puerto (cada arranque la re-escribe; el nombre de la base es lo que
    // aporta el perfil, el puerto lo decide el clúster). En desarrollo (sin
    // paquete) nada cambia: la URL del perfil pasa tal cual.
    let pg_url = match asegurar_cluster_embebido(&dir_config, &pg_url) {
        Ok((url_real, aseguro)) => {
            if aseguro {
                if let Some(raiz) = resolver_raiz() {
                    let estado = manejador.state::<EstadoArranque>();
                    *estado
                        .cluster
                        .lock()
                        .unwrap_or_else(|envenenado| envenenado.into_inner()) =
                        Some((raiz, dir_config.join("pg-datos")));
                }
                // La persistencia del PUERTO (el comentario de arriba): la
                // URL refrescada se re-escribe en el perfil ACTIVO — el sync
                // (`config_del_perfil`) releerá el DISCO, no esta memoria; sin
                // re-escribir, un cambio de puerto entre sesiones dejaría al
                // sync apuntando al puerto de ayer. Si el re-guardado falla,
                // la sesión SIGUE con la URL viva (el arranque no se pierde
                // por perfiles.json) — pero se reporta: sync quedaría cojo
                // hasta el próximo arranque.
                if let Err(fallo) =
                    construchub_orquestacion::perfiles::fijar_url_activa(&dir_config, &url_real)
                {
                    eprintln!("· clúster: no se pudo persistir la URL del puerto ({fallo}) — la sesión corre con la URL en memoria; sync podría fallar hasta el próximo arranque");
                }
            }
            url_real
        }
        Err(fallo) => {
            // El fallo del clúster es un fallo de ARRANQUE más: diagnóstico
            // íntegro al registro y SU página (fallo-arranque) — el usuario
            // ve la causa real (pg_ctl, permisos, disco), no una ventana
            // muda.
            eprintln!("✗ clúster embebido: {fallo}");
            let diagnostico =
                diagnostico_de_fallo(&Fallo::Configuracion(fallo), territorio.as_deref());
            registrar_diagnostico(manejador, diagnostico);
            return;
        }
    };

    // Armar la cancelación y el hilo nuevos (re-armables: los anteriores se
    // tumbaron en `conmutar`).
    let cancelacion = cancelacion_nueva();
    {
        let estado = manejador.state::<EstadoArranque>();
        let mut guardia = estado
            .cancelacion
            .lock()
            .unwrap_or_else(|envenenado| envenenado.into_inner());
        *guardia = cancelacion.clone();
    }
    let hilo = lanzar_arranque(
        manejador.clone(),
        cancelacion,
        pg_url,
        dir_config,
        territorio,
    );
    {
        let estado = manejador.state::<EstadoArranque>();
        let mut guardia = estado
            .hilo
            .lock()
            .unwrap_or_else(|envenenado| envenenado.into_inner());
        *guardia = Some(hilo);
    }
}

// ---------- hilo de arranque ----------------------------------------------------

/// Lanza la orquestación en un hilo propio y conecta su resultado con la
/// ventana: al quedar listo navega la WebView a la URL del contrato y arma
/// el VIGÍA de muerte (PC-F-C.4); al fallar, SU página de estado con el
/// diagnóstico íntegro del motor — «fallo-base» para la base inalcanzable,
/// «fallo-arranque» para el resto; la cancelación (ventana cerrada o
/// territorio conmutado) no tiene página: es un apagado pedido a propósito.
///
/// La URL de la base llega del perfil ACTIVO (PC-F-C.3) y el directorio de
/// configuración es el mismo de perfiles.json — así el sidecar genera sus
/// secretos de sesión JUNTO al registro de perfiles del usuario. El
/// TERRITORIO (nombre del perfil activo) viaja con el arranque: lo pintan la
/// página de arranque y los diagnósticos de fallo (PC-F-C.4).
fn lanzar_arranque(
    manejador: AppHandle,
    cancelacion: Cancelacion,
    pg_url: String,
    dir_config: PathBuf,
    territorio: Option<String>,
) -> JoinHandle<()> {
    std::thread::spawn(move || {
        // Configuración de PRODUCTO: secuencia completa con el sidecar del
        // repositorio — sin puertas de prueba (esas viven en las pruebas).
        // Sin raíz resuelta también hay página: es un fallo de arranque más
        // del mismo tipo «configuración» del motor, no un `eprintln!` mudo.
        let Some(raiz) = resolver_raiz() else {
            let fallo = Fallo::Configuracion(
                "no se halló la raíz del repo (suite.pin.json + sidecar/) — exportar \
                 CONSTRUHUB_RAIZ con la carpeta del repositorio"
                    .into(),
            );
            eprintln!("✗ orquestación: {fallo}");
            registrar_diagnostico(
                &manejador,
                diagnostico_de_fallo(&fallo, territorio.as_deref()),
            );
            return;
        };
        let mut configuracion = Configuracion::nueva(&raiz, &pg_url);
        // El clon NO es capricho: la configuración toma su copia y el hilo
        // conserva la propia para leer la semilla del territorio tras
        // SIDECAR_LISTO (PC-F-D.2) — sin él, el move deja el préstamo
        // posterior sin valor (E0382, cobrado por la CI de la cáscara).
        configuracion.config_dir = Some(dir_config.clone());
        match arrancar(&configuracion, &cancelacion) {
            Ok(manejable) => {
                // El contrato cumplido: la suite YA sirve en esta URL (el
                // sidecar solo emite SIDECAR_LISTO tras su guarda de salud).
                let url = manejable.url().to_string();
                // PC-F-D.2 (entrega por pantalla): si ESTE territorio tiene
                // credenciales iniciales sin entregar (primer arranque que
                // sembró al administrador, o un cierre antes de entrar), la
                // página de credenciales va PRIMERO — el usuario copia su
                // acceso y entra; si no, directo a la suite como siempre.
                let semilla_pendiente =
                    construchub_orquestacion::semilla::leer(&dir_config, &pg_url)
                        .is_some_and(|credenciales| !credenciales.mostrada);
                if semilla_pendiente {
                    eprintln!(
                        "· cáscara: credenciales iniciales pendientes — WebView en la página \
                         de credenciales (PC-F-D.2)"
                    );
                    navegar_local(&manejador, "/credenciales/index.html");
                } else if let Some(ventana) = manejador.get_webview_window("principal") {
                    // Los dos errores posibles (URL malformada — ya validada por
                    // el motor — y fallo de navegación) se aplanan a String para
                    // un solo diagnóstico en español del intento completo.
                    let resultado = Url::parse(&url)
                        .map_err(|fallo| fallo.to_string())
                        .and_then(|destino| {
                            ventana.navigate(destino).map_err(|fallo| fallo.to_string())
                        });
                    match resultado {
                        Ok(()) => eprintln!("· cáscara: WebView apuntada a la suite local ({url})"),
                        Err(fallo) => eprintln!(
                            "✗ cáscara: no se pudo apuntar la WebView a {url} ({fallo}) — el \
                             runtime sigue vivo; el menú «Volver a la suite» reintenta la \
                             navegación"
                        ),
                    }
                } else {
                    eprintln!(
                        "· cáscara: la ventana «principal» ya no existe; el runtime se apaga al \
                         salir de la app (código 0 del contrato)"
                    );
                }
                // Alguien tiene que poder tumbarlo: el estado global guarda
                // el manejable hasta el RunEvent::Exit.
                if let Some(estado) = manejador.try_state::<EstadoArranque>() {
                    *estado
                        .manejable
                        .lock()
                        .unwrap_or_else(|envenenado| envenenado.into_inner()) = Some(manejable);
                }
                // Y alguien tiene que NOTAR si muere solo: el vigía de muerte
                // (PC-F-C.4) — la puerta que el motor dejó (`esta_vivo`/
                // `esperar_muerte`) convertida en página de diagnóstico.
                armar_vigia_muerte(manejador.clone(), cancelacion, territorio);
                // PC-F-E.4: el disparador automático del sync (diseño §9) —
                // SOLO si el territorio trae extremo remoto (un territorio
                // 100 % local no tiene nada que sincronizar) y SIEMPRE tras
                // SIDECAR_LISTO (nunca durante el arranque crítico).
                armar_disparador_sync(&manejador, &dir_config);
            }
            Err(fallo) => {
                // Diagnóstico íntegro al registro de la cáscara Y página de
                // estado con SU clase (PC-F-C.4): la base inalcanzable lleva
                // la guía de la base de datos, el resto la general de
                // arranque. La cancelación no tiene página (apagado pedido).
                eprintln!("✗ orquestación: {fallo}");
                if !matches!(fallo, Fallo::Cancelado) {
                    registrar_diagnostico(
                        &manejador,
                        diagnostico_de_fallo(&fallo, territorio.as_deref()),
                    );
                }
            }
        }
    })
}

// ---------- disparador automático del sync (PC-F-E.4, diseño §9) ------------------

/// Arma el disparador automático del sync para el perfil ACTIVO — SOLO si
/// trae extremo remoto (sin él, el territorio es 100 % local: nada que
/// sincronizar y el disparador queda apagado, que la página lo pinta). El
/// disparador vive en el MOTOR (todo el bucle, el backoff y la llave); la
/// cáscara solo lo guarda para tumbarlo en la conmutación/cierre.
fn armar_disparador_sync(manejador: &AppHandle, dir_config: &std::path::Path) {
    let Ok(registro) = construchub_orquestacion::perfiles::cargar(dir_config) else {
        return; // sin registro legible no hay perfil: el arranque ya lo diagnosticó
    };
    let Some(perfil) = registro.perfil_activo() else {
        return;
    };
    if perfil.endpoint_neon.is_none() {
        eprintln!(
            "· cáscara: territorio «{}» sin extremo de sincronización — disparador automático apagado",
            perfil.nombre
        );
        return;
    }
    let cfg = construchub_orquestacion::sync::config_del_perfil(dir_config, perfil);
    let estado = manejador.state::<EstadoArranque>();
    let llave = estado.llave_sync.clone();
    let disparador = construchub_orquestacion::sync::DisparadorSync::lanzar(
        cfg,
        construchub_orquestacion::sync::ConfigDisparador::default(),
        llave,
    );
    *estado
        .disparador
        .lock()
        .unwrap_or_else(|envenenado| envenenado.into_inner()) = Some(disparador);
    eprintln!(
        "· cáscara: disparador automático del sync armado para «{}» (primera corrida tras 30 s \
         de SIDECAR_LISTO — §9)",
        perfil.nombre
    );
}

// ---------- vigía de muerte del runtime (PC-F-C.4) -------------------------------

/// Hilo que vigila el runtime LISTO por si muere solo (crash tras servir):
/// al observar la muerte NO intencional, guarda el diagnóstico (código de
/// salida + registro reciente + territorio) y navega a la página
/// «fallo-muerte» — el usuario lo ve en pantalla, no en un registro
/// de desarrollador.
///
/// CÓMO distingue la muerte inesperada del apagado pedido: `conmutar` y el
/// cierre de ventana SIEMPRE cancelan el arranque ANTES de tomar el
/// manejable (esa es su secuencia desde C.3/C.2). Entonces:
///   - si MI cancelación está activa → el apagado fue pedido: me callo;
///   - si el manejable ya no está en el estado → lo tomaron (conmutación o
///     cierre): me callo — la muerte la causó quien lo detuvo;
///   - solo si NO hay cancelación Y sigue en su sitio Y está muerto →
///     muerte inesperada: página.
///
/// El doble re-chequeo después de observar la muerte cierra la carrera
/// (cancelación que llega justo entre la observación y la navegación).
///
/// POR QUÉ sondeo `esta_vivo` y no `esperar_muerte` en bucle: el manejable
/// vive en el estado bajo candado (dueño único de C.2 — `detener` lo
/// consume); sostener el candado durante una espera larga bloquearía a
/// conmutar/cierre. El sondeo corto (250 ms) es la MISMA señal (`salida`
/// compartida con el hilo vigía del motor) y el candado se suelta en cada
/// ciclo; `esperar_muerte` queda como la puerta del motor para quien pueda
/// sostener la referencia (las pruebas de C.4 la usan así).
fn armar_vigia_muerte(manejador: AppHandle, cancelacion: Cancelacion, territorio: Option<String>) {
    std::thread::spawn(move || {
        loop {
            // 1. Apagado intencional ya en marcha (conmutación o cierre):
            //    la muerte que voy a ver es la pedida — no es fallo del usuario.
            if cancelacion.load(Ordering::Relaxed) {
                return;
            }
            // 2. Mirar el runtime (candado corto: solo leer la señal).
            let muerto = {
                let estado = manejador.state::<EstadoArranque>();
                let guardia = estado
                    .manejable
                    .lock()
                    .unwrap_or_else(|envenenado| envenenado.into_inner());
                match guardia.as_ref() {
                    // Lo tomaron (conmutación/cierre): el runtime que yo
                    // vigilaba ya no está aquí — la próxima conmutación arma
                    // su propia vigía.
                    None => return,
                    Some(manejable) => !manejable.esta_vivo(),
                }
            };
            if !muerto {
                std::thread::sleep(Duration::from_millis(250));
                continue;
            }
            // 3. Muerte observada — re-verificar que nadie la pidió a propósito
            //    y que sigue en su sitio (cierre de la carrera descrita arriba).
            if cancelacion.load(Ordering::Relaxed) {
                return;
            }
            let tomado = {
                let estado = manejador.state::<EstadoArranque>();
                let guardia = estado
                    .manejable
                    .lock()
                    .unwrap_or_else(|envenenado| envenenado.into_inner());
                guardia.is_none()
            };
            if tomado {
                return;
            }
            // 4. Muerte inesperada confirmada: capturar código y registro
            //    reciente (la evidencia que la página pinta) y navegar.
            let (codigo, registro) = {
                let estado = manejador.state::<EstadoArranque>();
                let guardia = estado
                    .manejable
                    .lock()
                    .unwrap_or_else(|envenenado| envenenado.into_inner());
                match guardia.as_ref() {
                    Some(manejable) => (manejable.codigo_salida(), manejable.registro_reciente(40)),
                    None => return,
                }
            };
            let codigo_texto = codigo
                .map(|valor| valor.to_string())
                .unwrap_or_else(|| "sin reportar".into());
            eprintln!(
                "✗ estado: el runtime del territorio murió solo (código {codigo_texto}) — \
                 abriendo la página de diagnóstico"
            );
            registrar_diagnostico(
                &manejador,
                diagnostico_de_muerte(codigo, registro, territorio.as_deref()),
            );
            return;
        }
    });
}

// ---------- puerta de entrada ---------------------------------------------------

// QUÉ: puerta de entrada de la cáscara; la llama `src/main.rs`.
// POR QUÉ: con `tauri::generate_context!()` el archivo `tauri.conf.json`
// (ventana, CSP, iconos, assets) queda validado e incrustado EN COMPILACIÓN:
// si algo de la configuración está mal, el error aparece en la CI de Rust
// (criterio de PC-F-C.1) y no en la pantalla del usuario.
// El atributo `mobile_entry_point` es la marca canónica de los andamios
// Tauri 2 para que esta misma función sirva de entrada si algún día se
// compila para móvil; en el escritorio de Windows es inerte.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
/// Redirige el stderr del proceso a `<config>/arranque.log` cuando NO hay
/// consola de verdad (PC-F-F.1). Solo release: en debug la consola de
/// `cargo tauri dev` es la herramienta de las sesiones de trabajo y no se
/// toca. La regla es por TIPO de handle, no por presencia: quien lance el
/// release desde una terminal ve su consola (FILE_TYPE_CHAR se respeta);
/// el Explorador (handle nulo) y los pipes de la CI (FILE_TYPE_PIPE) van
/// al archivo — el registro de la sesión SIEMPRE tiene dónde vivir. El
/// archivo se TRUNCA por sesión: arranque.log ES la sesión corriente (la
/// invariante de la prueba de instalación y de soporte — leerlo es leer
/// ESTA sesión; la retención entre sesiones es asunto de F.3/G).
#[cfg(all(windows, not(debug_assertions)))]
fn redirigir_registro_a_archivo() {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::Storage::FileSystem::{GetFileType, FILE_TYPE_CHAR};
    use windows_sys::Win32::System::Console::{GetStdHandle, SetStdHandle, STD_ERROR_HANDLE};

    // ¿El stderr actual es una consola de verdad? Un handle nulo (lanzamiento
    // desde el Explorador) o un pipe (la CI) no lo son — van al archivo.
    let actual = unsafe { GetStdHandle(STD_ERROR_HANDLE) };
    if actual != 0 && unsafe { GetFileType(actual) } == FILE_TYPE_CHAR {
        return; // terminal visible: el registro vive donde el usuario lo ve
    }
    // El archivo de la sesión en el directorio de configuración del usuario
    // (el MISMO de perfiles.json — ADR-0003). Cualquier fallo aquí JAMÁS
    // cuesta el arranque: sin archivo se sigue con el canal que hubiera.
    let Ok(dir_config) = construchub_orquestacion::perfiles::directorio_config() else {
        return;
    };
    let Ok(archivo) = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(dir_config.join("arranque.log"))
    else {
        return;
    };
    // El handle del archivo pasa a ser el stderr del PROCESO: el std lee el
    // handle estándar en cada escritura, así que todo eprintln! posterior
    // (y los panics — incluido el del .expect de build) aterriza en el
    // archivo. El File se olvida A PROPÓSITO: el handle es del proceso
    // hasta el final; olvidarlo solo si SetStdHandle triunfó (si falla, el
    // File cae y cierra limpio, y el stderr queda como estaba).
    let cambio = unsafe { SetStdHandle(STD_ERROR_HANDLE, archivo.as_raw_handle() as HANDLE) };
    if cambio != 0 {
        std::mem::forget(archivo);
    }
}

pub fn run() {
    // EL REGISTRO DE LA SESIÓN (PC-F-F.1): en release, si stderr no es una
    // consola de verdad (usuario desde el Explorador, prueba de instalación
    // de la CI), la sesión escribe su registro a <config>/arranque.log —
    // el binario es subsistema GUI: su stderr NO existe para quien no tenga
    // terminal, y una sesión muda es indistinguible de una colgada (la
    // lección de la corrida: app viva, ventana creada, CERO líneas al pipe).
    #[cfg(all(windows, not(debug_assertions)))]
    redirigir_registro_a_archivo();
    // EL PRIMER LATIDO del proceso (PC-F-F.1): separa «el proceso vive y su
    // registro llega» de «la ventana no llegó a crearse» — en la prueba de
    // instalación de la CI, una cáscara MUDA colgada en la inicialización
    // de la WebView era indistinguible del silencio del pipe; con esta
    // línea el tramo del problema se lee en el propio registro.
    eprintln!("· cáscara: proceso arriba");
    let aplicacion = tauri::Builder::default()
        // Los comandos IPC de las páginas locales (asistente, territorios,
        // páginas de estado, novedades, credenciales y respaldo):
        // perfiles_listar / perfiles_alta / perfiles_activar /
        // runtime_conmutar / runtime_url (PC-F-C.3), diagnostico_leer
        // (PC-F-C.4 — las páginas de estado leen el diagnóstico guardado
        // por la cáscara al fallar), novedades_leer (PC-F-C.5 — la vista
        // «Novedades» lee el CHANGELOG del binario), semilla_leer /
        // semilla_mostrada / runtime_navegar (PC-F-D.2 — la entrega por
        // pantalla de las credenciales iniciales del territorio y la
        // entrada a la suite tras copiarlas) y respaldo_crear /
        // respaldos_listar / respaldo_restaurar / respaldo_contar
        // (PC-F-D.3 — el respaldo del territorio con SHA-256 y su
        // restauración verificada).
        .invoke_handler(tauri::generate_handler![
            comandos::perfiles_listar,
            comandos::perfiles_alta,
            comandos::perfiles_activar,
            comandos::runtime_conmutar,
            comandos::runtime_url,
            comandos::diagnostico_leer,
            comandos::novedades_leer,
            comandos::semilla_leer,
            comandos::semilla_mostrada,
            comandos::runtime_navegar,
            comandos::respaldo_crear,
            comandos::respaldos_listar,
            comandos::respaldo_restaurar,
            comandos::respaldo_contar,
            comandos::sync_estado,
            comandos::sync_correr,
            comandos::sync_conflicto_resolver,
        ])
        .setup(|app| {
            // El SEGUNDO latido: las ventanas de tauri.conf.json YA existen
            // — en Windows eso incluye la inicialización COMPLETA de WebView2
            // (la pieza que puede tardar o colgarse donde no hay escritorio
            // real). Esta línea delimita el tramo en el registro.
            eprintln!("· cáscara: ventana lista — armando el estado y el menú");
            // Estado del arranque ANTES de la conmutación inicial: sus hilos
            // guardan aquí su resultado y el cierre de la ventana lo consume.
            app.manage(EstadoArranque {
                cancelacion: Mutex::new(cancelacion_nueva()),
                hilo: Mutex::new(None),
                manejable: Mutex::new(None),
                origen_local: Mutex::new(None),
                diagnostico: Mutex::new(None),
                llave_sync: std::sync::Arc::new(std::sync::Mutex::new(())),
                disparador: Mutex::new(None),
                cluster: Mutex::new(None),
            });

            let Some(ventana) = app.get_webview_window("principal") else {
                return Err("la ventana «principal» no existe en tauri.conf.json".into());
            };

            // Capturar el ORIGEN LOCAL de la cáscara: la ventana abre en
            // /arranque/index.html (frontendDist: paginas) — ese origen
            // (tauri://localhost en Linux, http://tauri.localhost en Windows)
            // es el único desde el que el menú y el primer uso navegan a
            // asistente/territorios sin inventar URLs por plataforma.
            {
                let estado = app.state::<EstadoArranque>();
                let mut guardia = estado
                    .origen_local
                    .lock()
                    .unwrap_or_else(|envenenado| envenenado.into_inner());
                *guardia = Some(
                    ventana
                        .url()
                        .map_err(|fallo| format!("sin URL inicial de la ventana: {fallo}"))?,
                );
            }

            // MENÚ TERRITORIAL, RESPALDO, SINCRONIZACIÓN Y NOVEDADES
            // (PC-F-C.3/D.3/E.4/C.5): «Territorios…» abre la página de
            // perfiles (alta/activación/conmutación) desde cualquier punto —
            // incluso con la suite servida; «Respaldo…» abre la página del
            // respaldo del territorio (PC-F-D.3: crear respaldos con SHA-256
            // y restaurarlos — el dato del usuario, en su carpeta local);
            // «Sincronización…» abre la página del sync territorial
            // (PC-F-E.4: el estado por territorio, la cola pendiente y los
            // conflictos con decisión asistida — «Sincronizar ahora» y el
            // disparador automático del diseño §9); «Novedades…» abre la
            // vista del CHANGELOG del repo (directriz 5: «se enlaza desde la
            // app», el patrón changelog.ts del módulo Control de Obra del
            // original — aquí como página LOCAL de la cáscara, sin tocar la
            // suite); «Volver a la suite» regresa al runtime vivo (o lo
            // avisa si no lo hay). Menú nativo y no botones dentro de la
            // suite: la suite NO se toca (ADR-0004) — el pegamento vive en
            // la cáscara.
            let item_territorios =
                MenuItem::with_id(app, "territorios", "Territorios…", true, None::<&str>)?;
            let item_respaldo =
                MenuItem::with_id(app, "respaldo", "Respaldo…", true, None::<&str>)?;
            let item_sincronizacion =
                MenuItem::with_id(app, "sincronizacion", "Sincronización…", true, None::<&str>)?;
            let item_novedades =
                MenuItem::with_id(app, "novedades", "Novedades…", true, None::<&str>)?;
            let item_suite =
                MenuItem::with_id(app, "volver-suite", "Volver a la suite", true, None::<&str>)?;
            let menu = Menu::with_items(
                app,
                &[
                    &item_territorios,
                    &item_respaldo,
                    &item_sincronizacion,
                    &item_novedades,
                    &item_suite,
                ],
            )?;
            ventana.set_menu(menu)?;
            // El despacho del menú: la cáscara entera habla español (directriz
            // 1 — y el usuario final es personal técnico de la construcción).
            app.on_menu_event(|manejador, evento| match evento.id().0.as_str() {
                "territorios" => navegar_local(manejador, "/territorios/index.html"),
                "respaldo" => navegar_local(manejador, "/respaldo/index.html"),
                "sincronizacion" => navegar_local(manejador, "/sincronizacion/index.html"),
                "novedades" => navegar_local(manejador, "/novedades/index.html"),
                "volver-suite" => navegar_suite(manejador),
                otro => eprintln!("· menú: elemento sin despacho («{otro}»)"),
            });

            // Arranque inicial de la app: conmutar lee perfiles.json y arma
            // el runtime del perfil activo — o abre el asistente de primer
            // uso (la puerta interina CONSTRUHUB_PG_URL de C.2 ya no existe:
            // el perfil activo es la única fuente de la URL de la base).
            conmutar(app.handle());
            Ok(())
        })
        .build(tauri::generate_context!())
        // QUÉ: si el runtime de la ventana falla, la cáscara muere con un
        // mensaje claro en español en vez de un panic críptico.
        // POR QUÉ: el usuario final de la suite es personal técnico de la
        // construcción, no un desarrollador — los mensajes que ve (o que
        // reporta a soporte) hablan su idioma (directriz de español de Cuba,
        // AGENTS.md §4-4).
        .expect("la cáscara de ConstrucHub Suite PC no pudo arrancar");

    // CICLO DE VIDA CON APAGADO LIMPIO (criterio PC-F-C.2): el bucle de
    // eventos con callback reemplaza al `.run(contexto)` simple para poder
    // interceptar la salida — cerrar la ventana debe tumbar el runtime con
    // el código 0 del contrato, no dejarlo huérfano en un puerto.
    aplicacion.run(|manejador, evento| {
        if !matches!(evento, RunEvent::Exit) {
            return;
        }
        let estado = manejador.state::<EstadoArranque>();
        // 1. Cancelar un arranque aún en curso (el motor mata al sidecar a
        //    mitad y devuelve Cancelado — sin huérfanos). El candado vive
        //    solo lo que tarda clonar la cancelación vigente.
        let cancelacion = {
            let guardia = estado
                .cancelacion
                .lock()
                .unwrap_or_else(|envenenado| envenenado.into_inner());
            guardia.clone()
        };
        cancelacion.store(true, Ordering::Relaxed);
        // 2. Esperar al hilo: ya sea porque terminó por la cancelación o
        //    porque guardó su manejable, aquí no sigue vivo ninguno. El
        //    candado vive solo lo que tarda sacar el JoinHandle (bloque
        //    explícito): nunca se sostiene mientras se une al hilo.
        let hilo = {
            let mut guardia = estado
                .hilo
                .lock()
                .unwrap_or_else(|envenenado| envenenado.into_inner());
            guardia.take()
        };
        if let Some(hilo) = hilo {
            let _ = hilo.join();
        }
        // 2½. Tumbar el disparador automático del sync (PC-F-E.4) — aquí SÍ
        //     con espera: detener() activa la cancelación cooperativa y une
        //     el hilo (una corrida en vuelo termina con sus propios topes,
        //     que la transacción por lote hace atómica — sin nada a medias).
        let disparador = {
            let mut guardia = estado
                .disparador
                .lock()
                .unwrap_or_else(|envenenado| envenenado.into_inner());
            guardia.take()
        };
        if let Some(disparador) = disparador {
            disparador.detener();
        }
        // 3. Apagado limpio del runtime listo: cerrar la tubería de stdin es
        //    la señal (EOF → código 0 del contrato B.4); solo si el tope
        //    vence, el motor recurre al kill. El candado solo envuelve el
        //    take — detener corre fuera de él.
        let manejable = {
            let mut guardia = estado
                .manejable
                .lock()
                .unwrap_or_else(|envenenado| envenenado.into_inner());
            guardia.take()
        };
        if let Some(manejable) = manejable {
            let cierre = manejable.detener();
            eprintln!(
                "· cáscara: runtime detenido al cerrar (código {}, forma {:?})",
                cierre
                    .codigo
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "sin reportar".to_string()),
                cierre.forma
            );
        }
        // 4. El clúster embebido (PC-F-F.1): la sesión que lo aseguró lo baja
        //    — DESPUÉS del runtime (primero muere quien usa la base), con la
        //    parada limpia del gobierno (checkpoint fast). La disciplina de
        //    C.2 («sin huérfanos tras el cierre») aplicada al clúster del
        //    producto: cerrar la app no deja un postgres.exe residente.
        let cluster = {
            let mut guardia = estado
                .cluster
                .lock()
                .unwrap_or_else(|envenenado| envenenado.into_inner());
            guardia.take()
        };
        if let Some((raiz, datos)) = cluster {
            detener_cluster_embebido(&raiz, &datos);
        }
    });
}
