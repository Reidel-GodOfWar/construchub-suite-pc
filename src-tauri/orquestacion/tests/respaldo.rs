// =============================================================================
// RESPALDO Y RESTAURACIÓN DEL TERRITORIO — criterio PC-F-D.3
// =============================================================================
// QUÉ HACE: EL CRITERIO DE ACEPTACIÓN de la sección, ejecutable: «Respaldo →
// restaurar → contar, 5/5 exitoso en pruebas». Cinco ciclos completos, cada
// uno con un territorio NUEVO (la base del ciclo no existe al empezar) y su
// administrador sembrado por D.2 — cuya CONTRASEÑA ALEATORIA es el marcador
// de fidelidad del ciclo:
//
//   Por cada ciclo (1…5):
//   R1  ARRANQUE del territorio origen: el motor crea la base, aplica las
//       migraciones del pin (D.1) y siembra al administrador inicial con
//       credenciales ALEATORIAS (D.2) — la contraseña del ciclo es el dato
//       que el respaldo tiene que devolver íntegro.
//   R2  CONTEO de origen (contar_filas: TODAS las tablas del territorio).
//   R3  RESPALDO: volcado a archivo con SHA-256 — el resumen cruza tablas,
//       filas y resumen, y verificar() relee el archivo del disco.
//   R4  ARRANQUE del territorio DESTINO (la MISMA base en todos los ciclos):
//       el primer ciclo la crea con su admin de relleno; los ciclos
//       siguientes la heredan con LOS DATOS DEL CICLO ANTERIOR — la
//       restauración tiene que REEMPLAZARLOS (TRUNCATE), no sumarse.
//   R5  RESTAURACIÓN del respaldo del ciclo: SHA verificado, transacción
//       completa, conteo cruzado por tabla.
//   R6  CONTEO de destino == CONTEO de origen, TABLA POR TABLA — si el
//       admin de relleno o el dato del ciclo anterior sobrevivieran al
//       TRUNCATE, el conteo pasaría de 1 usuario y la prueba lo caza.
//   R7  EL INGRESO: la prueba inicia sesión contra la suite del destino
//       con la CONTRASEÑA ALEATORIA DEL CICLO (POST /api/auth/sign-in/email
//       → 200 + cookie). Si la restauración trajera el dato de OTRO ciclo,
//       la contraseña no sería la de este y el ingreso fallaría (401): es
//       la demostración de fidelidad de punta a punta — el hash sembrado,
//       respaldado y restaurado sigue autenticando.
//
//   Veredicto: 5/5 ciclos verdes (cada ciclo registra SU línea de evidencia).
//
// POR QUÉ la contraseña aleatoria como marcador: es el único dato que cambia
// de ciclo a ciclo sin que la prueba escriba SQL propio — nace del propio
// motor (la semilla de D.2), viaja por el respaldo y su hash restaurado se
// verifica contra el SERVIDOR REAL del artefacto del pin. Y por qué el
// destino es SIEMPRE la misma base: la restauración del ciclo N+1 tiene que
// vivir encima de la del ciclo N — el reemplazo (TRUNCATE) queda probado
// con el dato real, no con una base limpia que lo escondería.
//
// Requisitos del entorno (los mismos que migraciones/semilla):
//   - binarios de PostgreSQL: PG_BINARIOS > PATH > /usr/lib/postgresql/* >
//     ~/herramientas/pg*/bin
//   - vendor instalado + artefacto construido: node scripts/build.mjs
//   - pnpm y node en el PATH
// =============================================================================
#[path = "comun/mod.rs"]
mod comun;

use construchub_orquestacion::respaldo;
use construchub_orquestacion::semilla;
use construchub_orquestacion::{arrancar, cancelacion_nueva, Configuracion, FormaCierre};

/// La base del territorio DESTINO: la misma en los cinco ciclos — la
/// restauración de cada ciclo reemplaza lo que la anterior dejó.
const BASE_DESTINO: &str = "isla_juventud_restaurada";

/// Cuántos ciclos completos exige el criterio (el «5/5» del plan).
const CICLOS: usize = 5;

#[test]
fn respaldo_restaurar_contar_cinco_de_cinco() {
    // Prerrequisitos con diagnóstico claro (directriz 1).
    let raiz = comun::raiz_repo();
    assert!(
        raiz.join("dist").is_dir(),
        "falta dist/ — el artefacto del pin no está construido. Correr antes: node scripts/build.mjs"
    );
    assert!(
        raiz
            .join(".vendor/construchub-suite/apps/plataforma/node_modules")
            .is_dir(),
        "el vendor no está instalado (las migraciones corren desde él). Correr antes: node scripts/build.mjs"
    );
    let postgres = comun::localizar_postgres().expect(
        "no se hallaron binarios de PostgreSQL — exportar PG_BINARIOS o instalar PostgreSQL",
    );

    let cluster = comun::ClusterEfimero::nuevo(&postgres)
        .expect("no se pudo levantar el clúster efímero de PostgreSQL");
    println!(
        "· clúster efímero: puerto {} · destino fijo «{BASE_DESTINO}» · {CICLOS} ciclos",
        cluster.puerto
    );

    // Un directorio de configuración (secretos + semillas por territorio) y
    // uno de respaldos (los archivos de los ciclos).
    let dir_config = comun::directorio_temporal("respaldo-config");
    let dir_respaldo = comun::directorio_temporal("respaldo-archivos");

    let mut exitosos = 0usize;
    for ciclo in 1..=CICLOS {
        println!("\n— ciclo {ciclo}/{CICLOS} —");

        // ---------- R1: el territorio origen NACE y siembra su admin -------
        let base_origen = format!("isla_juventud_{ciclo}");
        let url_origen = cluster.url_con_base(&base_origen);
        let mut cfg = Configuracion::nueva(&raiz, url_origen.clone());
        cfg.config_dir = Some(dir_config.clone());
        let manejable = arrancar(&cfg, &cancelacion_nueva()).unwrap_or_else(|fallo| {
            panic!("el arranque del origen (ciclo {ciclo}) falló: {fallo}")
        });
        // Las credenciales DEL CICLO: la contraseña aleatoria que la semilla
        // acaba de generar — el marcador que el respaldo debe devolver.
        let credenciales = semilla::leer(&dir_config, &url_origen)
            .unwrap_or_else(|| panic!("la semilla del ciclo {ciclo} no dejó credenciales"));
        assert!(
            !credenciales.mostrada,
            "las credenciales nacen sin entregar (la página de D.2 las entrega)"
        );
        // La salud del origen (el ciclo arrancó de verdad) y cierre: el
        // respaldo no necesita el runtime arriba, el ciclo siguiente tampoco.
        assert_eq!(
            comun::estado_salud(manejable.puerto()).unwrap_or(0),
            200,
            "el origen del ciclo {ciclo} no sirvió la suite (salud ≠ 200)"
        );
        let cierre = manejable.detener();
        assert_eq!(
            (cierre.forma, cierre.codigo),
            (FormaCierre::Limpio, Some(0)),
            "el cierre del origen del ciclo {ciclo} no fue limpio"
        );

        // ---------- R2: el conteo de origen (TODAS las tablas) -------------
        let conteo_origen = respaldo::contar_filas(&url_origen)
            .unwrap_or_else(|fallo| panic!("contar el origen del ciclo {ciclo} falló: {fallo}"));
        assert!(
            conteo_origen
                .iter()
                .any(|(tabla, filas)| tabla.ends_with("plataforma_user") && filas == &1),
            "el origen del ciclo {ciclo} no tiene exactamente su admin sembrado"
        );

        // ---------- R3: EL RESPALDO -----------------------------------------
        let resumen = respaldo::respaldar(&url_origen, &dir_respaldo)
            .unwrap_or_else(|fallo| panic!("el respaldo del ciclo {ciclo} falló: {fallo}"));
        assert_eq!(resumen.territorio, base_origen);
        assert_eq!(
            resumen.tablas,
            conteo_origen.len(),
            "el respaldo capturó otra cantidad de tablas que el conteo"
        );
        let total_conteo: u64 = conteo_origen.iter().map(|(_, filas)| filas).sum();
        assert_eq!(
            resumen.filas, total_conteo,
            "el total de filas del resumen no cuadra con el conteo"
        );
        assert_eq!(
            resumen.sha256.len(),
            64,
            "el SHA-256 del resumen es hex de 64"
        );
        assert!(
            resumen.ruta.is_file(),
            "el archivo del respaldo existe en el disco"
        );
        // La relectura del disco verifica el SHA (el archivo no se corrompió
        // al escribirse) — la MISMA puerta de la página.
        let releido = respaldo::verificar(&resumen.ruta).unwrap_or_else(|fallo| {
            panic!("verificar el archivo del ciclo {ciclo} falló: {fallo}")
        });
        assert_eq!(releido.sha256, resumen.sha256);
        assert_eq!(releido.filas, resumen.filas);
        println!(
            "  ✓ R3 respaldo: {} tablas · {} filas · sha {}… · {}",
            resumen.tablas,
            resumen.filas,
            &resumen.sha256[..12],
            resumen.ruta.file_name().unwrap().to_string_lossy()
        );

        // ---------- R4: el DESTINO (la misma base en los cinco ciclos) -----
        // Primer ciclo: nace con migraciones y un admin de RELLENO (la
        // semilla de D.2 la siembra vacía). Ciclos siguientes: trae los
        // datos restaurados del ciclo ANTERIOR — lo que este ciclo debe
        // REEMPLAZAR. El arranque además deja la suite arriba para el
        // ingreso de R7.
        let url_destino = cluster.url_con_base(BASE_DESTINO);
        let mut cfg_destino = Configuracion::nueva(&raiz, url_destino.clone());
        cfg_destino.config_dir = Some(dir_config.clone());
        let manejable = arrancar(&cfg_destino, &cancelacion_nueva()).unwrap_or_else(|fallo| {
            panic!("el arranque del destino (ciclo {ciclo}) falló: {fallo}")
        });

        // ---------- R5: LA RESTAURACIÓN -------------------------------------
        let restaurado = respaldo::restaurar(&url_destino, &resumen.ruta)
            .unwrap_or_else(|fallo| panic!("la restauración del ciclo {ciclo} falló: {fallo}"));
        assert_eq!(restaurado.sha256, resumen.sha256);
        assert_eq!(
            restaurado.territorio, base_origen,
            "el resumen viaja del origen"
        );
        println!(
            "  ✓ R5 restauración en «{BASE_DESTINO}»: {} tablas · {} filas",
            restaurado.tablas, restaurado.filas
        );

        // ---------- R6: el conteo del destino == el del origen --------------
        let conteo_destino = respaldo::contar_filas(&url_destino)
            .unwrap_or_else(|fallo| panic!("contar el destino del ciclo {ciclo} falló: {fallo}"));
        // TABLA POR TABLA: si el admin de relleno del primer ciclo o el dato
        // del ciclo anterior sobrevivieron al TRUNCATE, el conteo del destino
        // pasa del del origen y la comparación exacta lo caza.
        assert_eq!(
            conteo_destino, conteo_origen,
            "el conteo del destino no reproduce el del origen tabla por tabla (ciclo {ciclo})"
        );
        let usuarios = conteo_destino
            .iter()
            .find(|(tabla, _)| tabla.ends_with("plataforma_user"))
            .map(|(_, filas)| filas)
            .copied()
            .unwrap_or(0);
        assert_eq!(
            usuarios, 1,
            "el destino tiene exactamente 1 usuario (el del respaldo)"
        );
        println!(
            "  ✓ R6 conteos: {} tablas idénticas · plataforma_user = {usuarios}",
            conteo_destino.len()
        );

        // ---------- R7: EL INGRESO con la contraseña DEL CICLO --------------
        let puerto = manejable.puerto();
        let cuerpo = format!(
            "{{\"email\":\"{}\",\"password\":\"{}\"}}",
            credenciales.correo, credenciales.contrasena
        );
        let ingreso = comun::pedido_http(
            puerto,
            "POST",
            "/api/auth/sign-in/email",
            &[
                ("Content-Type", "application/json"),
                ("Origin", &format!("http://127.0.0.1:{puerto}")),
            ],
            Some(&cuerpo),
        )
        .expect("el ingreso del ciclo no respondió");
        assert_eq!(
            ingreso.estado,
            200,
            "EL INGRESO con la contraseña del ciclo {ciclo} falló ({}): la restauración no \
             devolvió el dato íntegro — {}",
            ingreso.estado,
            ingreso.cuerpo.chars().take(200).collect::<String>()
        );
        assert!(
            !ingreso.cookies().is_empty(),
            "el ingreso del ciclo {ciclo} no fijó cookie de sesión"
        );
        println!("  ✓ R7 ingreso: 200 con la contraseña aleatoria del ciclo {ciclo} (fidelidad del hash)");

        // El cierre del destino es limpio: el ciclo terminó entero.
        let cierre = manejable.detener();
        assert_eq!(
            (cierre.forma, cierre.codigo),
            (FormaCierre::Limpio, Some(0)),
            "el cierre del destino del ciclo {ciclo} no fue limpio"
        );

        exitosos += 1;
    }

    // ---------- veredicto: 5/5 -----------------------------------------------
    assert_eq!(
        exitosos, CICLOS,
        "el criterio exige {CICLOS}/{CICLOS} ciclos exitosos"
    );
    let archivos = respaldo::listar(&dir_respaldo);
    assert_eq!(
        archivos.len(),
        CICLOS,
        "la carpeta de respaldos trae un archivo por ciclo"
    );
    assert!(
        archivos
            .iter()
            .all(|(_, verificacion)| verificacion.is_ok()),
        "los {CICLOS} archivos del disco verifican su SHA-256"
    );
    println!(
        "\n✓ respaldo → restaurar → contar: {exitosos}/{CICLOS} ciclos exitosos — cada ciclo \
         respaldó su territorio (tablas, filas, SHA-256), lo restauró SOBRE el dato del ciclo \
         anterior (reemplazo, no suma: conteos idénticos tabla por tabla) y el INGRESO con la \
         contraseña aleatoria del ciclo respondió 200 — criterio PC-F-D.3"
    );
}
