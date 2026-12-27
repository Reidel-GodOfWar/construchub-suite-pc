// =============================================================================
// PRUEBA DEL CRITERIO PC-F-C.5 — EL CHANGELOG DEL REPO SE MUESTRA EN LA APP
// =============================================================================
// QUÉ HACE: el criterio de aceptación de la sección, eslabón a eslabón de
// la cadena que hace que «se muestre»:
//
//   N1  EL BINARIO LLEVA EL CHANGELOG: el texto incrustado por include_str!
//       (motor) es BYTE A BYTE el CHANGELOG.md del árbol del repo — la
//       decisión de empaquetado de la sección, atestiguada: si la ruta del
//       include cambia, la COMPILACIÓN revienta antes que esta prueba.
//   N2  EL CHANGELOG ES PINTABLE: por la puerta pública del motor
//       (novedades()) el historial del repo llega como versiones con
//       secciones y entradas — «Sin publicar» primero, la 0.1.0 con su
//       fecha: el DATO que el comando IPC sirve a la página.
//   N3  LA PÁGINA EXISTE: paginas/novedades/ con sus tres piezas
//       (index.html + novedades.css + novedades.js) y el logo del arranque
//       que referencian — una página que no existe no se muestra (patrón
//       D5 de la sesión 9).
//   N4  EL MENÚ ENLAZA LA PÁGINA: el menú nativo de la cáscara lleva
//       «Novedades…» (junto a «Territorios…») y su despacho navega al
//       camino de la página — la superficie de entrada que pide el plan.
//   N5  EL COMANDO ESTÁ REGISTRADO: comandos.rs define novedades_leer
//       (con la guarda de origen local, como todos) y la cáscara lo
//       registra en el invoke_handler — el puente que la página invoca.
//
// POR QUÉ así: «mostrar el CHANGELOG dentro de la app» es una CADENA
// (binario → motor → comando → página → menú) y cada eslabón que falde se
// descubre aquí, no en la pantalla del usuario. Las verificaciones de
// FUENTE (N4/N5) leen el texto real de la cáscara del árbol: son el mismo
// atado barato de D5 — el camino vivo está en el fuente que compila, y si
// alguien lo quita, esta prueba lo caza.
//
// Requisitos del entorno: NINGUNO — solo archivos del repo (ni Node, ni
// PG, ni artefacto): corre donde haya Rust.
// =============================================================================
#[path = "comun/mod.rs"]
mod comun;

use construchub_orquestacion::novedades;

// ---------- N1: el binario lleva el CHANGELOG del repo --------------------------

#[test]
fn n1_el_binario_lleva_el_changelog_del_repo() {
    let del_arbol = std::fs::read_to_string(comun::raiz_repo().join("CHANGELOG.md"))
        .expect("no se pudo leer el CHANGELOG.md del árbol del repo");
    assert_eq!(
        novedades::CHANGELOG,
        del_arbol,
        "el texto incrustado en el binario (include_str!) debe ser BYTE A BYTE el \
         CHANGELOG.md del repo — una sola fuente de la verdad"
    );
}

// ---------- N2: el CHANGELOG del repo es pintable ---------------------------------

#[test]
fn n2_el_changelog_del_repo_es_pintable() {
    let versiones = novedades::novedades();
    // La puerta pública del motor: el MISMO dato que el comando IPC sirve
    // a la página (comandos.rs solo traduce tipos, no contenido).
    assert!(
        !versiones.is_empty(),
        "el CHANGELOG del repo no puede analizarse a cero versiones"
    );

    let primera = &versiones[0];
    assert_eq!(
        primera.version, "Sin publicar",
        "la convención del repo: lo no publicado abre el historial"
    );
    assert!(
        !primera.secciones.is_empty()
            && primera
                .secciones
                .iter()
                .any(|seccion| !seccion.entradas.is_empty()),
        "«Sin publicar» debe traer novedades pintables (directriz 5: cada cambio \
         entra al CHANGELOG)"
    );

    let publicada = versiones
        .iter()
        .find(|version| version.version == "0.1.0")
        .expect("la 0.1.0 publicada vive en el CHANGELOG del repo");
    assert_eq!(
        publicada.fecha.as_deref(),
        Some("2026-12-24"),
        "la fecha del encabezado de la 0.1.0 se analiza y viaja a la vista"
    );
}

// ---------- N3: la página «Novedades» existe en los assets -----------------------

/// ¿La pieza existe en el árbol REAL de assets de la cáscara?
fn existe_en_paginas(camino: &str) -> bool {
    comun::raiz_repo()
        .join("src-tauri/paginas")
        .join(camino)
        .is_file()
}

#[test]
fn n3_la_pagina_de_novedades_y_sus_recursos_existen() {
    // Las tres piezas de la página (mismo canon carpeta/index.html de las
    // hermanas) y el logo del arranque que el HTML referencia.
    for pieza in [
        "novedades/index.html",
        "novedades/novedades.css",
        "novedades/novedades.js",
        "arranque/logo.svg",
    ] {
        assert!(
            existe_en_paginas(pieza),
            "falta la pieza {pieza} del árbol de assets — una página que no \
             existe no se muestra"
        );
    }
    // Y la página invoca exactamente el comando del IPC de la sección.
    let fuente = std::fs::read_to_string(
        comun::raiz_repo().join("src-tauri/paginas/novedades/novedades.js"),
    )
    .expect("no se pudo leer novedades.js");
    assert!(
        fuente.contains("novedades_leer"),
        "la página debe invocar novedades_leer — sin comando no hay historial"
    );
}

// ---------- N4: el menú de la cáscara enlaza la página ---------------------------

#[test]
fn n4_el_menu_de_la_cascara_enlaza_la_pagina() {
    let fuente = std::fs::read_to_string(comun::raiz_repo().join("src-tauri/src/lib.rs"))
        .expect("no se pudo leer la cáscara (lib.rs)");
    // El ítem «Novedades…» junto a «Territorios…» y SU camino en el despacho
    // del menú — la superficie de entrada que exige el plan.
    assert!(
        fuente.contains("\"Novedades…\""),
        "el menú nativo debe llevar el ítem «Novedades…»"
    );
    assert!(
        fuente.contains("\"novedades\" => navegar_local(manejador, \"/novedades/index.html\")"),
        "el despacho del menú debe navegar a la página local de novedades"
    );
    assert!(
        fuente.contains("\"Territorios…\""),
        "«Novedades…» vive junto a «Territorios…» (la misma barra de menú)"
    );
}

// ---------- N5: el comando IPC está registrado ------------------------------------

#[test]
fn n5_el_comando_de_novedades_esta_registrado() {
    let comandos = std::fs::read_to_string(comun::raiz_repo().join("src-tauri/src/comandos.rs"))
        .expect("no se pudo leer comandos.rs");
    // La declaración con la guarda de origen local (el mismo mínimo
    // privilegio de todos los comandos de la cáscara).
    assert!(
        comandos.contains("pub fn novedades_leer"),
        "comandos.rs debe declarar novedades_leer (con la guarda pagina_local)"
    );

    let libreria = std::fs::read_to_string(comun::raiz_repo().join("src-tauri/src/lib.rs"))
        .expect("no se pudo leer lib.rs");
    // Y el registro en el invoke_handler — el puente que la página invoca.
    assert!(
        libreria.contains("comandos::novedades_leer,"),
        "lib.rs debe registrar comandos::novedades_leer en el invoke_handler"
    );
}
