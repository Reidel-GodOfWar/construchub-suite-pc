// =============================================================================
// CÁSCARA TAURI 2 DE CONSTRUCHUB SUITE PC — librería de la cáscara (PC-F-C.1/C.2)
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
// puro, probable sin WebView); ESTE archivo es solo su pegamento con la
// ventana:
//   1. `setup` lanza la orquestación en un hilo propio (la ventana ya está
//      abierta mostrando la página de arranque — la superficie interina de
//      C.1 mientras el runtime se prepara).
//   2. Al llegar la línea `SIDECAR_LISTO <url>`, la WebView navega a esa
//      URL: la suite servida en local, intacta (ADR-0002). La CSP ya la
//      espera: `connect-src http://127.0.0.1:*` es la única salida de red.
//   3. Al cerrar la ventana (RunEvent::Exit): apagado limpio — se cancela
//      un arranque aún en curso y se cierra la tubería de stdin del sidecar
//      (código 0 del contrato B.4 extendido: el EOF ES la señal de apagado
//      en Windows, donde no hay señales POSIX).
// =============================================================================

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::thread::JoinHandle;

use construchub_orquestacion::{
    arrancar, cancelacion_nueva, Cancelacion, Configuracion, Manejable,
};
use tauri::{AppHandle, Manager, RunEvent};

// ---------- estado compartido del arranque -------------------------------------

/// Lo que el ciclo de vida comparte entre el hilo de arranque y el cierre de
/// la ventana: la orden de cancelación (para un arranque a mitad), el hilo
/// que lo ejecuta y el manejable del runtime una vez listo.
struct EstadoArranque {
    /// Cancelación observada por el motor en cada espera (cierre temprano).
    cancelacion: Cancelacion,
    /// Hilo del arranque (se une al salir: sin hilos vivos tras el cierre).
    hilo: Mutex<Option<JoinHandle<()>>>,
    /// El runtime listo (alguien tiene que tumbarlo al cerrar la ventana).
    manejable: Mutex<Option<Manejable>>,
}

// ---------- resolución de la configuración -------------------------------------

/// Resuelve la raíz del repositorio (donde viven suite.pin.json, sidecar/ y
/// dist/): variable `CONSTRUHUB_RAIZ` si está (desarrollo y pruebas) y, si
/// no, se sube desde el ejecutable y desde el directorio actual buscando la
/// marca `suite.pin.json` + `sidecar/sidecar.mjs`.
///
/// POR QUÉ sin rutas mágicas: el criterio de C.2 exige que el artefacto
/// llegue por `dist/plataforma-standalone-<sha12>` del pin y la base por
/// `--pg-url` — la raíz es la única coordenada que falta y se resuelve con
/// marcas visibles del propio repo. En el producto empaquetado (PC-F-F) los
/// recursos viajarán junto al binario y esta función encontrará las marcas
/// igual; hasta entonces, la app de desarrollo corre desde el repo.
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

/// La URL del PostgreSQL local por TCP. Puerta INTERINA de PC-F-C.2: hasta
/// que existan los perfiles territoriales (PC-F-C.3, que la guardará en
/// perfiles.json junto a los secretos) y el clúster embebido (PC-F-B.3, que
/// entrará por esta misma puerta), el escritorio de desarrollo la recibe del
/// entorno. Sin ella el diagnóstico es claro y la ventana queda en la página
/// de arranque (las páginas de error son PC-F-C.4).
fn resolver_pg_url() -> Option<String> {
    match std::env::var("CONSTRUHUB_PG_URL") {
        Ok(url) if !url.trim().is_empty() => Some(url),
        _ => None,
    }
}

// ---------- hilo de arranque ----------------------------------------------------

/// Lanza la orquestación en un hilo propio y conecta su resultado con la
/// ventana: al quedar listo navega la WebView a la URL del contrato; al
/// fallar deja el diagnóstico en el registro de la cáscara (la página de
/// error es C.4; la página de arranque queda como superficie interina).
fn lanzar_arranque(manejador: &AppHandle, estado: &tauri::State<'_, EstadoArranque>) {
    let cancelacion = estado.cancelacion.clone();
    let manejador = manejador.clone();
    let hilo = std::thread::spawn(move || {
        // Configuración de PRODUCTO: secuencia completa con el sidecar del
        // repositorio — sin puertas de prueba (esas viven en las pruebas).
        let Some(raiz) = resolver_raiz() else {
            eprintln!(
                "✗ orquestación: no se halló la raíz del repo (suite.pin.json + sidecar/) — \
                 exportar CONSTRUHUB_RAIZ con la carpeta del repositorio"
            );
            return;
        };
        let Some(pg_url) = resolver_pg_url() else {
            eprintln!(
                "✗ orquestación: falta CONSTRUHUB_PG_URL (URL del PostgreSQL local por TCP, sin \
                 «neon.tech»). Puerta interina de PC-F-C.2: los perfiles territoriales (PC-F-C.3) \
                 y el clúster embebido (PC-F-B.3) llegarán por aquí."
            );
            return;
        };
        let configuracion = Configuracion::nueva(&raiz, &pg_url);
        match arrancar(&configuracion, &cancelacion) {
            Ok(manejable) => {
                // El contrato cumplido: la suite YA sirve en esta URL (el
                // sidecar solo emite SIDECAR_LISTO tras su guarda de salud).
                let url = manejable.url().to_string();
                if let Some(ventana) = manejador.get_webview_window("principal") {
                    // Los dos errores posibles (URL malformada — ya validada por
                    // el motor — y fallo de navegación) se aplanan a String para
                    // un solo diagnóstico en español del intento completo.
                    let resultado = tauri::Url::parse(&url)
                        .map_err(|fallo| fallo.to_string())
                        .and_then(|destino| {
                            ventana.navigate(destino).map_err(|fallo| fallo.to_string())
                        });
                    match resultado {
                        Ok(()) => eprintln!("· cáscara: WebView apuntada a la suite local ({url})"),
                        Err(fallo) => eprintln!(
                            "✗ cáscara: no se pudo apuntar la WebView a {url} ({fallo}) — el \n                             runtime sigue vivo; cerrar la ventana lo apaga limpio"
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
                    *estado.manejable.lock().unwrap_or_else(|e| e.into_inner()) = Some(manejable);
                }
            }
            Err(fallo) => {
                // Diagnóstico íntegro en el registro de la cáscara (la página
                // de estado/diagnóstico llega con PC-F-C.4).
                eprintln!("✗ orquestación: {fallo}");
            }
        }
    });
    *estado.hilo.lock().unwrap_or_else(|e| e.into_inner()) = Some(hilo);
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
        .setup(|app| {
            // Estado del arranque ANTES del hilo: el hilo guarda aquí su
            // resultado y el cierre de la ventana lo consume.
            let cancelacion = cancelacion_nueva();
            app.manage(EstadoArranque {
                cancelacion,
                hilo: Mutex::new(None),
                manejable: Mutex::new(None),
            });
            lanzar_arranque(app.handle(), &app.state::<EstadoArranque>());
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
        // 1. Cancelar un arranque aún en curso (el motor mata al sidecar a
        //    mitad y devuelve Cancelado — sin huérfanos).
        manejador
            .state::<EstadoArranque>()
            .cancelacion
            .store(true, Ordering::Relaxed);
        // 2. Esperar al hilo: ya sea porque terminó por la cancelación o
        //    porque guardó su manejable, aquí no sigue vivo ninguno. El
        //    candado vive solo lo que tarda sacar el JoinHandle (bloque
        //    explícito): nunca se sostiene mientras se une al hilo.
        let hilo = {
            let estado = manejador.state::<EstadoArranque>();
            let mut guardia = estado.hilo.lock().unwrap_or_else(|e| e.into_inner());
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
            let estado = manejador.state::<EstadoArranque>();
            let mut guardia = estado.manejable.lock().unwrap_or_else(|e| e.into_inner());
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
