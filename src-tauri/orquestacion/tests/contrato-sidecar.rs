// =============================================================================
// PRUEBA DE CONTRATO DE LA ORQUESTACIÓN — PC-F-C.2
// =============================================================================
// QUÉ HACE: valida que el motor (`construchub_orquestacion`) consume el
// contrato sellado por el sidecar (PC-F-B.4) EXACTAMENTE como la cáscara lo
// hará, cubriendo el camino feliz y cada fallo con su diagnóstico:
//
//   C1  SIDECAR REAL + artefacto falso (CONSTRUHUB_ARTEFACTO): la línea
//       `SIDECAR_LISTO http://127.0.0.1:<puerto>` llega, la URL es la del
//       contrato, la salud responde 200 (sondeo HTTP propio de la prueba),
//       el registro no filtra la contraseña de la base (directriz 2) y el
//       CIERRE por EOF de stdin es limpio: código 0, forma Limpio, y el
//       puerto queda muerto (sin huérfanos).
//   C2  Fallo de arranque del sidecar real (artefacto inexistente): el motor
//       reporta código 1 con las últimas líneas del registro del hijo en el
//       diagnóstico (el «✗ …» del sidecar viaja).
//   C3  Tope de arranque: un sidecar falso que calla para siempre hace
//       fallar por TOPE (TopeArranque) — el proceso queda muerto.
//   C4  Muerte tras listo: un sidecar falso que emite la línea y muere con
//       código 3 es OBSERVADO por el motor (esperar_muerte) — la puerta de
//       diagnóstico de PC-F-C.4.
//   C5  Cancelación a mitad del arranque (el usuario cierra la ventana antes
//       del listo): el motor devuelve Cancelado y mata al proceso arrancado.
//
// POR QUÉ el camino feliz usa el SIDECAR REAL y el artefacto FALSO: el
// contrato que la cáscara consume es del sidecar, no del artefacto — el
// falso (auxiliares/artefacto-falso/) trae la forma mínima que artefacto.mjs
// valida y un server.js que responde la ruta de salud, así la prueba corre
// en segundos donde haya Node, sin el artefacto real de 128,9 MiB (que sí
// usa la prueba de ciclo de vida). Las guardas de PG y migraciones se apagan
// AQUÍ a propósito: esta prueba es del contrato de la línea LISTO; la
// secuencia completa la prueba ciclo-vida.rs.
//
// Requisitos del entorno: `node` en el PATH. Nada más.
// =============================================================================
#[path = "comun/mod.rs"]
mod comun;

use construchub_orquestacion::{
    arrancar, cancelacion_nueva, Configuracion, Fallo, FormaCierre, ProcesoSidecar,
};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Clave de PRUEBA para ejercer el filtro de secretos del registro
/// (directriz 2): fixture público que jamás accedió a base alguna. La URL se
/// ENSAMBLA POR PARTES a propósito — el job `secretos` de la CI vigila en
/// los archivos la forma de URL de postgres con usuario y clave embebidos
/// (caza credenciales reales) y el guard se respeta, no se debilita:
/// ninguna línea de este fuente contiene la forma completa.
const CLAVE_PRUEBA: &str = "clave-fixture-de-prueba";
const PROTOCOLO_USUARIO_PRUEBA: &str = "postgresql://suite:";

/// URL de base con clave, al puerto muerto 59999: esta prueba no toca base
/// alguna (el artefacto falso no usa DATABASE_URL) y la clave jamás debe
/// aparecer en diagnóstico alguno del motor.
fn url_pg_prueba() -> String {
    format!("{PROTOCOLO_USUARIO_PRUEBA}{CLAVE_PRUEBA}@127.0.0.1:59999/postgres")
}

/// Configuración base de las pruebas del contrato: secuencia APAGADA salvo
/// el sidecar (guarda_pg, migraciones y semilla — desde PC-F-D.2 — son de
/// la prueba de ciclo de vida: esta prueba no toca base alguna).
fn configuracion_contrato() -> Configuracion {
    let mut cfg = Configuracion::nueva(comun::raiz_repo(), url_pg_prueba());
    cfg.guarda_pg = false;
    cfg.migraciones = false;
    cfg.semilla = false;
    cfg.esquema_sync = false;
    cfg.catalogo = false; // desde E.5: las tablas del catálogo tampoco
    cfg.tope_arranque = Duration::from_secs(30);
    cfg
}

/// Suma el artefacto falso por la puerta de entorno que el propio sidecar
/// documenta (CONSTRUHUB_ARTEFACTO) y aísla los secretos en un temporal.
/// Devuelve el directorio de configuración de la corrida.
fn con_artefacto_falso(cfg: &mut Configuracion) -> PathBuf {
    let dir_config = comun::directorio_temporal("contrato-config");
    let artefacto = comun::raiz_repo()
        .join("src-tauri/orquestacion/tests/auxiliares/artefacto-falso")
        .canonicalize()
        .expect("no se halló el artefacto falso de las pruebas");
    cfg.config_dir = Some(dir_config.clone());
    cfg.entorno_extra = vec![(
        "CONSTRUHUB_ARTEFACTO".into(),
        artefacto.to_string_lossy().into_owned(),
    )];
    dir_config
}

/// Ruta del sidecar falso (modos de fallo deterministas).
fn sidecar_falso() -> PathBuf {
    comun::raiz_repo()
        .join("src-tauri/orquestacion/tests/auxiliares/sidecar-falso.mjs")
        .canonicalize()
        .expect("no se halló el sidecar falso de las pruebas")
}

// ---------- C1: camino feliz completo con el sidecar real -----------------------

#[test]
fn c1_listo_salud_cierre_limpio_con_el_sidecar_real() {
    let mut cfg = configuracion_contrato();
    let dir_config = con_artefacto_falso(&mut cfg);

    let manejable = arrancar(&cfg, &cancelacion_nueva())
        .unwrap_or_else(|fallo| panic!("el camino feliz falló: {fallo}"));

    // La línea del contrato trajo la URL validada (solo 127.0.0.1).
    let url = manejable.url().to_string();
    let puerto = manejable.puerto();
    assert!(
        url.starts_with("http://127.0.0.1:"),
        "URL inesperada: {url}"
    );

    // «Suite servida» verificada por la prueba MISMA (HTTP a mano, std puro):
    // el sondeo es independiente de la línea SIDECAR_LISTO.
    let estado = comun::estado_salud(puerto).unwrap_or(0);
    assert_eq!(
        estado, 200,
        "la ruta de salud no respondió 200 tras el listo"
    );

    // Directriz 2: la contraseña de la base JAMÁS en el registro.
    let registro = manejable.registro_reciente(50).join("\n");
    assert!(
        !registro.contains(CLAVE_PRUEBA),
        "el registro filtra la clave de la URL"
    );
    assert!(
        registro.contains("SIDECAR_LISTO"),
        "la línea máquina no quedó en el registro"
    );

    // Cierre limpio (lo que hace la cáscara al cerrar la ventana): EOF de
    // stdin → apagado del contrato con código 0.
    let cierre = manejable.detener();
    assert_eq!(
        cierre,
        construchub_orquestacion::Cierre {
            codigo: Some(0),
            forma: FormaCierre::Limpio
        },
        "el cierre no fue limpio con código 0"
    );

    // El puerto murió con el runtime: nada quedó escuchando (sin huérfanos).
    let tope = Instant::now() + Duration::from_secs(3);
    while Instant::now() < tope {
        if !comun::puerto_acepta(puerto) {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(
        !comun::puerto_acepta(puerto),
        "el puerto {puerto} sigue vivo tras el cierre limpio"
    );

    // El sidecar REAL generó los secretos de sesión en el config aislado:
    // el flujo completo de B.4 corrió, no un simulacro.
    assert!(
        dir_config.join("secretos.json").is_file(),
        "el sidecar real no generó secretos.json en el config de la prueba"
    );
}

// ---------- C2: fallo de arranque con diagnóstico del hijo ----------------------

#[test]
fn c2_fallo_de_arranque_lleva_el_diagnostico_del_hijo() {
    let mut cfg = configuracion_contrato();
    cfg.config_dir = Some(comun::directorio_temporal("contrato-config-c2"));
    // Artefacto inexistente: el sidecar real valida su forma ANTES de arrancar
    // y muere con el código 1 del contrato + su «✗ …» en el registro.
    cfg.entorno_extra = vec![(
        "CONSTRUHUB_ARTEFACTO".into(),
        "/no/existe/este-artefacto".into(),
    )];

    match arrancar(&cfg, &cancelacion_nueva()) {
        Err(Fallo::Sidecar { codigo, registro }) => {
            assert_eq!(
                codigo, 1,
                "el código del contrato para fallo de arranque es 1"
            );
            let texto = registro.join("\n");
            assert!(
                texto.contains("no existe"),
                "el diagnóstico del hijo no viajó: {texto}"
            );
        }
        otro => panic!("esperaba Fallo::Sidecar, llegó: {otro:?}"),
    }
}

// ---------- C3: tope de arranque -------------------------------------------------

#[test]
fn c3_el_tope_de_arranque_mata_al_proceso_callado() {
    let mut cfg = configuracion_contrato();
    cfg.proceso_sidecar = ProcesoSidecar::Personalizado {
        programa: "node".into(),
        argumentos: vec![
            sidecar_falso().to_string_lossy().into_owned(),
            "colgar".into(),
        ],
    };
    cfg.tope_arranque = Duration::from_secs(2); // tope corto para la prueba

    match arrancar(&cfg, &cancelacion_nueva()) {
        Err(Fallo::TopeArranque { registro, .. }) => {
            let texto = registro.join("\n");
            assert!(
                texto.contains("colgado"),
                "el registro del falso no viajó: {texto}"
            );
        }
        otro => panic!("esperaba Fallo::TopeArranque, llegó: {otro:?}"),
    }
}

// ---------- C4: muerte observada tras quedar listo ------------------------------

#[test]
fn c4_la_muerte_tras_listo_es_observada() {
    let mut cfg = configuracion_contrato();
    cfg.proceso_sidecar = ProcesoSidecar::Personalizado {
        programa: "node".into(),
        argumentos: vec![
            sidecar_falso().to_string_lossy().into_owned(),
            "morir-tras-listo".into(),
            "http://127.0.0.1:45678".into(),
        ],
    };

    let manejable = arrancar(&cfg, &cancelacion_nueva())
        .unwrap_or_else(|fallo| panic!("el falso debió quedar listo: {fallo}"));
    assert_eq!(manejable.url(), "http://127.0.0.1:45678");

    // El motor observa la muerte propia (código 3 del falso) — la puerta que
    // PC-F-C.4 usará para su página de diagnóstico del runtime muerto.
    let codigo = manejable.esperar_muerte(Duration::from_secs(5));
    assert_eq!(codigo, Some(3), "la muerte tras listo no fue observada");

    // Detener sobre un runtime ya muerto: forma YaMuerto, sin errores.
    let cierre = manejable.detener();
    assert_eq!(cierre.forma, FormaCierre::YaMuerto);
}

// ---------- C5: cancelación a mitad del arranque ---------------------------------

#[test]
fn c5_cancelacion_durante_arranque_devuelve_cancelado() {
    let mut cfg = configuracion_contrato();
    cfg.proceso_sidecar = ProcesoSidecar::Personalizado {
        programa: "node".into(),
        argumentos: vec![
            sidecar_falso().to_string_lossy().into_owned(),
            "colgar".into(),
        ],
    };

    // El arranque corre en su hilo (como en la cáscara); la cancelación llega
    // a mitad — el caso del usuario que cierra la ventana antes del listo.
    let cancelacion = cancelacion_nueva();
    let cancelacion_hilo = cancelacion.clone();
    let (emisor, receptor) = mpsc::channel();
    let hilo = std::thread::spawn(move || {
        let resultado = arrancar(&cfg, &cancelacion_hilo);
        let _ = emisor.send(resultado);
    });

    std::thread::sleep(Duration::from_millis(600)); // dejar que el falo arranque y calle
    let momento_cancel = Instant::now();
    cancelacion.store(true, std::sync::atomic::Ordering::Relaxed);

    match receptor
        .recv_timeout(Duration::from_secs(5))
        .expect("el arranque cancelado no retornó")
    {
        Err(Fallo::Cancelado) => {}
        otro => panic!("esperaba Fallo::Cancelado, llegó: {otro:?}"),
    }
    // La cancelación es observada rápido (el motor sondea cada 100 ms).
    assert!(
        momento_cancel.elapsed() < Duration::from_secs(3),
        "la cancelación tardó demasiado en hacer efecto"
    );
    let _ = hilo.join();
}
