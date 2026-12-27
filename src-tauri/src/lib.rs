// =============================================================================
// CÁSCARA TAURI 2 DE CONSTRUCHUB SUITE PC — librería de la cáscara (PC-F-C.1/C.2/C.3)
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
// =============================================================================

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::thread::JoinHandle;

use construchub_orquestacion::{
    arrancar, cancelacion_nueva, Cancelacion, Configuracion, Manejable,
};
use tauri::menu::{Menu, MenuItem};
use tauri::{AppHandle, Manager, RunEvent, Url};

// Comandos IPC de las páginas locales (asistente de primer uso y
// territorios) — la superficie de perfiles y conmutación de PC-F-C.3.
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
fn resolver_raiz() -> Option<PathBuf> {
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

/// ¿La carpeta tiene la forma del repo (pin + sidecar del contrato)?
fn raiz_es_de_repo(carpeta: &Path) -> bool {
    carpeta.join("suite.pin.json").is_file()
        && carpeta.join("sidecar").join("sidecar.mjs").is_file()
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
/// primer uso — la primera pantalla que ve quien instala la app.
fn lanzar_con_perfil_activo(manejador: &AppHandle) {
    // El directorio de configuración del usuario (mismo que el sidecar resuelve
    // para los secretos — perfiles.json vive junto a secretos.json, ADR-0003).
    let dir_config = match construchub_orquestacion::perfiles::directorio_config() {
        Ok(dir) => dir,
        Err(fallo) => {
            eprintln!("✗ perfiles: {fallo}");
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
            // Registro dañado: el diagnóstico íntegro en el registro de la
            // cáscara (la página de error con su arreglo llega en PC-F-C.4).
            eprintln!("✗ perfiles: {fallo}");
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
    let hilo = lanzar_arranque(manejador.clone(), cancelacion, pg_url, dir_config);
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
/// ventana: al quedar listo navega la WebView a la URL del contrato; al
/// fallar deja el diagnóstico en el registro de la cáscara (la página de
/// error es C.4; la página de arranque queda como superficie interina).
///
/// La URL de la base llega del perfil ACTIVO (PC-F-C.3) y el directorio de
/// configuración es el mismo de perfiles.json — así el sidecar genera sus
/// secretos de sesión JUNTO al registro de perfiles del usuario.
fn lanzar_arranque(
    manejador: AppHandle,
    cancelacion: Cancelacion,
    pg_url: String,
    dir_config: PathBuf,
) -> JoinHandle<()> {
    std::thread::spawn(move || {
        // Configuración de PRODUCTO: secuencia completa con el sidecar del
        // repositorio — sin puertas de prueba (esas viven en las pruebas).
        let Some(raiz) = resolver_raiz() else {
            eprintln!(
                "✗ orquestación: no se halló la raíz del repo (suite.pin.json + sidecar/) — \
                 exportar CONSTRUHUB_RAIZ con la carpeta del repositorio"
            );
            return;
        };
        let mut configuracion = Configuracion::nueva(&raiz, &pg_url);
        configuracion.config_dir = Some(dir_config);
        match arrancar(&configuracion, &cancelacion) {
            Ok(manejable) => {
                // El contrato cumplido: la suite YA sirve en esta URL (el
                // sidecar solo emite SIDECAR_LISTO tras su guarda de salud).
                let url = manejable.url().to_string();
                if let Some(ventana) = manejador.get_webview_window("principal") {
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
            }
            Err(fallo) => {
                // Diagnóstico íntegro en el registro de la cáscara (la página
                // de estado/diagnóstico llega con PC-F-C.4).
                eprintln!("✗ orquestación: {fallo}");
            }
        }
    })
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
pub fn run() {
    let aplicacion = tauri::Builder::default()
        // Los comandos IPC de las páginas locales (asistente y territorios):
        // perfiles_listar / perfiles_alta / perfiles_activar /
        // runtime_conmutar / runtime_url (PC-F-C.3).
        .invoke_handler(tauri::generate_handler![
            comandos::perfiles_listar,
            comandos::perfiles_alta,
            comandos::perfiles_activar,
            comandos::runtime_conmutar,
            comandos::runtime_url,
        ])
        .setup(|app| {
            // Estado del arranque ANTES de la conmutación inicial: sus hilos
            // guardan aquí su resultado y el cierre de la ventana lo consume.
            app.manage(EstadoArranque {
                cancelacion: Mutex::new(cancelacion_nueva()),
                hilo: Mutex::new(None),
                manejable: Mutex::new(None),
                origen_local: Mutex::new(None),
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

            // MENÚ TERRITORIAL (PC-F-C.3): «Territorios…» abre la página de
            // perfiles (alta/activación/conmutación) desde cualquier punto —
            // incluso con la suite servida; «Volver a la suite» regresa al
            // runtime vivo (o lo avisa si no lo hay). Menú nativo y no un
            // botón dentro de la suite: la suite NO se toca (ADR-0004) — el
            // pegamento vive en la cáscara.
            let item_territorios =
                MenuItem::with_id(app, "territorios", "Territorios…", true, None::<&str>)?;
            let item_suite =
                MenuItem::with_id(app, "volver-suite", "Volver a la suite", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&item_territorios, &item_suite])?;
            ventana.set_menu(menu)?;
            // El despacho del menú: la cáscara entera habla español (directriz
            // 1 — y el usuario final es personal técnico de la construcción).
            app.on_menu_event(|manejador, evento| match evento.id().0.as_str() {
                "territorios" => navegar_local(manejador, "/territorios/index.html"),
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
    });
}
