// =============================================================================
// PRIMERA CARGA DEL CATÁLOGO PRECONS — criterio PC-F-E.5
// =============================================================================
// QUÉ HACE: EL CRITERIO de la sección, ejecutable: «conteos y SHA-256
// coinciden» (Plan Maestro §8; el diseño, diseno-sync-territorial.md §3/§5/
// §11). Dos clústeres efímeros de PostgreSQL hacen de las dos puntas del
// territorio — A (la base local del perfil, nacida por el ARRANQUE REAL de
// la fase D con el paso nuevo de esta sección: las tablas del catálogo que
// las migraciones del pin NO traen) y B (el «Neon del territorio», que
// recibe la primera carga del OPERADOR con la SEMILLA REAL del pin):
//
//   C1  ARRANQUE: el paso nuevo instala las CINCO tablas del catálogo
//       VACÍAS (VersionBase sin filas = el estado «sin-base» del contrato
//       @suite/sync); una corrida contra un territorio también vacío lo
//       reporta y no toca nada.
//   C2  EL OPERADOR: scripts/primera-carga.mjs siembra la SEMILLA REAL
//       (precons.json del pin: la v39 del PRECONS III, 16 847 renglones)
//       contra B — su verificación por contrato (conteos y SHA-256 contra
//       la base viva) es la prueba del EXTREMO; la prueba de hoy lee sus
//       cuentas para las comparaciones de abajo.
//   C3  EL EPOCH: UNA corrida del motor trae el catálogo ENTERO (diseño
//       §5 «Arranque de las marcas»: base recién nacida + origen poblado →
//       todo desde el epoch) — estado «cargada», y los CONTEOS por tabla
//       y el SHA-256 CANÓNICO del contenido (la MISMA expresión SQL en
//       ambos extremos: el patrón D.3 aplicado al origen) COINCIDEN entre
//       A y B; la fila de VersionBase viaja con el SHA-256 del archivo de
//       la semilla.
//   C4  LA SEGUNDA CORRIDA: el diferencial resuelve — nada nuevo, el
//       catálogo queda «al día» (la idempotencia del ciclo).
//   C5  EL DELTA SOBRE LA BASE CARGADA: el operador publica una versión
//       40 sintética en B → la corrida siguiente trae SOLO la novedad
//       (estado «actualizada», 1 novedad) — el ciclo de siempre de S7,
//       ahora sobre el catálogo REAL cargado por el epoch.
//
// POR QUÉ la semilla REAL y no una de juguete: el criterio es del DATO
// territorial (16 847 renglones con costos Decimal(12,4) y descripciones
// con apóstrofos y comillas) — la escala es parte de la prueba: el lote
// del epoch, el hash canónico de 12 MB de jsonb y la fila de la versión
// se ejercitan con el peso de verdad. La CI la corre en el job build
// (junto a la auto-prueba del propio cargador).
//
// Requisitos del entorno (los mismos que sync.rs): PG localizable, vendor
// instalado y artefacto construido (node scripts/build.mjs).
// =============================================================================
#[path = "comun/mod.rs"]
mod comun;

use construchub_orquestacion::{
    arrancar, cancelacion_nueva, sync, sync_esquema, Configuracion, FormaCierre,
};

/// El territorio de la prueba (la misma familia de las demás).
const BASE_TERRITORIO: &str = "isla_juventud";

/// Las cuatro tablas de la jerarquía, el orden FK de la siembra.
const JERARQUIA: [&str; 4] = ["SobreGrupo", "Grupo", "SubGrupo", "Renglon"];

/** El primer valor de una consulta de verificación (vacío si NULL). */
fn un_valor(url: &str, sql: &str) -> String {
    sync_esquema::consultar(url, sql)
        .unwrap_or_default()
        .first()
        .and_then(|fila| fila.first().cloned().flatten())
        .unwrap_or_default()
}

/** El conteo de una consulta de verificación. */
fn un_conteo(url: &str, sql: &str) -> u64 {
    un_valor(url, sql).parse().unwrap_or(0)
}

/** El SHA-256 canónico del contenido ACTIVO de una tabla del catálogo: la
 *  MISMA expresión en ambos extremos (las filas como to_jsonb::text, por
 *  codigo COLLATE «C», unidas por saltos de línea) — el patrón del respaldo
 *  D.3 (contar y hashar lo que viajó) aplicado al origen del catálogo. */
fn hash_canonico(url: &str, tabla: &str) -> String {
    un_valor(
        url,
        &format!(
            "SELECT encode(sha256(convert_to(string_agg(to_jsonb(t)::text, \
             E'\\n' ORDER BY \"codigo\" COLLATE \"C\"), 'UTF8')), 'hex') \
             FROM public.\"{tabla}\" t WHERE t.activo"
        ),
    )
}

#[test]
fn primera_carga_conteos_y_sha256_coinciden() {
    // Prerrequisitos con diagnóstico claro (directriz 1).
    let raiz = comun::raiz_repo();
    assert!(
        raiz.join("dist").is_dir(),
        "falta dist/ — el artefacto del pin no está construido. Correr antes: node scripts/build.mjs"
    );
    assert!(
        raiz.join(".vendor/construchub-suite/apps/plataforma/node_modules")
            .is_dir(),
        "el vendor no está instalado. Correr antes: node scripts/build.mjs"
    );
    assert!(
        raiz.join(".vendor/construchub-suite/apps/preconsnav/public/data/precons.json")
            .is_file(),
        "falta la semilla empaquetada del pin (precons.json) — el vendor quedó a medias"
    );
    let postgres = comun::localizar_postgres().expect(
        "no se hallaron binarios de PostgreSQL — exportar PG_BINARIOS o instalar PostgreSQL",
    );

    // ---------- las dos puntas del territorio -----------------------------------
    let a = comun::ClusterEfimero::nuevo(&postgres).expect("no nació la réplica A (local)");
    let b = comun::ClusterEfimero::nuevo(&postgres).expect("no nació la réplica B (territorio)");
    println!("· puntas: A=local:{} · B=territorio:{}", a.puerto, b.puerto);
    let url_a = a.url_con_base(BASE_TERRITORIO);
    let url_b = b.url_con_base(BASE_TERRITORIO);

    // B nace primero (hace de territorio remoto): el arranque completo de la
    // fase D + el paso nuevo de E.5, y se cierra enseguida — sin runtime.
    let dir_config_b = comun::directorio_temporal("catalogo-config-b");
    let mut cfg_b = Configuracion::nueva(&raiz, url_b.clone());
    cfg_b.config_dir = Some(dir_config_b);
    let runtime_b =
        arrancar(&cfg_b, &cancelacion_nueva()).expect("el arranque del territorio B falló");
    let cierre_b = runtime_b.detener();
    assert_eq!(
        (cierre_b.forma, cierre_b.codigo),
        (FormaCierre::Limpio, Some(0)),
        "el territorio B no se preparó ni cerró limpio"
    );
    println!("✓ territorio B preparado (migraciones + semilla + esquema sync + DDL del catálogo)");

    // ---------- C1: el arranque deja las tablas VACÍAS -------------------------
    // A nace por el ARRANQUE REAL y queda arriba para cerrarse como S1: lo
    // que se verifica aquí es el paso 2c de E.5 contra la base viva.
    let dir_config_a = comun::directorio_temporal("catalogo-config-a");
    let mut cfg_a = Configuracion::nueva(&raiz, url_a.clone());
    cfg_a.config_dir = Some(dir_config_a.clone());
    let runtime_a = arrancar(&cfg_a, &cancelacion_nueva())
        .expect("el arranque de A (con el DDL del catálogo) falló");
    let tablas_instaladas = un_conteo(
        &url_a,
        "SELECT count(*) FROM pg_tables WHERE schemaname = 'public' AND tablename IN \
         ('SobreGrupo', 'Grupo', 'SubGrupo', 'Renglon', 'VersionBase')",
    );
    assert_eq!(
        tablas_instaladas, 5,
        "el arranque no instaló las cinco tablas del catálogo (hallazgo de E.3: las migraciones del pin no las traen)"
    );
    for tabla in JERARQUIA {
        let filas = un_conteo(&url_a, &format!("SELECT count(*) FROM public.\"{tabla}\""));
        assert_eq!(filas, 0, "la tabla {tabla} no nació vacía");
    }
    let versiones_a = un_conteo(&url_a, "SELECT count(*) FROM public.\"VersionBase\"");
    assert_eq!(
        versiones_a, 0,
        "VersionBase no nació vacía (el estado «sin-base» la exige así)"
    );
    let cierre_a = runtime_a.detener();
    assert_eq!(
        (cierre_a.forma, cierre_a.codigo),
        (FormaCierre::Limpio, Some(0))
    );
    println!("✓ C1 arranque: las cinco tablas del catálogo existen, VACÍAS (el estado «sin-base»)");

    // La corrida con el territorio también vacío: «sin-base», nada tocado.
    let cfg_sync = sync::ConfigSync {
        pg_url_local: url_a.clone(),
        pg_url_remota: url_b.clone(),
        dir_adjuntos: None,
        cloudinary: None,
    };
    let r_vacia = sync::sincronizar(&cfg_sync).expect("la corrida con el territorio vacío falló");
    assert_eq!(
        r_vacia.catalogo,
        Some(sync::ResultadoCatalogo::SinBase),
        "con ambas puntas sin catálogo el ciclo no reportó «sin-base»"
    );
    println!("✓ C1 corrida: ambas puntas sin catálogo → «sin-base» (la carga es del operador)");

    // ---------- C2: la PRIMERA CARGA del operador ------------------------------
    // La herramienta del operador contra B, con la SEMILLA REAL del pin (la
    // v39 del PRECONS III): su verificación por contrato YA probó conteos y
    // SHA-256 contra la semilla — la prueba de hoy corrobora las cuentas y
    // sigue con el viaje de los datos.
    let salida_carga = std::process::Command::new("node")
        .arg(raiz.join("scripts/primera-carga.mjs"))
        .args(["--url", url_b.as_str()])
        .output()
        .expect("no se pudo lanzar la primera carga del operador");
    assert!(
        salida_carga.status.success(),
        "la primera carga del operador falló:\n{}",
        String::from_utf8_lossy(&salida_carga.stderr)
    );
    let renglones_b = un_conteo(
        &url_b,
        "SELECT count(*) FROM public.\"Renglon\" WHERE activo",
    );
    assert!(
        renglones_b >= 10_000,
        "el territorio B quedó con {renglones_b} renglones activos — la semilla REAL del pin tiene 16 847"
    );
    let version_b = un_valor(
        &url_b,
        "SELECT max(\"version\")::text FROM public.\"VersionBase\"",
    );
    let sha_b = un_valor(
        &url_b,
        &format!("SELECT \"sha256\" FROM public.\"VersionBase\" WHERE \"version\" = {version_b}"),
    );
    assert!(
        sha_b.len() == 64,
        "la fila de la versión {version_b} no trae el SHA-256 del archivo de la semilla"
    );
    println!(
        "✓ C2 operador: primera carga real en B (v{version_b}, {renglones_b} renglones, sha256 {sha_b:.16}…)"
    );

    // ---------- C3: EL EPOCH — la corrida que trae TODO ------------------------
    let r_carga = sync::sincronizar(&cfg_sync).expect("la corrida del epoch falló");
    let mut filas_esperadas = 0u64;
    for tabla in JERARQUIA {
        let en_a = un_conteo(
            &url_a,
            &format!("SELECT count(*) FROM public.\"{tabla}\" WHERE activo"),
        );
        let en_b = un_conteo(
            &url_b,
            &format!("SELECT count(*) FROM public.\"{tabla}\" WHERE activo"),
        );
        assert_eq!(
            en_a, en_b,
            "los conteos de {tabla} no coinciden entre A y B"
        );
        assert!(en_b > 0, "la tabla {tabla} llegó vacía");
        filas_esperadas += en_a;
        // EL SHA-256 CANÓNICO: la misma expresión SQL en ambos extremos —
        // el contenido viajó byte a byte (criterio: «conteos y SHA-256
        // coinciden»).
        let hash_a = hash_canonico(&url_a, tabla);
        let hash_b = hash_canonico(&url_b, tabla);
        assert!(
            !hash_a.is_empty() && hash_a == hash_b,
            "el hash canónico de {tabla} no coincide: A={hash_a} B={hash_b}"
        );
    }
    let version_a = un_valor(
        &url_a,
        "SELECT max(\"version\")::text FROM public.\"VersionBase\"",
    );
    assert_eq!(
        version_a, version_b,
        "la versión del catálogo no viajó completa"
    );
    let sha_a = un_valor(
        &url_a,
        &format!("SELECT \"sha256\" FROM public.\"VersionBase\" WHERE \"version\" = {version_b}"),
    );
    assert_eq!(
        sha_a, sha_b,
        "la fila de VersionBase no viajó con el SHA-256 del archivo de la semilla"
    );
    assert_eq!(
        r_carga.catalogo,
        Some(sync::ResultadoCatalogo::Cargada {
            version_base: version_b.parse().unwrap(),
            filas: filas_esperadas,
        }),
        "la corrida del epoch no reportó la primera carga con las filas del catálogo"
    );
    println!(
        "✓ C3 epoch: el catálogo ENTERO viajó ({filas_esperadas} filas, v{version_a}); conteos y SHA-256 coinciden en las cuatro tablas"
    );

    // ---------- C4: la segunda corrida — el diferencial resuelve ---------------
    let r_segunda = sync::sincronizar(&cfg_sync).expect("la segunda corrida falló");
    assert_eq!(
        r_segunda.catalogo,
        Some(sync::ResultadoCatalogo::AlDia {
            servidor: version_b.parse().unwrap()
        }),
        "la segunda corrida no dejó el catálogo «al día»"
    );
    println!("✓ C4 segunda corrida: catálogo «al día» (el diferencial resuelve solo)");

    // ---------- C5: el DELTA sobre la base cargada -----------------------------
    // El operador publica la versión 40 con UNA sección nueva (el mismo
    // gesto de S7, ahora sobre el catálogo real): la corrida siguiente trae
    // SOLO la novedad.
    sync_esquema::consultar(
        &url_b,
        "INSERT INTO public.\"VersionBase\" (\"version\", \"fecha\", \"descripcion\", \"sha256\") \
         VALUES (40, now(), 'Prueba E.5 — el delta sobre la base cargada', 'sha-de-prueba-e5-40')",
    )
    .expect("la versión 40 no se pudo publicar en el territorio");
    sync_esquema::consultar(
        &url_b,
        "INSERT INTO public.\"SobreGrupo\" (\"codigo\", \"descripcion\", \"orden\", \"versionBase\", \"activo\") \
         VALUES ('99', 'Sección de la versión 40 de prueba', 99, 40, true)",
    )
    .expect("la sección de la versión 40 no se pudo publicar");
    let r_delta = sync::sincronizar(&cfg_sync).expect("la corrida del delta falló");
    assert_eq!(
        r_delta.catalogo,
        Some(sync::ResultadoCatalogo::Actualizada {
            version_base: 40,
            novedades: 1,
        }),
        "el delta de la versión 40 no se reportó como «actualizada» con UNA novedad"
    );
    let seccion_en_a = un_conteo(
        &url_a,
        "SELECT count(*) FROM public.\"SobreGrupo\" WHERE \"codigo\" = '99'",
    );
    assert_eq!(seccion_en_a, 1, "la novedad de la versión 40 no llegó a A");
    println!("✓ C5 delta: la versión 40 viajó SOLO con su novedad (estado «actualizada», 1)");

    println!("\n✓ criterio PC-F-E.5: primera carga del catálogo — conteos y SHA-256 coinciden");
}

// =============================================================================
// LA CORRIDA OPERATIVA contra el Neon REAL del territorio (evidencia de
// PC-F-E.5, complementaria al criterio: el epoch de verdad — rustls + SCRAM
// contra el proyecto Neon «isla-juventud-db», con el catálogo v39 cargado
// por el operador). IGNORADA a propósito: exige la credencial del territorio
// por entorno (directriz 2: jamás en el repo) y NO corre en la CI — la
// ejecuta el agente o el propietario:
//
//   CONSTRUHUB_SYNC_NEON_URL='postgresql://…neon.tech/neondb?sslmode=require' \
//     cargo test -p construchub-orquestacion --test catalogo neon_real -- --ignored --nocapture
//
// QUÉ demuestra: la PRIMERA CORRIDA de un PC nuevo del territorio trae el
// catálogo ENTERO desde el Neon real (todo desde el epoch), los CONTEOS y
// el SHA-256 canónico coinciden contra el origen REAL (la misma expresión
// SQL en ambos extremos), y la segunda corrida queda «al día». El canal
// del catálogo es de SOLO LECTURA territorial: esta corrida no escribe
// NADA en el Neon del territorio (nada que limpiar — no como la de E.3).
// =============================================================================

/** El primer valor de una consulta contra el EXTREMO REMOTO (la puerta con
 *  TLS del sync — las verificaciones contra el Neon real van por aquí, no
 *  por la puerta local con guarda anti-Neon). */
fn un_valor_remoto(url: &str, sql: &str) -> String {
    sync_esquema::consultar_remota(url, sql)
        .unwrap_or_default()
        .first()
        .and_then(|fila| fila.first().cloned().flatten())
        .unwrap_or_default()
}

/** El conteo de una consulta contra el extremo remoto. */
fn un_conteo_remoto(url: &str, sql: &str) -> u64 {
    un_valor_remoto(url, sql).parse().unwrap_or(0)
}

/** El SHA-256 canónico de una tabla del catálogo EN EL EXTREMO REMOTO (la
 *  misma expresión de `hash_canonico`, por la puerta con TLS). */
/** El SHA-256 canónico de una tabla del catálogo EN EL EXTREMO REMOTO (la
 *  misma expresión de `hash_canonico`, por la puerta con TLS). */
fn hash_canonico_remoto(url: &str, tabla: &str) -> String {
    un_valor_remoto(
        url,
        &format!(
            "SELECT encode(sha256(convert_to(string_agg(to_jsonb(t)::text, \
             E'\\n' ORDER BY \"codigo\" COLLATE \"C\"), 'UTF8')), 'hex') \
             FROM public.\"{tabla}\" t WHERE t.activo"
        ),
    )
}

#[test]
#[ignore = "exige la credencial del territorio por entorno (ver cabecera)"]
fn neon_real_la_primera_carga_del_catalogo() {
    let neon_url = std::env::var("CONSTRUHUB_SYNC_NEON_URL")
        .expect("falta CONSTRUHUB_SYNC_NEON_URL (la credencial vive en el canal privado)");
    let raiz = comun::raiz_repo();
    let postgres = comun::localizar_postgres().expect("sin binarios de PostgreSQL");

    // El PC nuevo del territorio: clúster efímero + arranque completo (la
    // base nace migrada, sembrada, con el esquema sync y las tablas del
    // catálogo VACÍAS — el estado «sin-base» del contrato).
    let cluster = comun::ClusterEfimero::nuevo(&postgres).expect("no nació el clúster local");
    let url_local = cluster.url_con_base(BASE_TERRITORIO);
    let dir_config = comun::directorio_temporal("catalogo-neon-real");
    let mut cfg = Configuracion::nueva(&raiz, url_local.clone());
    cfg.config_dir = Some(dir_config);
    let runtime = arrancar(&cfg, &cancelacion_nueva())
        .expect("el arranque del PC nuevo del territorio falló");
    let cierre = runtime.detener();
    assert_eq!(
        (cierre.forma, cierre.codigo),
        (FormaCierre::Limpio, Some(0))
    );
    let sin_base = un_conteo(&url_local, "SELECT count(*) FROM public.\"VersionBase\"");
    assert_eq!(sin_base, 0, "el PC nuevo no nació sin catálogo");

    // LA CORRIDA: local ↔ el Neon real (rustls + SCRAM) — el epoch.
    let cfg_corrida = sync::ConfigSync {
        pg_url_local: url_local.clone(),
        pg_url_remota: neon_url.clone(),
        dir_adjuntos: None,
        cloudinary: None,
    };
    let resumen =
        sync::sincronizar(&cfg_corrida).expect("la corrida del epoch contra el Neon real falló");
    let version_neon: i64 = un_valor_remoto(
        &neon_url,
        "SELECT max(\"version\")::text FROM public.\"VersionBase\"",
    )
    .parse()
    .expect("el Neon real no publicó versión de catálogo");
    let Some(sync::ResultadoCatalogo::Cargada {
        version_base,
        filas,
    }) = resumen.catalogo
    else {
        panic!(
            "la primera corrida contra el Neon real no reportó «cargada»: {:?}",
            resumen.catalogo
        );
    };
    assert_eq!(
        version_base, version_neon,
        "la versión traída no es la del origen"
    );
    println!(
        "· corrida real: catálogo cargado a la v{version_base} ({filas} filas por rustls + SCRAM)"
    );

    // Los CONTEOS y el SHA-256 canónico contra el ORIGEN REAL (la misma
    // expresión SQL en ambos extremos — el patrón D.3 aplicado al origen).
    let mut suma = 0u64;
    for tabla in JERARQUIA {
        let en_local = un_conteo(
            &url_local,
            &format!("SELECT count(*) FROM public.\"{tabla}\" WHERE activo"),
        );
        let en_neon = un_conteo_remoto(
            &neon_url,
            &format!("SELECT count(*) FROM public.\"{tabla}\" WHERE activo"),
        );
        assert_eq!(
            en_local, en_neon,
            "los conteos de {tabla} no coinciden con el Neon real"
        );
        suma += en_local;
        let hash_local = hash_canonico(&url_local, tabla);
        let hash_neon = hash_canonico_remoto(&neon_url, tabla);
        assert!(
            !hash_local.is_empty() && hash_local == hash_neon,
            "el hash canónico de {tabla} no coincide con el Neon real"
        );
    }
    assert_eq!(
        filas, suma,
        "las filas reportadas no son las del catálogo viajado"
    );
    let sha_local = un_valor(
        &url_local,
        &format!(
            "SELECT \"sha256\" FROM public.\"VersionBase\" WHERE \"version\" = {version_neon}"
        ),
    );
    let sha_neon = un_valor_remoto(
        &neon_url,
        &format!(
            "SELECT \"sha256\" FROM public.\"VersionBase\" WHERE \"version\" = {version_neon}"
        ),
    );
    assert_eq!(
        sha_local, sha_neon,
        "la fila de la versión no viajó con el SHA-256 de la semilla"
    );
    let recorte = &sha_local[..16.min(sha_local.len())];
    println!(
        "✓ conteos y SHA-256 canónico coinciden con el Neon real ({suma} filas, sha256 {recorte}…)"
    );

    // La segunda corrida: «al día» — el diferencial resuelve contra el
    // origen real.
    let segunda =
        sync::sincronizar(&cfg_corrida).expect("la segunda corrida contra el Neon real falló");
    assert_eq!(
        segunda.catalogo,
        Some(sync::ResultadoCatalogo::AlDia {
            servidor: version_neon
        }),
        "la segunda corrida no quedó «al día» contra el origen real"
    );
    println!("✓ segunda corrida: catálogo «al día» contra el Neon real (nada que limpiar — el canal es de solo lectura)");
}
