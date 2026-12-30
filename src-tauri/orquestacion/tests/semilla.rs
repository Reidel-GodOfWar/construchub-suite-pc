// =============================================================================
// SEMILLA INICIAL DEL TERRITORIO — criterio PC-F-D.2 (arranque vacío)
// =============================================================================
// QUÉ HACE: EL CRITERIO DE ACEPTACIÓN de la sección, ejecutable: «la opción
// elegida ejecuta y se verifica con conteos». La opción del orquestador es
// ARRANQUE VACÍO: la base del territorio nace con las migraciones del
// original y SIN dato de producción, y el paso de la semilla siembra el
// usuario administrador inicial. La prueba corre la secuencia de PRODUCTO
// del motor contra la SUITE REAL del pin, con la base de un TERRITORIO
// propio («isla_juventud») que NO existe al empezar:
//
//   V1 PRIMER ARRANQUE (base vacía → sembrada): el registro pinta la
//      creación de la base, las migraciones de primera vez y la SIEMBRA con
//      sus CONTEOS (1 usuario admin + 1 cuenta credential). El registro
//      local del usuario (semilla-isla_juventud.json) queda en la
//      configuración con las credenciales y mostrada=false (la página de
//      credenciales de la cáscara las entrega — PC-F-D.2).
//   V2 EL INGRESO (la prueba del hash, de punta a punta): la prueba INICIA
//      SESIÓN contra la suite real con las credenciales del registro local
//      — POST /api/auth/sign-in/email → 200 + cookie de sesión; la sesión
//      se resuelve (get-session → 200 con el correo); el PANEL saluda al
//      «Administrador» sembrado. Si el hash no replicara EXACTO el formato
//      del better-auth del pin, el ingreso fallaría aquí: es la demostración
//      de que la semilla produce un usuario que la suite AUTENTICA, no solo
//      filas en una tabla.
//   V3 SEGUNDO ARRANQUE (idempotencia): la MISMA URL del perfil — la base
//      ya tiene usuarios y el registro pinta «no se siembra nada» con el
//      CONTEO (1); NADA de «sembrado» en este arranque, y el registro local
//      conserva las MISMAS credenciales (no se regeneraron: las que el
//      usuario ya copió siguen valiendo).
//   V4 la salud sirve en ambos arranques y el cierre es limpio (la semilla
//      no rompe el ciclo de C.2).
//   V5 directriz 2: la CONTRASEÑA de la semilla no aparece en línea alguna
//      del registro del arranque — ni del primero (que la genera) ni del
//      segundo; vive solo en el archivo de la configuración local.
//
// POR QUÉ las credenciales se leen con la PUERTA PÚBLICA del motor
// (semilla::leer): es la misma puerta que usará la cáscara para la página
// de credenciales — la prueba ejercita el contrato real, no un parseo
// propio del archivo.
//
// Requisitos del entorno (los mismos que migraciones/ciclo-vida):
//   - binarios de PostgreSQL: PG_BINARIOS > PATH > /usr/lib/postgresql/* >
//     ~/herramientas/pg*/bin
//   - vendor instalado + artefacto construido: node scripts/build.mjs
//   - pnpm y node en el PATH (migraciones, generador de la semilla y
//     servidor del artefacto)
// =============================================================================
#[path = "comun/mod.rs"]
mod comun;

use construchub_orquestacion::semilla;
use construchub_orquestacion::{arrancar, cancelacion_nueva, Configuracion, FormaCierre};

/// La base del territorio de la prueba: el primer perfil real del producto
/// («Isla de la Juventud» — ADR-0003), la misma de la prueba de migraciones.
const BASE_TERRITORIO: &str = "isla_juventud";

/// El nombre que siembra el generador (lo saluda el panel — V2 lo exige).
const NOMBRE_ADMIN: &str = "Administrador";

#[test]
fn el_primer_arranque_siembra_el_admin_y_el_segundo_no_toca_nada() {
    // Prerrequisitos con diagnóstico claro (directriz 1): la secuencia de
    // PRODUCTO necesita el entorno completo de la fase B (artefacto + vendor).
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

    // La base del territorio NO existe al empezar: nace con el arranque.
    let cluster = comun::ClusterEfimero::nuevo(&postgres)
        .expect("no se pudo levantar el clúster efímero de PostgreSQL");
    println!(
        "· clúster efímero: puerto {} · base del territorio «{BASE_TERRITORIO}» (aún inexistente)",
        cluster.puerto
    );

    // Un directorio de configuración para los dos arranques: los secretos de
    // sesión (B.4) y el registro local de la semilla viven aquí.
    let dir_config = comun::directorio_temporal("semilla-config");
    let url = cluster.url_con_base(BASE_TERRITORIO);

    // ---------- V1: PRIMER ARRANQUE — la base nace, se migra y SE SIEMBRA --
    let mut cfg = Configuracion::nueva(&raiz, url.clone());
    cfg.config_dir = Some(dir_config.clone());
    let manejable = arrancar(&cfg, &cancelacion_nueva())
        .expect("el primer arranque (crear base + migrar + sembrar) falló");
    // El registro del PRIMER arranque queda a mano con nombre propio: el
    // barrido de secretos de V5 lo vuelve a usar DESPUÉS de que V3 sombree
    // el nombre `registro` con el del segundo.
    let registro_sembrado: Vec<String> = manejable.registro_reciente(60);
    let registro = &registro_sembrado;
    let linea = |texto: &str| {
        registro
            .iter()
            .find(|linea| linea.contains(texto))
            .cloned()
            .unwrap_or_else(|| {
                panic!(
                    "el primer arranque debió pintar: «{texto}» — registro:\n{}",
                    registro.join("\n")
                )
            })
    };
    // El entorno del paso anterior (D.1) sigue intacto…
    linea(&format!(
        "base del territorio «{BASE_TERRITORIO}» creada (primer arranque del perfil)"
    ));
    linea("migraciones del original aplicadas (primera vez:");
    // …y la sección de HOY: la siembra con sus CONTEOS.
    let sembrada = linea("usuario inicial sembrado (primer arranque: base vacía → 1 usuario admin + 1 cuenta credential");
    println!("  ✓ V1 primer arranque: {sembrada}");

    // El registro local del usuario: credenciales presentes y SIN entregar
    // (la página de la cáscara las mostrará — mostrada=false).
    let credenciales_v1 = semilla::leer(&dir_config, &url)
        .expect("el registro local de la semilla no existe tras el primer arranque");
    assert!(
        credenciales_v1.correo.contains('@'),
        "el correo sembrado tiene forma de correo: {}",
        credenciales_v1.correo
    );
    assert!(
        !credenciales_v1.contrasena.is_empty(),
        "la contraseña sembrada no quedó vacía"
    );
    assert!(
        !credenciales_v1.mostrada,
        "las credenciales nacen SIN marcar mostradas (la página las entrega)"
    );
    // La contraseña es legible (la decisión de la sección): grupos de 4
    // separados por guiones — cómoda de escribir a mano en /ingresar.
    assert_eq!(
        credenciales_v1.contrasena.split('-').count(),
        4,
        "la contraseña legible trae sus 4 grupos: {}",
        credenciales_v1
            .contrasena
            .chars()
            .take(4)
            .collect::<String>()
    );

    // Permisos de usuario en el registro local (directriz 2): solo quien
    // corre la app lee la contraseña (0600 en POSIX).
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let ruta = dir_config.join(format!("semilla-{BASE_TERRITORIO}.json"));
        let modo = std::fs::metadata(&ruta)
            .expect("el registro local de la semilla existe")
            .permissions()
            .mode();
        assert_eq!(
            modo & 0o777,
            0o600,
            "el registro local de la semilla debe ser de solo-lectura del usuario"
        );
    }

    // ---------- V2: EL INGRESO — el hash demostrado de punta a punta -------
    // La prueba inicia sesión contra la suite real con las credenciales del
    // registro local: Better Auth verifica el hash que la semilla insertó.
    let puerto = manejable.puerto();
    let cuerpo = format!(
        "{{\"email\":\"{}\",\"password\":\"{}\"}}",
        credenciales_v1.correo, credenciales_v1.contrasena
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
    .expect("el ingreso no respondió");
    assert_eq!(
        ingreso.estado,
        200,
        "EL INGRESO falló (¿el hash no replicó el formato del better-auth del pin?): {}",
        ingreso.cuerpo.chars().take(300).collect::<String>()
    );
    let galletas = ingreso.cookies();
    assert!(
        !galletas.is_empty(),
        "el ingreso no fijó cookie de sesión (directriz B5 del humo)"
    );
    println!(
        "  ✓ V2 ingreso: POST /api/auth/sign-in/email → 200 + cookie de sesión ({} bytes de cookie)",
        galletas.iter().map(|g| g.len()).sum::<usize>()
    );

    // La sesión se resuelve contra la base local (get-session → el correo).
    let sesion = comun::pedido_http(
        puerto,
        "GET",
        "/api/auth/get-session",
        &[("Cookie", &galletas.join("; "))],
        None,
    )
    .expect("get-session no respondió");
    assert_eq!(sesion.estado, 200, "get-session ≠ 200");
    assert!(
        sesion.cuerpo.contains(&credenciales_v1.correo),
        "la sesión no devuelve el correo sembrado: {}",
        sesion.cuerpo.chars().take(200).collect::<String>()
    );
    println!("  ✓ V2 sesión: get-session → 200 con el correo del administrador sembrado");

    // El PANEL saluda al administrador (la suite lo reconoce de verdad).
    let panel = comun::pedido_http(
        puerto,
        "GET",
        "/panel",
        &[("Cookie", &galletas.join("; "))],
        None,
    )
    .expect("el panel no respondió");
    assert_eq!(panel.estado, 200, "el panel ≠ 200");
    assert!(
        panel.cuerpo.contains(NOMBRE_ADMIN),
        "el panel no saluda al «{NOMBRE_ADMIN}» sembrado"
    );
    println!("  ✓ V2 panel: /panel → 200 y saluda al «{NOMBRE_ADMIN}» sembrado");

    // V4 (primera mitad): salud y cierre limpio también hoy.
    assert_eq!(
        comun::estado_salud(puerto).unwrap_or(0),
        200,
        "el primer arranque no dejó la suite servida (salud ≠ 200)"
    );
    let cierre = manejable.detener();
    assert_eq!(
        (cierre.forma, cierre.codigo),
        (FormaCierre::Limpio, Some(0)),
        "el cierre del primer arranque no fue limpio"
    );

    // ---------- V3: SEGUNDO ARRANQUE — no se siembra NADA -------------------
    // La MISMA URL del perfil (el usuario que abre la app dos veces): la
    // base ya tiene usuarios y la verdad de la base lo dice, con el conteo.
    let manejable = arrancar(&cfg, &cancelacion_nueva()).expect("el segundo arranque falló");
    let registro: Vec<String> = manejable.registro_reciente(60);
    let no_se_siembra = registro
        .iter()
        .find(|linea| linea.contains("no se siembra nada"))
        .cloned()
        .unwrap_or_else(|| {
            panic!(
                "el segundo arranque debió pintar «no se siembra nada» — registro:\n{}",
                registro.join("\n")
            )
        });
    assert!(
        no_se_siembra.contains("la base ya tenía usuarios (1)"),
        "la línea trae el CONTEO de la verdad de la base: {no_se_siembra}"
    );
    // Ni rastro de siembra en ESTE arranque.
    assert!(
        registro
            .iter()
            .all(|linea| !linea.contains("usuario inicial sembrado")),
        "el segundo arranque re-sembró — registro:\n{}",
        registro.join("\n")
    );
    println!("  ✓ V3 segundo arranque: {no_se_siembra}");

    // Las credenciales NO se regeneraron: las que el usuario copió siguen
    // valiendo (el registro local conserva contraseña y correo).
    let credenciales_v2 = semilla::leer(&dir_config, &url)
        .expect("el registro local de la semilla desapareció tras el segundo arranque");
    assert_eq!(
        credenciales_v2, credenciales_v1,
        "el segundo arranque regeneró las credenciales (las del usuario ya copiadas murieron)"
    );

    // V4 (segunda mitad): la idempotencia no rompe el ciclo de C.2.
    assert_eq!(
        comun::estado_salud(manejable.puerto()).unwrap_or(0),
        200,
        "el segundo arranque no dejó la suite servida (salud ≠ 200)"
    );
    let cierre = manejable.detener();
    assert_eq!(
        (cierre.forma, cierre.codigo),
        (FormaCierre::Limpio, Some(0)),
        "el cierre del segundo arranque no fue limpio"
    );

    // ---------- V5: directriz 2 — la contraseña jamás en el registro -------
    // El registro del arranque es el LOG del runtime: la contraseña vive
    // SOLO en el archivo de la configuración local. El barrido compara el
    // VALOR real contra las líneas capturadas de CADA arranque (la V1 dejó
    // el suyo a mano en `registro_sembrado`) — y la contraseña jamás se
    // imprime en el propio test (solo su existencia).
    let barrer = |lineas: &[String], etiqueta: &str| {
        assert!(
            lineas
                .iter()
                .all(|linea| !linea.contains(&credenciales_v1.contrasena)),
            "directriz 2: la contraseña de la semilla apareció en el registro del {etiqueta}"
        );
    };
    barrer(&registro_sembrado, "primer arranque");
    barrer(&registro, "segundo arranque");
    println!(
        "  ✓ V5 directriz 2: la contraseña vive solo en semilla-{BASE_TERRITORIO}.json (0600) — \
         barrida en el registro de ambos arranques"
    );

    println!(
        "\n✓ semilla inicial verificada: arranque vacío → el PRIMER arranque siembra al \
         administrador (1 usuario + 1 cuenta, conteos del registro) y el INGRESO con esas \
         credenciales responde 200 contra la suite real del pin (el hash, demostrado); el \
         SEGUNDO no siembra nada (la base ya tenía usuarios: 1) y conserva las credenciales — \
         criterio PC-F-D.2"
    );
}
