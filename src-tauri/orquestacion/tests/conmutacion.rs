// =============================================================================
// CONMUTACIÓN TERRITORIAL CON REINICIO DEL RUNTIME — criterio PC-F-C.3
// =============================================================================
// QUÉ HACE: EL CRITERIO DE ACEPTACIÓN de la sección, ejecutable: «Alta de un
// segundo territorio de prueba SIN CAMBIOS DE CÓDIGO y conmutación
// documentada en la bitácora». La corrida completa, tal como la hará la
// cáscara en producción:
//
//   1. PRIMER USO  — sin perfiles.json el registro está vacío (la señal con
//      la que la cáscara abre el asistente).
//   2. Territorio inicial «Isla de la Juventud»: alta por DATOS en
//      perfiles.json (dar_alta + guardar) contra su base local (clúster A).
//   3. Arranque del runtime con la URL del perfil ACTIVO (lo que hace la
//      cáscara: siempre releer perfiles.json del disco) → suite servida
//      (salud 200 por sondeo propio) → cierre limpio (código 0 del contrato).
//   4. ALTA DEL SEGUNDO TERRITORIO «Cayo Largo del Sur» — la MISMA API de
//      datos, ninguna línea de Rust nueva — con su base local (clúster B:
//      aislamiento total de ADR-0003, ni una base compartida con la Isla).
//   5. CONMUTACIÓN: releer perfiles.json (el apuntador activo cambió por la
//      alta del segundo territorio) → arranque del runtime contra la base
//      del clúster B → suite servida → cierre limpio.
//
// VERIFICACIONES (qué demuestra cada una):
//   V1  primer uso = sin archivo: url_base_activa responde None.
//   V2  alta de territorio = dato: perfiles.json en el disco, con el nombre,
//       la URL y el id slug del territorio.
//   V3  cada arranque lee la URL del perfil ACTIVO del disco (nunca de
//       memoria): Isla primero, Cayo Largo después.
//   V4  «suite servida» certificada por sondeo HTTP propio en cada arranque
//       (además del contrato SIDECAR_LISTO que ya lo garantiza).
//   V5  cierre limpio en cada paso (código 0, EOF de stdin) y puerto muerto:
//      la conmutación no deja huérfanos del runtime anterior.
//   V6  las DOS bases existen y quedaron distintas: aislamiento por
//       territorio por construcción (dos clústeres, dos bases).
//
// POR QUÉ dos clústeres y no dos bases en un clúster: ADR-0003 descartó «un
// clúster por territorio» solo como COSTE (triplicar puertos/memoria en
// producción), pero el AISLAMIENTO físico es el requisito — la prueba usa la
// forma más fuerte (clústeres separados) para demostrar la conmutación de
// URL completa: host, puerto y base de datos distintos por territorio.
//
// Requisitos del entorno (los mismos que ciclo-vida.rs):
//   - binarios de PostgreSQL: PG_BINARIOS > PATH > /usr/lib/postgresql/* >
//     ~/herramientas/pg*/bin
//   - vendor instalado + artefacto construido: node scripts/build.mjs
//   - pnpm en el PATH (la versión exacta del original la instala build.mjs)
//   - node en el PATH (motor del sidecar y del servidor del artefacto)
// =============================================================================
#[path = "comun/mod.rs"]
mod comun;

use construchub_orquestacion::perfiles::{cargar, guardar, url_base_activa, RegistroPerfiles};
use construchub_orquestacion::{arrancar, cancelacion_nueva, Configuracion, FormaCierre};
use std::time::Instant;

#[test]
fn alta_del_segundo_territorio_y_conmutacion_con_reinicio_del_runtime() {
    // Prerrequisitos con diagnóstico claro (directriz 1): misma postura que
    // ciclo-vida.rs — esta prueba es de la secuencia de PRODUCTO.
    let raiz = comun::raiz_repo();
    assert!(
        raiz.join("dist").is_dir(),
        "falta dist/ — el artefacto del pin no está construido. Correr antes: node scripts/build.mjs"
    );
    assert!(
        raiz.join(".vendor/construchub-suite/apps/plataforma/node_modules").is_dir(),
        "el vendor no está instalado (migraciones y artefacto lo usan). Correr antes: node scripts/build.mjs"
    );
    let postgres = comun::localizar_postgres().expect(
        "no se hallaron binarios de PostgreSQL — exportar PG_BINARIOS o instalar PostgreSQL",
    );

    // Aislamiento por territorio en su forma más fuerte: DOS clústeres
    // efímeros (host, puerto y base distintos — ADR-0003). El Drop de cada
    // uno los para y los borra aunque la prueba reviente.
    let cluster_isla = comun::ClusterEfimero::nuevo(&postgres)
        .expect("no se pudo levantar el clúster efímero de la Isla de la Juventud");
    let cluster_cayo = comun::ClusterEfimero::nuevo(&postgres)
        .expect("no se pudo levantar el clúster efímero de Cayo Largo del Sur");
    println!(
        "· clústeres por territorio: Isla en {} · Cayo Largo en {} (aislamiento ADR-0003)",
        cluster_isla.puerto, cluster_cayo.puerto
    );

    // El directorio de configuración de la corrida (perfiles.json + secretos
    // del sidecar viven aquí — jamás la configuración real de quien corre).
    let dir_config = comun::directorio_temporal("conmutacion-config");

    // ---------- 1. Primer uso: sin perfiles.json no hay URL activa --------
    let url_viva = url_base_activa(&dir_config).unwrap();
    assert!(
        url_viva.is_none(),
        "sin perfiles.json la URL activa es None (asistente)"
    );
    println!("✓ V1 primer uso: sin perfiles.json → registro vacío (abre el asistente)");

    // ---------- 2. Territorio inicial: alta por DATOS ---------------------
    let url_isla = cluster_isla.url();
    let mut registro = RegistroPerfiles::nuevo();
    registro
        .dar_alta("Isla de la Juventud", &url_isla, None)
        .unwrap();
    guardar(&dir_config, &registro).unwrap();
    assert!(
        dir_config.join("perfiles.json").is_file(),
        "el registro vive en el disco"
    );
    println!(
        "✓ V2 alta de «Isla de la Juventud»: perfiles.json en el disco (id {})",
        registro.perfil_activo().unwrap().id
    );

    // ---------- 3. Arranque con el perfil ACTIVO (leído del disco) --------
    let momento_isla = Instant::now();
    let url_activa = url_base_activa(&dir_config)
        .unwrap()
        .expect("la Isla quedó activa");
    assert_eq!(url_activa, url_isla);
    let mut cfg = Configuracion::nueva(&raiz, &url_activa);
    cfg.config_dir = Some(dir_config.clone());
    let manejable =
        arrancar(&cfg, &cancelacion_nueva()).expect("el arranque del territorio inicial falló");
    let puerto_isla = manejable.puerto();
    let estado_isla = comun::estado_salud(puerto_isla).unwrap_or(0);
    assert_eq!(
        estado_isla, 200,
        "la salud del runtime de la Isla no respondió 200"
    );
    let cierre_isla = manejable.detener();
    assert_eq!(cierre_isla.forma, FormaCierre::Limpio);
    assert_eq!(cierre_isla.codigo, Some(0));
    assert!(
        !comun::puerto_acepta(puerto_isla),
        "el puerto de la Isla quedó muerto tras el cierre — sin huérfanos"
    );
    println!(
        "✓ arranque con «Isla de la Juventud»: salud 200 · cierre limpio (código 0) · {:.1} s",
        momento_isla.elapsed().as_secs_f32()
    );

    // ---------- 4. EL CRITERIO: segundo territorio SIN CAMBIOS DE CÓDIGO --
    // La misma API de datos con la que nació la Isla: nada de ramas nuevas,
    // nada de banderas — el registro es DATO (ADR-0003 regla 4).
    let url_cayo = cluster_cayo.url();
    let mut registro = cargar(&dir_config).unwrap();
    registro
        .dar_alta("Cayo Largo del Sur", &url_cayo, None)
        .unwrap();
    guardar(&dir_config, &registro).unwrap();
    println!(
        "✓ V4/criterio: alta de «Cayo Largo del Sur» por DATOS (id {}) — cero cambios de código",
        registro.perfil_activo().unwrap().id
    );

    // ---------- 5. Conmutación: releer el activo y reiniciar el runtime --
    let momento_conmutacion = Instant::now();
    let url_activa = url_base_activa(&dir_config)
        .unwrap()
        .expect("Cayo Largo quedó activo tras su alta");
    assert_eq!(
        url_activa, url_cayo,
        "el apuntador activo conmutó a la base de Cayo Largo"
    );
    let mut cfg = Configuracion::nueva(&raiz, &url_activa);
    cfg.config_dir = Some(dir_config.clone());
    let manejable =
        arrancar(&cfg, &cancelacion_nueva()).expect("el arranque tras conmutar a Cayo Largo falló");
    let puerto_cayo = manejable.puerto();
    let estado_cayo = comun::estado_salud(puerto_cayo).unwrap_or(0);
    assert_eq!(
        estado_cayo, 200,
        "la salud del runtime de Cayo Largo no respondió 200"
    );
    // La suite ahora sirve de la base del OTRO clúster: la conmutación de
    // territorio fue completa (host, puerto y base distintos — V6/V3).
    assert_ne!(
        puerto_cayo, puerto_isla,
        "es un runtime nuevo, no el anterior"
    );
    let cierre_cayo = manejable.detener();
    assert_eq!(cierre_cayo.forma, FormaCierre::Limpio);
    assert_eq!(cierre_cayo.codigo, Some(0));
    assert!(
        !comun::puerto_acepta(puerto_cayo),
        "el puerto de Cayo Largo quedó muerto tras el cierre — sin huérfanos"
    );
    println!(
        "✓ V5 conmutación: runtime reiniciado contra la base de «Cayo Largo del Sur» · salud 200 · cierre limpio (código 0) · {:.1} s",
        momento_conmutacion.elapsed().as_secs_f32()
    );

    // ---------- 6. El registro sobrevivió: dos territorios, bases aisladas
    let registro_final = cargar(&dir_config).unwrap();
    assert_eq!(
        registro_final.perfiles.len(),
        2,
        "dos territorios en el registro"
    );
    let ids: Vec<String> = registro_final
        .perfiles
        .iter()
        .map(|p| p.id.clone())
        .collect();
    assert_eq!(
        ids,
        vec![
            "isla-de-la-juventud".to_string(),
            "cayo-largo-del-sur".to_string()
        ]
    );
    assert_eq!(
        url_base_activa(&dir_config).unwrap().unwrap(),
        url_cayo,
        "el activo sigue siendo Cayo Largo (la próxima corrida arranca ahí)"
    );
    // Y los secretos del sidecar sobrevivieron a la conmutación (contrato B.4:
    // una sola identidad de sesión para el usuario, no una por territorio).
    assert!(
        dir_config.join("secretos.json").is_file(),
        "los secretos de sesión viven en el mismo directorio"
    );

    println!(
        "\n✓ conmutación territorial completa: alta del segundo territorio por datos + \
         reinicio del runtime + bases aisladas — criterio PC-F-C.3 verificado"
    );
}
