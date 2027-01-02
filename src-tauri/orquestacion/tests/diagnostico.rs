// =============================================================================
// PRUEBA DEL CRITERIO PC-F-C.4 — CADA FALLO INYECTADO MUESTRA SU PÁGINA
// =============================================================================
// QUÉ HACE: el criterio de aceptación de la sección, fallo por fallo:
//
//   D1  ARRANQUE FALLIDO: el sidecar real muere antes de la línea LISTO
//       (artefacto inexistente) → el mapeo del motor dice la página
//       «fallo-arranque» y esa página EXISTE en el árbol real de assets.
//   D2  PG CAÍDO: la guarda de PostgreSQL agota su tope contra un puerto
//       MUERTO → página «fallo-base» (la guía de la base de datos), con la
//       URL enmudecida y el tope en el diagnóstico.
//   D3  PERFILES DAÑADOS: un perfiles.json corrupto → página
//       «fallo-perfiles», con la RUTA del archivo en el diagnóstico.
//   D4  RUNTIME MUERTO TRAS LISTO: el sidecar falso emite la línea del
//       contrato y muere solo (código 3) → `esperar_muerte` (la puerta que
//       C.2 dejó para C.4) lo observa → página «fallo-muerte» con el código
//       y el registro reciente del runtime.
//   D5  LAS PÁGINAS EXISTEN: las cuatro páginas del mapeo y sus recursos
//       compartidos (comun/fallo.css, comun/fallo.js, arranque.js) viven en
//       el árbol real — una página que no existe no se muestra.
//
// POR QUÉ así: el mapeo «fallo → página» vive en el MOTOR como lógica pura
// (orquestacion/src/diagnostico.rs) y la cáscara solo navega al camino que
// ese mapeo devuelve — la parte frágil (decidir) se prueba AQUÍ sin las
// librerías WebView que Tauri 2 exige; la parte probada es exactamente lo
// que la cáscara ejecuta. Que la página EXISTA en el árbol de assets ata el
// mapeo con la realidad: mover una página sin actualizar el mapeo (o
// borrarla) revienta esta prueba, no la pantalla del usuario.
//
// POR QUÉ las URLs de las pruebas van SIN contraseña: el job `secretos` de
// la CI vela la FORMA de las URLs con credencial (usuario:clave@) — el
// puerto muerto no necesita clave alguna y el guard se respeta, no se
// debilita (lección de la sesión 8 aplicada desde el diseño).
//
// Requisitos del entorno: `node` en el PATH (D1 y D4); nada más — D2 usa
// un puerto muerto y D3, archivos temporales.
// =============================================================================
#[path = "comun/mod.rs"]
mod comun;

use construchub_orquestacion::diagnostico::{
    diagnostico_de_fallo, diagnostico_de_muerte, diagnostico_de_perfiles, pagina_de_fallo,
    pagina_de_perfiles, PaginaEstado,
};
use construchub_orquestacion::perfiles;
use construchub_orquestacion::{
    arrancar, cancelacion_nueva, Configuracion, Fallo, FormaCierre, ProcesoSidecar,
};
use std::time::Duration;

/// URL de base SIN contraseña al puerto MUERTO 59999 (la forma que no caza
/// el job `secretos` — sin credencial no hay nada que filtrar): D1/D2/D4 no
/// tocan base alguna.
const URL_PG_MUERTO: &str = "postgresql://suite@127.0.0.1:59999/postgres";

/// ¿La página existe en el árbol REAL de assets de la cáscara? El camino
/// llega del propio mapeo del motor (no de un literal repetido aquí): si
/// alguien mueve la página sin actualizar el mapeo — o al revés — esta
/// prueba lo caza.
fn pagina_existe(pagina: PaginaEstado) -> bool {
    comun::raiz_repo()
        .join("src-tauri/paginas")
        .join(pagina.camino().trim_start_matches('/'))
        .is_file()
}

/// Ruta del sidecar falso (modos de fallo deterministas — C.2).
fn sidecar_falso() -> String {
    comun::raiz_repo()
        .join("src-tauri/orquestacion/tests/auxiliares/sidecar-falso.mjs")
        .canonicalize()
        .expect("no se halló el sidecar falso de las pruebas")
        .to_string_lossy()
        .into_owned()
}

// ---------- D1: arranque fallido → página «fallo-arranque» -----------------------

#[test]
fn d1_fallo_de_arranque_muestra_la_pagina_de_arranque() {
    let mut cfg = Configuracion::nueva(comun::raiz_repo(), URL_PG_MUERTO);
    cfg.guarda_pg = false; // esta prueba es del fallo del ARRANQUE, no de la base
    cfg.migraciones = false;
    cfg.semilla = false; // desde PC-F-D.2: sin base no hay nada que sembrar
    cfg.esquema_sync = false; // y desde E.3: nada que observar sin base
    cfg.catalogo = false; // y desde E.5: sin base no hay dónde instalar nada
    cfg.config_dir = Some(comun::directorio_temporal("diagnostico-config-d1"));
    // Artefacto inexistente: el sidecar real valida su forma ANTES de
    // arrancar y muere con el código 1 del contrato + su «✗ …» en el
    // registro — el inyector del fallo de arranque.
    cfg.entorno_extra = vec![(
        "CONSTRUHUB_ARTEFACTO".into(),
        "/no/existe/este-artefacto".into(),
    )];

    match arrancar(&cfg, &cancelacion_nueva()) {
        Err(fallo @ Fallo::Sidecar { .. }) => {
            let pagina = pagina_de_fallo(&fallo).expect("el fallo de arranque tiene página");
            assert_eq!(
                pagina,
                PaginaEstado::ArranqueFallido,
                "el fallo del sidecar antes del listo corresponde a la página general de arranque"
            );
            assert!(
                pagina_existe(pagina),
                "la página {} no existe en el árbol de assets de la cáscara",
                pagina.camino()
            );
            // El diagnóstico que la página pinta: detalle íntegro (con las
            // últimas líneas del registro del hijo, ya viajan en el Display)
            // y el territorio que arrancaba.
            let diagnostico = diagnostico_de_fallo(&fallo, Some("Isla de la Juventud"));
            assert_eq!(diagnostico.pagina, PaginaEstado::ArranqueFallido);
            assert!(
                diagnostico.detalle.contains("sidecar"),
                "falta el fallo del hijo: {}",
                diagnostico.detalle
            );
            assert_eq!(
                diagnostico.territorio.as_deref(),
                Some("Isla de la Juventud")
            );
        }
        otro => panic!("esperaba Fallo::Sidecar, llegó: {otro:?}"),
    }
}

// ---------- D2: PG caído → página «fallo-base» -----------------------------------

#[test]
fn d2_base_caida_muestra_la_pagina_de_base() {
    let mut cfg = Configuracion::nueva(comun::raiz_repo(), URL_PG_MUERTO);
    cfg.guarda_pg = true; // la guarda AGOTÁNDOSE contra el puerto muerto ES el fallo
    cfg.migraciones = false;
    cfg.tope_pg = Duration::from_secs(1); // tope corto: un puerto muerto no va a abrirse

    match arrancar(&cfg, &cancelacion_nueva()) {
        Err(fallo @ Fallo::PgInalcanzable { .. }) => {
            let pagina = pagina_de_fallo(&fallo).expect("la base caída tiene página");
            assert_eq!(
                pagina,
                PaginaEstado::BaseInalcanzable,
                "la base inalcanzable corresponde a SU página (guía de la base), no a la general"
            );
            assert!(
                pagina_existe(pagina),
                "la página {} no existe en el árbol de assets de la cáscara",
                pagina.camino()
            );
            // El diagnóstico que la página pinta: la URL enmudecida, el tope
            // agotado y el territorio cuya base no respondió.
            let diagnostico = diagnostico_de_fallo(&fallo, Some("Cayo Largo del Sur"));
            assert_eq!(diagnostico.pagina, PaginaEstado::BaseInalcanzable);
            assert!(
                diagnostico.detalle.contains("59999"),
                "falta la URL enmudecida de la base: {}",
                diagnostico.detalle
            );
            assert!(
                diagnostico.detalle.contains("no aceptó conexiones"),
                "falta el diagnóstico de la guarda: {}",
                diagnostico.detalle
            );
            assert_eq!(
                diagnostico.territorio.as_deref(),
                Some("Cayo Largo del Sur")
            );
        }
        otro => panic!("esperaba Fallo::PgInalcanzable, llegó: {otro:?}"),
    }
}

// ---------- D3: perfiles dañados → página «fallo-perfiles» ------------------------

#[test]
fn d3_perfiles_danados_muestra_la_pagina_de_perfiles() {
    // El inyector: un perfiles.json corrupto en un config temporal — la
    // MISMA forma del registro dañado que diagnosticaba C.3.
    let dir = comun::directorio_temporal("diagnostico-perfiles");
    std::fs::write(dir.join("perfiles.json"), "{ esto no es json válido ]")
        .expect("no se pudo sembrar el registro dañado");

    match perfiles::url_base_activa(&dir) {
        Err(fallo) => {
            let pagina = pagina_de_perfiles(&fallo);
            assert_eq!(
                pagina,
                PaginaEstado::PerfilesDanados,
                "todo FalloPerfiles lleva a su página"
            );
            assert!(
                pagina_existe(pagina),
                "la página {} no existe en el árbol de assets de la cáscara",
                pagina.camino()
            );
            // El diagnóstico que la página pinta: la RUTA del archivo y el
            // motivo del análisis — y SIN territorio (el registro dañado no
            // deja leerlo).
            let diagnostico = diagnostico_de_perfiles(&fallo);
            assert_eq!(diagnostico.pagina, PaginaEstado::PerfilesDanados);
            assert!(
                diagnostico.detalle.contains("perfiles.json"),
                "falta la ruta del registro en el diagnóstico: {}",
                diagnostico.detalle
            );
            assert!(
                diagnostico.territorio.is_none(),
                "un registro dañado no tiene territorio legible"
            );
        }
        Ok(inesperado) => panic!("esperaba el fallo del registro dañado, llegó: {inesperado:?}"),
    }
}

// ---------- D4: runtime muerto tras listo → página «fallo-muerte» -----------------

#[test]
fn d4_muerte_tras_listo_muestra_la_pagina_de_muerte() {
    let mut cfg = Configuracion::nueva(comun::raiz_repo(), URL_PG_MUERTO);
    cfg.guarda_pg = false;
    cfg.migraciones = false;
    cfg.semilla = false; // desde PC-F-D.2: sin base no hay nada que sembrar
    cfg.esquema_sync = false; // y desde E.3: nada que observar sin base
    cfg.catalogo = false; // y desde E.5: sin base no hay dónde instalar nada
    cfg.proceso_sidecar = ProcesoSidecar::Personalizado {
        programa: "node".into(),
        argumentos: vec![
            sidecar_falso(),
            "morir-tras-listo".into(),
            "http://127.0.0.1:45678".into(),
        ],
    };

    // El runtime queda listo (la suite «servida») y muere solo a los 200 ms
    // con código 3 — el inyector de la muerte tras listo.
    let manejable = arrancar(&cfg, &cancelacion_nueva())
        .unwrap_or_else(|fallo| panic!("el sidecar falso debió quedar listo: {fallo}"));
    assert_eq!(manejable.url(), "http://127.0.0.1:45678");

    // La puerta que C.2 dejó para C.4: la muerte tras listo ES observada.
    let codigo = manejable.esperar_muerte(Duration::from_secs(5));
    assert_eq!(codigo, Some(3), "la muerte tras listo no fue observada");

    // Con la muerte confirmada, el diagnóstico que arma el vigía de la
    // cáscara (código + registro reciente + territorio) y SU página.
    let registro = manejable.registro_reciente(40);
    assert!(
        !registro.is_empty(),
        "el registro en anillo del runtime no trajo sus últimas líneas"
    );
    let diagnostico = diagnostico_de_muerte(codigo, registro, Some("Isla de la Juventud"));
    assert_eq!(diagnostico.pagina, PaginaEstado::RuntimeMuerto);
    assert!(
        pagina_existe(PaginaEstado::RuntimeMuerto),
        "la página {} no existe en el árbol de assets de la cáscara",
        PaginaEstado::RuntimeMuerto.camino()
    );
    assert_eq!(diagnostico.codigo, Some(3));
    assert!(
        diagnostico.detalle.contains("murió solo"),
        "falta la muerte en el diagnóstico: {}",
        diagnostico.detalle
    );
    assert!(
        diagnostico
            .registro
            .iter()
            .any(|linea| linea.contains("SIDECAR_LISTO")),
        "las líneas del registro del falso no viajaron al diagnóstico"
    );
    assert_eq!(
        diagnostico.territorio.as_deref(),
        Some("Isla de la Juventud")
    );

    // Detener sobre un runtime ya muerto sigue siendo limpio (contrato C.2):
    let cierre = manejable.detener();
    assert_eq!(
        cierre.forma,
        FormaCierre::YaMuerto,
        "detener sobre el muerto"
    );
}

// ---------- D5: las cuatro páginas y sus recursos compartidos existen -------------

#[test]
fn d5_las_paginas_y_sus_recursos_compartidos_existen() {
    // Las cuatro del mapeo: una por clase de fallo (el criterio es literal).
    for pagina in [
        PaginaEstado::ArranqueFallido,
        PaginaEstado::BaseInalcanzable,
        PaginaEstado::PerfilesDanados,
        PaginaEstado::RuntimeMuerto,
    ] {
        assert!(
            pagina_existe(pagina),
            "la página {} no existe en el árbol de assets de la cáscara",
            pagina.camino()
        );
    }
    // Los recursos COMPARTIDOS de las cuatro (css + js en comun/): sin ellos
    // las páginas existen pero no pintan — la misma rotura que si faltara
    // la página, descubierta aquí y no en la pantalla del usuario.
    let paginas = comun::raiz_repo().join("src-tauri/paginas");
    for recurso in ["comun/fallo.css", "comun/fallo.js", "arranque/arranque.js"] {
        assert!(
            paginas.join(recurso).is_file(),
            "falta el recurso compartido de las páginas de estado: {recurso}"
        );
    }
}
