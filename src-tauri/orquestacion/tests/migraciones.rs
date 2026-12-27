// =============================================================================
// PRIMER ARRANQUE POR PERFIL CON MIGRACIONES IDEMPOTENTES — criterio PC-F-D.1
// =============================================================================
// QUÉ HACE: EL CRITERIO DE ACEPTACIÓN de la sección, ejecutable: «Segundo
// arranque no re-aplica nada; bitácora con evidencia». Corre la secuencia de
// PRODUCTO del motor contra la SUITE REAL del pin, con la base de un
// TERRITORIO propio («isla_juventud» — una base con NOMBRE propio que NO
// existe al empezar; hasta C.2/C.3 las pruebas corrían contra la base de
// mantenimiento «postgres» del clúster, que el producto jamás usaría como
// base de territorio):
//
//   V1 PRIMER ARRANQUE: la base del territorio NACE (CREATE DATABASE del
//      motor contra la base de mantenimiento — el 42P04 no existe todavía) y
//      las migraciones del original se aplican por PRIMERA VEZ (pnpm exec
//      prisma migrate deploy del vendor del pin — ADR-0004). Ambas cosas
//      quedan pintadas en el registro del arranque con SU línea exacta.
//   V2 SEGUNDO ARRANQUE (la MISMA URL del perfil — el usuario que abre la
//      app dos veces): la base ya existía (42P04 tratado como «ya estaba»,
//      sin error) y la tabla _prisma_migrations de la BASE registra TODAS
//      las migraciones que trae el disco: el motor NO lanza pnpm ni toca
//      migración alguna. EL CRITERIO, literal.
//   V3 el segundo arranque no re-aplica NADA: ni la línea del deploy de
//      primera vez ni rastro de re-creación de base aparecen en SU registro.
//   V4 la idempotencia no rompe el ciclo de C.2: ambos arranques sirven la
//      suite (salud 200 en /gestion/api/health) y cierran limpio (código 0).
//
// POR QUÉ la verdad se lee del REGISTRO del arranque y no de un marcador al
// lado de perfiles.json: porque esa es la decisión de la sección — el motor
// consulta la tabla _prisma_migrations de la base (la verdad única que el
// propio prisma deja) y pinta «ya estaban aplicadas (N/N) — no re-aplica
// nada» SOLO cuando la base dice que no falta ninguna. La línea del registro
// ES la evidencia del criterio; esta prueba la exige con el conteo EXACTO
// (N = las migraciones que trae el vendor del pin, contadas del disco).
//
// Requisitos del entorno (los mismos que ciclo-vida/conmutación):
//   - binarios de PostgreSQL: PG_BINARIOS > PATH > /usr/lib/postgresql/* >
//     ~/herramientas/pg*/bin
//   - vendor instalado + artefacto construido: node scripts/build.mjs
//   - pnpm en el PATH (la versión exacta del original la instala build.mjs)
//   - node en el PATH (motor del sidecar y del servidor del artefacto)
// =============================================================================
#[path = "comun/mod.rs"]
mod comun;

use construchub_orquestacion::{arrancar, cancelacion_nueva, Configuracion, FormaCierre};
use std::path::Path;

/// La base del territorio de la prueba: el primer perfil real del producto
/// («Isla de la Juventud» — ADR-0003) en la forma que usará perfiles.json.
const BASE_TERRITORIO: &str = "isla_juventud";

/// Cuenta las migraciones que trae el VENDOR del pin (los DIRECTORIOS de
/// apps/plataforma/prisma/migrations — la MISMA regla con que el motor las
/// lista): el número exacto que las líneas del registro deben reportar.
fn contar_migraciones_del_vendor(raiz: &Path) -> usize {
    let carpeta = raiz
        .join(".vendor")
        .join("construchub-suite")
        .join("apps")
        .join("plataforma")
        .join("prisma")
        .join("migrations");
    std::fs::read_dir(&carpeta)
        .expect("no se pudo leer el árbol de migraciones del vendor")
        .filter_map(|entrada| entrada.ok())
        .filter(|entrada| {
            entrada
                .metadata()
                .map(|meta| meta.is_dir())
                .unwrap_or(false)
        })
        .count()
}

#[test]
fn el_segundo_arranque_no_reaplica_nada() {
    // Prerrequisitos con diagnóstico claro (directriz 1): la secuencia de
    // PRODUCTO necesita el entorno completo de la fase B (artefacto + vendor).
    let raiz = comun::raiz_repo();
    assert!(
        raiz.join("dist").is_dir(),
        "falta dist/ — el artefacto del pin no está construido. Correr antes: node scripts/build.mjs"
    );
    assert!(
        raiz.join(".vendor/construchub-suite/apps/plataforma/node_modules").is_dir(),
        "el vendor no está instalado (las migraciones corren desde él). Correr antes: node scripts/build.mjs"
    );
    let postgres = comun::localizar_postgres().expect(
        "no se hallaron binarios de PostgreSQL — exportar PG_BINARIOS o instalar PostgreSQL",
    );

    // La base del territorio NO existe al empezar: el clúster efímero nace
    // solo con sus bases de fábrica (postgres/template0/template1).
    let cluster = comun::ClusterEfimero::nuevo(&postgres)
        .expect("no se pudo levantar el clúster efímero de PostgreSQL");
    println!(
        "· clúster efímero: puerto {} · base del territorio «{BASE_TERRITORIO}» (aún inexistente)",
        cluster.puerto
    );

    let total = contar_migraciones_del_vendor(&raiz);
    println!("· migraciones que trae el vendor del pin: {total}");

    // Un directorio de configuración para los dos arranques (los secretos de
    // sesión se generan en el primero y se reutilizan en el segundo — B.4).
    let dir_config = comun::directorio_temporal("migraciones-config");
    let url = cluster.url_con_base(BASE_TERRITORIO);

    // ---------- V1: PRIMER ARRANQUE — la base nace y se migra -----------
    let mut cfg = Configuracion::nueva(&raiz, url.clone());
    cfg.config_dir = Some(dir_config.clone());
    let manejable = arrancar(&cfg, &cancelacion_nueva())
        .expect("el primer arranque (crear base + migrar) falló");
    let registro: Vec<String> = manejable.registro_reciente(60);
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
    let creada = linea(&format!(
        "base del territorio «{BASE_TERRITORIO}» creada (primer arranque del perfil)"
    ));
    let migrada = linea(&format!(
        "migraciones del original aplicadas (primera vez: {total})"
    ));
    println!("  ✓ V1 primer arranque: {creada}");
    println!("  ✓ V1 primer arranque: {migrada}");
    // V4 (primera mitad): suite servida y cierre limpio también hoy.
    assert_eq!(
        comun::estado_salud(manejable.puerto()).unwrap_or(0),
        200,
        "el primer arranque no dejó la suite servida (salud ≠ 200)"
    );
    let cierre = manejable.detener();
    assert_eq!(
        (cierre.forma, cierre.codigo),
        (FormaCierre::Limpio, Some(0)),
        "el cierre del primer arranque no fue limpio"
    );

    // ---------- V2/V3: SEGUNDO ARRANQUE — no re-aplica NADA --------------
    // La MISMA URL del perfil: el caso del usuario que abre la app dos
    // veces. Nada de bases nuevas ni re-creación: la base ya existía.
    let manejable = arrancar(&cfg, &cancelacion_nueva()).expect("el segundo arranque falló");
    let registro: Vec<String> = manejable.registro_reciente(60);
    let linea = |texto: &str| {
        registro
            .iter()
            .find(|linea| linea.contains(texto))
            .cloned()
            .unwrap_or_else(|| {
                panic!(
                    "el segundo arranque debió pintar: «{texto}» — registro:\n{}",
                    registro.join("\n")
                )
            })
    };
    let existia = linea(&format!(
        "base del territorio «{BASE_TERRITORIO}» ya existía"
    ));
    // EL CRITERIO, con el conteo exacto contra la base: N/N registradas.
    let al_dia = linea(&format!(
        "migraciones ya estaban aplicadas ({total}/{total})"
    ));
    let sin_prisma = linea("no re-aplica nada");
    assert!(
        sin_prisma.contains("sin tocar prisma"),
        "la línea de evidencia debe decir que no se tocó prisma: {sin_prisma}"
    );
    println!("  ✓ V2 segundo arranque: {existia}");
    println!("  ✓ V2 segundo arranque: {al_dia}");
    // V3 — ni rastro de primera vez ni de re-creación en ESTE arranque.
    assert!(
        registro.iter().all(|linea| !linea.contains("primera vez")),
        "el segundo arranque re-aplicó migraciones — registro:\n{}",
        registro.join("\n")
    );
    assert!(
        registro
            .iter()
            .all(|linea| !linea.contains("creada (primer arranque")),
        "el segundo arranque re-creó la base — registro:\n{}",
        registro.join("\n")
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

    println!(
        "\n✓ primer arranque por perfil verificado: la base «{BASE_TERRITORIO}» nace y se migra \
         ({total} del pin); el SEGUNDO arranque no re-aplica nada ({total}/{total} ya en la base, \
         sin tocar prisma) y ambos sirven la suite — criterio PC-F-D.1"
    );
}
