// =============================================================================
// NOVEDADES — la vista «Novedades» de la cáscara sobre el CHANGELOG (PC-F-C.5)
// =============================================================================
// QUÉ HACE: convierte el `CHANGELOG.md` del repo (formato Keep-a-Changelog,
// directriz 5 de AGENTS.md) en DATO pintable por la página local de la
// cáscara: la lista de versiones — la más reciente primero, tal como está
// escrita en el archivo — y, dentro de cada versión, sus secciones
// («Agregado», «Cambiado», …) con las entradas ya despojadas de la
// decoración de Markdown (negritas, código, enlaces) para pintarse como
// texto plano.
//
// CÓMO LLEGA EL CHANGELOG AL BINARIO (la decisión de empaquetado de la
// sección): `include_str!` en COMPILACIÓN — el texto del CHANGELOG queda
// incrustado dentro del binario de la cáscara. Opciones descartadas:
//   - `frontendDist` (paginas/): exigiría una COPIA del archivo junto a los
//     assets — dos fuentes de la misma verdad, condenadas a derivar.
//   - `bundle.resources`: copia el archivo JUNTO al binario ya instalado,
//     pero solo existe empaquetado — en `cargo run` (el desarrollo diario)
//     habría que resolver rutas que no están ahí, y por plataforma.
// `include_str!` no tiene ninguna de esas dos fallas: UNA sola fuente (el
// `CHANGELOG.md` del repo), disponible idéntica en desarrollo y en el
// instalador, sin resolver ruta alguna a tiempo de ejecución. Y si el
// archivo se mueve o se renombra, la COMPILACIÓN revienta — no la pantalla
// del usuario (la misma lección de la prueba D5 de la sesión 9).
//
// POR QUÉ en el MOTOR y no en la cáscara: analizar Markdown es lógica de
// DATO pura, sin ventana alguna — la misma postura de `perfiles` (C.3) y
// `diagnostico` (C.4): aquí se prueba con `cargo test` donde haya Rust,
// sin las librerías WebView que Tauri 2 exige. La cáscara solo traduce el
// resultado a JSON por el comando IPC `novedades_leer`.
//
// POR QUÉ se despoja la decoración de Markdown: la página pinta texto
// PLANO bajo la CSP (sin parsear HTML del archivo — el CHANGELOG es un
// documento de repo, no contenido confiable para inyectar como markup);
// las negritas «**…**» y el código «`…`» son chrome de Git, no contenido
// que el usuario final deba ver crudo en pantalla.
//
// REFERENCIA DE FORMA (exigida por el plan): el patrón `changelog.ts` del
// módulo Control de Obra del ORIGINAL (consultado en solo-lectura al SHA
// del pin, ADR-0004) — lista de versiones con fecha y novedades, la más
// reciente primero. Nada se copia de su código: es un PATRÓN de
// presentación, reimplementado aquí en std puro para Keep-a-Changelog.
//
// CONVENCIONES DE LA SUITE que respeta:
//   - Directriz 1: comentarios en español explicando QUÉ, POR QUÉ y con qué
//     convención se alinea cada pieza.
//   - Directriz 5: cada cambio entra al CHANGELOG y «se enlaza desde la
//     app» — este módulo ES ese enlace, del lado del escritorio.
//   - Directriz 2 (por descarte): el CHANGELOG es un documento público del
//     repo — nada sensible puede vivir en él para que esta vista lo
//     muestre; el job `secretos` de la CI vela por eso.
// =============================================================================

// ---------- el CHANGELOG del repo, incrustado en el binario ---------------------

/// El `CHANGELOG.md` del repo tal cual, incrustado en el binario en tiempo de
/// compilación (`include_str!` — ver la decisión de empaquetado arriba): la
/// vista «Novedades» lo analiza a tiempo de ejecución SIN leer disco alguno.
/// La ruta es relativa a ESTE archivo: tres niveles arriba cae en la raíz del
/// repo, donde vive la única fuente de la verdad del historial.
pub const CHANGELOG: &str = include_str!("../../../CHANGELOG.md");

// ---------- el DATO que pinta la página -------------------------------------------

/// Una sección de una versión («Agregado», «Cambiado», …): su nombre tal
/// como está escrito en el CHANGELOG (Keep-a-Changelog permite nombres con
/// aclaración — p. ej. «Planificado (siguientes hitos del Plan Maestro)»)
/// y las entradas despojadas que la componen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeccionNovedades {
    /// Nombre de la sección (el texto del encabezado «### …»).
    pub nombre: String,
    /// Entradas de la sección (los «- …» ya despojados de Markdown; las
    /// subviñetas quedan unidas a su entrada madre con «· » por línea).
    pub entradas: Vec<String>,
}

/// Una versión del CHANGELOG (encabezado «## [X] — fecha»): la parte del
/// historial que la vista pinta como una tarjeta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionNovedades {
    /// Identificador de la versión («Sin publicar», «0.1.0», …).
    pub version: String,
    /// Fecha de la versión («2026-12-24») — None si el encabezado no la trae
    /// (Keep-a-Changelog la declara opcional; «[Sin publicar]» jamás la lleva).
    pub fecha: Option<String>,
    /// Secciones de la versión, en el orden del archivo.
    pub secciones: Vec<SeccionNovedades>,
}

// ---------- el analizador Keep-a-Changelog -----------------------------------------

/// Analiza un CHANGELOG en formato Keep-a-Changelog y devuelve sus versiones
/// EN EL ORDEN DEL ARCHIVO (la convención del repo escribe la más reciente
/// primero — la misma presentación del patrón `changelog.ts` del original).
///
/// Reglas que aplica (Keep-a-Changelog 1.1.0 tal como lo escribe este repo):
///   - «## [X] — fecha» abre una versión; la fecha es opcional y puede
///     venir tras em-dash («—»), guion («-») o dos puntos («:»).
///   - «### …» abre una sección DENTRO de la versión vigente.
///   - «- …» a nivel del margen abre una entrada; las líneas indentadas que
///     siguen la continúan; una subviñeta («  - …») se une a su entrada madre.
///   - Las referencias de enlaces del pie («[0.1.0]: https://…») NO son
///     contenido: se ignoran.
///   - Lo que antecede a la primera versión (el preámbulo del documento) no
///     genera versión ni entrada alguna.
pub fn analizar(texto: &str) -> Vec<VersionNovedades> {
    let mut versiones: Vec<VersionNovedades> = Vec::new();
    let mut seccion_actual: Option<usize> = None; // índice en la última versión
    let mut entrada: String = String::new(); // la entrada que se va juntando

    // El estado se lleva por LÍNEA: cada una clasifica en exactamente un
    // comportamiento — nada de expresiones regulares (std puro).
    for linea in texto.lines() {
        let limpia = linea.trim_end_matches('\r'); // seguridad CRLF de Windows
        let sin_sangria = limpia.trim_start();
        let indentada = sin_sangria.len() < limpia.len();

        // Referencia de enlace del pie («[0.1.0]: https://…»): nunca contenido.
        if sin_sangria.starts_with('[') && sin_sangria.contains("]: ") {
            continue;
        }

        // Encabezado de versión («## [X] — fecha»): las versiones y sus
        // secciones previas quedan como están; la nueva arranca limpia.
        if let Some(resto) = encabezado_nivel(limpia, 2) {
            cerrar_entrada(&mut entrada, versiones.last_mut(), seccion_actual);
            seccion_actual = None;
            versiones.push(version_de_encabezado(resto));
            continue;
        }

        // Encabezado de sección («### …») — solo si ya hay versión vigente.
        if let Some(resto) = encabezado_nivel(limpia, 3) {
            cerrar_entrada(&mut entrada, versiones.last_mut(), seccion_actual);
            if versiones.is_empty() {
                continue; // «###» antes de la primera versión: preámbulo.
            }
            versiones
                .last_mut()
                .unwrap()
                .secciones
                .push(SeccionNovedades {
                    nombre: resto.trim().to_string(),
                    entradas: Vec::new(),
                });
            seccion_actual = Some(versiones.last().unwrap().secciones.len() - 1);
            continue;
        }

        // Viñeta: a nivel del margen abre ENTRADA nueva; indentada es
        // subviñeta de la vigente (se une con «· » por línea — la vista las
        // pinta en la misma entrada con saltos de línea).
        if let Some(contenido) = sin_sangria.strip_prefix("- ") {
            if !indentada {
                cerrar_entrada(&mut entrada, versiones.last_mut(), seccion_actual);
                entrada.push_str(&despojar(contenido));
            } else {
                entrada.push('\n');
                entrada.push_str("· ");
                entrada.push_str(&despojar(contenido));
            }
            continue;
        }

        // Línea en blanco: cierra la entrada en curso (fin del párrafo).
        if sin_sangria.is_empty() {
            cerrar_entrada(&mut entrada, versiones.last_mut(), seccion_actual);
            continue;
        }

        // Texto corrido: si hay entrada en curso la continúa; si no, la abre
        // (Keep-a-Changelog también admite entradas sin viñeta — párrafo).
        if !entrada.is_empty() {
            entrada.push(' ');
            entrada.push_str(&despojar(sin_sangria));
        } else {
            entrada.push_str(&despojar(sin_sangria));
        }
    }

    // La última entrada del archivo también merece su sitio.
    cerrar_entrada(&mut entrada, versiones.last_mut(), seccion_actual);
    versiones
}

/// El texto tras los «#» de un encabezado del nivel pedido (2 = versión,
/// 3 = sección) — None si la línea no es ese encabezado.
fn encabezado_nivel(linea: &str, nivel: u8) -> Option<&str> {
    let mut almohadillas = 0;
    for caracter in linea.chars() {
        if caracter == '#' {
            almohadillas += 1;
        } else {
            break;
        }
    }
    if almohadillas == nivel && linea.chars().nth(nivel as usize) == Some(' ') {
        Some(&linea[(nivel + 1) as usize..])
    } else {
        None
    }
}

/// El encabezado «[X] — fecha» ya sin «## »: la versión entre corchetes y la
/// fecha (si la trae) tras el separador.
fn version_de_encabezado(resto: &str) -> VersionNovedades {
    let resto = resto.trim();
    let version = match resto.strip_prefix('[') {
        Some(queda) => match queda.split_once(']') {
            Some((identificador, _)) => identificador.trim().to_string(),
            None => resto.to_string(), // encabezado deforme: se muestra tal cual
        },
        None => resto.to_string(),
    };
    // La fecha (opcional) vive tras el cierre del corchete: « — 2026-12-24»,
    // « - 2026-12-24» o «: 2026-12-24». Keep-a-Changelog la declara opcional.
    let fecha = resto
        .strip_prefix('[')
        .and_then(|queda| queda.split_once(']'))
        .map(|(_, cola)| cola.trim())
        .map(|cola| cola.trim_start_matches(['—', '-', ':']).trim().to_string())
        .filter(|fecha| !fecha.is_empty());
    VersionNovedades {
        version,
        fecha,
        secciones: Vec::new(),
    }
}

/// Cierre de la entrada en curso: si quedó texto, entra a la sección vigente
/// de la versión vigente (la entrada sin sección se descarta: los preámbulos
/// no son novedades).
fn cerrar_entrada(
    entrada: &mut String,
    version: Option<&mut VersionNovedades>,
    seccion: Option<usize>,
) {
    let texto = entrada.trim();
    if texto.is_empty() {
        entrada.clear();
        return;
    }
    if let (Some(version), Some(seccion)) = (version, seccion) {
        version.secciones[seccion].entradas.push(texto.to_string());
    }
    entrada.clear();
}

/// Quita la decoración de Markdown de un trozo de entrada para que la vista
/// pinte texto plano: negritas «**…**», código «`…`» y enlaces
/// «[texto](url)» → «texto». El CONTENIDO queda íntegro — solo se cae el
/// chrome de Git.
fn despojar(texto: &str) -> String {
    let sin_negritas = texto.replace("**", "");
    let sin_codigo = sin_negritas.replace('`', "");

    // Enlaces: «[texto](url)» se queda en «texto». Recorrido a mano (std
    // puro): al ver «[» se busca el «](» correspondiente y su «)» de cierre.
    let mut resultado = String::with_capacity(sin_codigo.len());
    let caracteres: Vec<char> = sin_codigo.chars().collect();
    let mut posicion = 0;
    while posicion < caracteres.len() {
        if caracteres[posicion] == '[' {
            if let Some(cierre) = buscar_enlace(&caracteres, posicion) {
                let (texto_enlace, siguiente) = cierre;
                resultado.extend(texto_enlace);
                posicion = siguiente;
                continue;
            }
        }
        resultado.push(caracteres[posicion]);
        posicion += 1;
    }
    resultado
}

/// Busca el enlace «[…](…)» que empieza en `posicion`: devuelve su texto
/// interior y la posición justamente tras su «)» de cierre — None si la
/// marca no cierra un enlace válido (se pinta tal cual, sin daño).
fn buscar_enlace(caracteres: &[char], posicion: usize) -> Option<(Vec<char>, usize)> {
    let mut cursor = posicion + 1;
    while cursor < caracteres.len() && caracteres[cursor] != ']' {
        cursor += 1;
    }
    if cursor + 1 >= caracteres.len() || caracteres[cursor + 1] != '(' {
        return None;
    }
    let apertura = cursor + 2;
    let mut profundidad = 1; // paréntesis anidados dentro de la URL
    let mut actual = apertura;
    while actual < caracteres.len() && profundidad > 0 {
        if caracteres[actual] == '(' {
            profundidad += 1;
        } else if caracteres[actual] == ')' {
            profundidad -= 1;
        }
        actual += 1;
    }
    if profundidad != 0 {
        return None;
    }
    let texto = &caracteres[posicion + 1..cursor];
    Some((texto.to_vec(), actual))
}

/// La lista de versiones del CHANGELOG del repo — la puerta que consume la
/// cáscara (comando IPC `novedades_leer`): analiza el texto incrustado en
/// el binario, sin tocar el disco.
pub fn novedades() -> Vec<VersionNovedades> {
    analizar(CHANGELOG)
}

// ---------- pruebas (directriz 3) --------------------------------------------------

#[cfg(test)]
mod pruebas {
    use super::*;

    /// El CHANGELOG real del repo analizado: la primera versión es «[Sin
    /// publicar]» (la convención del repo la escribe primero), la 0.1.0
    /// trae su fecha, y toda versión pintable tiene secciones con entradas.
    #[test]
    fn el_changelog_real_es_un_historial_pintable() {
        let versiones = novedades();
        assert!(
            !versiones.is_empty(),
            "el CHANGELOG del repo no puede estar vacío"
        );

        let primera = &versiones[0];
        assert_eq!(
            primera.version, "Sin publicar",
            "la convención del repo: lo no publicado va primero"
        );
        assert!(
            primera.fecha.is_none(),
            "«Sin publicar» no lleva fecha (Keep-a-Changelog)"
        );

        let publicada = versiones
            .iter()
            .find(|version| version.version == "0.1.0")
            .expect("la versión 0.1.0 del repo está en el CHANGELOG");
        assert_eq!(
            publicada.fecha.as_deref(),
            Some("2026-12-24"),
            "la fecha del encabezado «## [0.1.0] — 2026-12-24» se parsea"
        );

        for version in &versiones {
            assert!(
                !version.secciones.is_empty(),
                "la versión «{}» queda sin secciones pintables",
                version.version
            );
            for seccion in &version.secciones {
                assert!(!seccion.nombre.trim().is_empty(), "sección sin nombre");
                assert!(
                    !seccion.entradas.is_empty(),
                    "la sección «{}» de «{}» queda sin entradas",
                    seccion.nombre,
                    version.version
                );
            }
        }
    }

    /// Lo que pintan las entradas es texto PLANO: ni negritas, ni código,
    /// ni viñetas de Markdown sobreviven al análisis.
    #[test]
    fn las_entradas_del_changelog_real_quedan_despojadas() {
        for version in novedades() {
            for seccion in version.secciones {
                for entrada in seccion.entradas {
                    assert!(
                        !entrada.contains("**") && !entrada.contains('`'),
                        "la decoración de Markdown no se despojó: «{entrada}»"
                    );
                    assert!(
                        !entrada.starts_with('-'),
                        "la viñeta de Markdown sobrevivió al análisis: «{entrada}»"
                    );
                }
            }
        }
    }

    /// Las fechas se leen con los tres separadores que Keep-a-Changelog
    /// admite en la práctica (em-dash, guion, dos puntos) — y su ausencia
    /// queda como None.
    #[test]
    fn la_fecha_de_version_admite_emdash_guion_y_dospuntos() {
        let versiones = analizar(
            "## [1.0.0] — 2026-01-02\n\n### Agregado\n- primera.\n\n\
             ## [1.1.0] - 2026-02-03\n\n### Agregado\n- segunda.\n\n\
             ## [1.2.0]: 2026-03-04\n\n### Agregado\n- tercera.\n\n\
             ## [Sin publicar]\n\n### Agregado\n- cuarta.\n",
        );
        assert_eq!(versiones[0].fecha.as_deref(), Some("2026-01-02"));
        assert_eq!(versiones[1].fecha.as_deref(), Some("2026-02-03"));
        assert_eq!(versiones[2].fecha.as_deref(), Some("2026-03-04"));
        assert_eq!(versiones[3].version, "Sin publicar");
        assert!(
            versiones[3].fecha.is_none(),
            "sin fecha declarada no hay fecha"
        );
    }

    /// Subviñetas y líneas de continuación: UNA entrada — la subviñeta se
    /// une con «· » por línea y la continuación amplia el mismo párrafo.
    #[test]
    fn las_subvinetas_y_continuaciones_se_unen_a_su_entrada() {
        let versiones = analizar(
            "## [0.2.0]\n\n### Agregado\n- la entrada madre abre acá\n  y esta \
             línea la continúa en el mismo párrafo\n  - y esta subviñeta se une con \
             punto medio\n\n### Corregido\n- otra entrada\n",
        );
        assert_eq!(versiones[0].secciones[0].entradas.len(), 1);
        let entrada = &versiones[0].secciones[0].entradas[0];
        assert!(entrada.starts_with("la entrada madre abre acá"));
        assert!(
            entrada.contains("y esta línea la continúa"),
            "la continuación se une al párrafo: «{entrada}»"
        );
        assert!(
            entrada.contains("\n· y esta subviñeta"),
            "la subviñeta se une con «· » por línea: «{entrada}»"
        );
        assert_eq!(
            versiones[0].secciones[1].entradas.len(),
            1,
            "«Corregido» aparte"
        );
    }

    /// La decoración de Markdown se despoja: negritas, código y enlaces se
    /// quedan en su CONTENIDO, sin el chrome de Git.
    #[test]
    fn la_decoracion_markdown_se_despoja_del_texto() {
        let versiones = analizar(concat!(
            "## [0.3.0]\n\n### Agregado\n",
            "- **negrita de verdad** y `codigo.web` juntos.\n",
            "- entra con [enlace al repo](https://github.com/x/y) dentro.\n",
            "- corchete suelto [ que no es enlace se respeta.\n",
        ));
        let entradas = &versiones[0].secciones[0].entradas;
        assert_eq!(entradas[0], "negrita de verdad y codigo.web juntos.");
        assert_eq!(
            entradas[1], "entra con enlace al repo dentro.",
            "el enlace se queda en su texto"
        );
        assert_eq!(
            entradas[2], "corchete suelto [ que no es enlace se respeta.",
            "un corchete sin cierre de enlace no se come nada"
        );
    }

    /// Las referencias de enlaces del pie («[0.1.0]: https://…») NO son
    /// contenido: el analizador las ignora.
    #[test]
    fn las_referencias_de_enlaces_del_pie_no_se_cuelan() {
        let versiones = analizar(
            "## [0.4.0]\n\n### Agregado\n- única entrada real.\n\n\
             [0.4.0]: https://github.com/ejemplo/lanzar\n",
        );
        assert_eq!(versiones[0].secciones[0].entradas.len(), 1);
        assert_eq!(versiones[0].secciones[0].entradas[0], "única entrada real.");
    }

    /// El preámbulo del documento (todo lo que antecede a la primera
    /// versión) no genera versión ni entrada alguna.
    #[test]
    fn el_preambulo_no_genera_version_ni_entrada() {
        let versiones = analizar(
            "# Changelog\n\nPreámbulo del documento.\nOtra línea del preámbulo.\n\n\
             ## [0.5.0]\n\n### Agregado\n- la única entrada.\n",
        );
        assert_eq!(versiones.len(), 1);
        assert_eq!(versiones[0].version, "0.5.0");
        assert_eq!(versiones[0].secciones[0].entradas.len(), 1);
        assert_eq!(versiones[0].secciones[0].entradas[0], "la única entrada.");
    }

    /// El orden de las versiones es el del ARCHIVO — la convención del repo
    /// (y la del patrón `changelog.ts` del original) escribe la más
    /// reciente primero y la vista la pinta igual.
    #[test]
    fn el_orden_de_las_versiones_es_el_del_archivo() {
        let versiones = analizar(
            "## [2.0.0]\n\n### Agregado\n- nueva.\n\n## [1.0.0]\n\n### Agregado\n- vieja.\n",
        );
        assert_eq!(versiones[0].version, "2.0.0");
        assert_eq!(versiones[1].version, "1.0.0");
    }

    /// Un CHANGELOG sin secciones pintables no produce versiones huecas que
    /// la vista tendría que maquillar.
    #[test]
    fn un_texto_vacio_no_produce_versiones() {
        assert!(analizar("").is_empty());
        assert!(analizar("solo preámbulo, nada de versiones").is_empty());
    }
}
