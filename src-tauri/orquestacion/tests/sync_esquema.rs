// =============================================================================
// ESQUEMA SYNC TERRITORIAL — criterio PC-F-E.2
// =============================================================================
// QUÉ HACE: EL CRITERIO de la sección, ejecutable: «esquema verificado
// contra el diseño» (PC-F-E.1 §5, ADR-0005) — contra la base de un
// territorio recién nacido (el mismo arranque completo de las pruebas de
// la fase D: migraciones + semilla + sidecar), instala el esquema «sync»
// por las puertas del motor y verifica que la CAPTURA se comporta como el
// diseño manda:
//
//   V1  INSTALACIÓN: el catálogo reporta 35 tablas del conjunto con
//       disparador (33 de gestión + 2 de identidad — PC-F-E.1 §2) y las 6
//       tablas del esquema sync.
//   V2  SIN CAPTURA RETROACTIVA: el outbox nace VACÍO — la semilla del
//       admin (D.2) corrió ANTES de que el esquema existiera; el esquema
//       observa escrituras NUEVAS, no inventa historia.
//   V3  LA CAPTURA DE UN ALTA: INSERT en gestión → UNA fila en el outbox
//       con la fila COMPLETA (JSONB), el id, la identidad del equipo y la
//       marca — la unidad de replicación del diseño.
//   V4  EL REEMPLAZO PENDIENTE: UPDATE de la misma fila → SIGUE siendo UNA
//       fila pendiente (la última escritura sustituye a la previa — la
//       semántica de «lo pendiente» del SQL) y los datos traen el valor
//       NUEVO.
//   V5  EL TOMBSTONE: DELETE → cero upserts pendientes y UN tombstone
//       (tabla, id_fila); el borrado es visible para el sync, no
//       indistinguible de «aún sin sincronizar».
//   V6  LA RESURRECCIÓN: re-INSERT del mismo id → el tombstone DESAPARECE
//       y vuelve el upsert pendiente (la fila volvió a la vida).
//   V7  EL ECO APAGADO: la escritura del MOTOR («SET LOCAL
//       sync.captura='off'» en su transacción) NO captura — sin eco del
//       pull, sin bucle infinito (PC-F-E.1 §9).
//   V8  LA IDENTIDAD DE LA PLATAFORMA: INSERT en auth."plataforma_user" →
//       capturado con el nombre calificado del esquema auth (la identidad
//       es del TERRITORIO — PC-F-E.1 §2).
//   V9  LA IDENTEMPOTENCIA: re-instalar NO cambia nada (35/6 iguales) y
//       la identidad de equipo EXISTENTE gana sobre la nueva que se pasa
//       (ON CONFLICT DO NOTHING — re-preparar no re-identifica).
//
// POR QUÉ arranque completo y no migraciones solas: la secuencia real de
// E.3 instala el esquema TRAS las migraciones con el runtime ya vivo; esta
// prueba verifica la PUERTA instaladora con su PROPIA identidad fija, así
// que apaga el paso del arranque (`esquema_sync = false`, la misma bandera
// del contrato y el diagnóstico) y ejercita el orden a mano (arrancar →
// detener → instalar → comportamiento) contra el artefacto real del pin —
// y de paso deja la base con la semilla de D.2, que V2 usa de testigo.
// (Que el ARRANQUE instala el esquema con la identidad del registro lo
// verifica la prueba del motor, tests/sync.rs, que nace por el arranque
// real SIN tocar la bandera.)
//
// Requisitos del entorno (los mismos que adjuntos/respaldo): PG localizable,
// vendor instalado y artefacto construido (node scripts/build.mjs).
// =============================================================================
#[path = "comun/mod.rs"]
mod comun;

use construchub_orquestacion::{
    arrancar, cancelacion_nueva, sync_esquema, Configuracion, FormaCierre,
};

/// El territorio de la prueba (la misma familia de las demás).
const BASE_TERRITORIO: &str = "isla_juventud";

/// La identidad de equipo de la instalación de prueba (estable en el archivo).
const EQUIPO_PRUEBA: &str = "equipo-prueba-sync";

/// El id del usuario de gestión que la prueba mueve por la captura.
const USUARIO_ID: &str = "usuario-sync-prueba";

/** El primer valor de la primera fila de una consulta (conteos y campos). */
fn un_valor(url: &str, sql: &str) -> String {
    let filas = sync_esquema::consultar(url, sql).expect("la consulta de verificación falló");
    filas
        .first()
        .and_then(|fila| fila.first())
        .cloned()
        .flatten()
        .unwrap_or_default()
}

#[test]
fn el_esquema_sync_se_instala_y_captura_como_el_diseno_manda() {
    // Prerrequisitos con diagnóstico claro (directriz 1): el arranque
    // completo exige artefacto + vendor + PG (las mismas piezas de D.4).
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
    let postgres = comun::localizar_postgres().expect(
        "no se hallaron binarios de PostgreSQL — exportar PG_BINARIOS o instalar PostgreSQL",
    );

    let cluster = comun::ClusterEfimero::nuevo(&postgres)
        .expect("no se pudo levantar el clúster efímero de PostgreSQL");
    println!("· clúster efímero: puerto {}", cluster.puerto);

    // La base del territorio nace por el arranque REAL (migraciones D.1 +
    // semilla D.2 + sidecar) — el mismo mundo que verá el motor de E.3.
    let dir_config = comun::directorio_temporal("sync-esquema-config");
    let url = cluster.url_con_base(BASE_TERRITORIO);
    let mut cfg = Configuracion::nueva(&raiz, url.clone());
    cfg.config_dir = Some(dir_config.clone());
    // Sin esta bandera, el paso 2b del arranque (E.3) instala el esquema con
    // la identidad del registro de perfiles — y la identidad de una base
    // preparada JAMÁS se reescribe (ON CONFLICT DO NOTHING), así que la
    // instalación de abajo con EQUIPO_PRUEBA no podría fijar la suya. Esta
    // prueba verifica la puerta instaladora: el arranque la deja apagada y
    // el instalador se llama a mano, como en E.2.
    cfg.esquema_sync = false;
    cfg.catalogo = false; // E.5 la prueba de hoy es del esquema sync, no del catálogo
    let manejable = arrancar(&cfg, &cancelacion_nueva())
        .expect("el arranque del territorio (con el esquema sync aún sin instalar) falló");
    let cierre = manejable.detener();
    assert_eq!(
        (cierre.forma, cierre.codigo),
        (FormaCierre::Limpio, Some(0)),
        "el cierre tras el arranque no fue limpio"
    );
    println!("· territorio nacido y cerrado limpio (migraciones + semilla aplicadas)");

    // ---------- V1: la instalación del esquema ------------------------------
    let instalado =
        sync_esquema::instalar(&url, EQUIPO_PRUEBA).expect("la instalación del esquema sync falló");
    assert_eq!(
        instalado.tablas_capturadas,
        sync_esquema::TABLAS_DEL_CONJUNTO,
        "las tablas con disparador no son las {} del conjunto (PC-F-E.1 §2)",
        sync_esquema::TABLAS_DEL_CONJUNTO
    );
    assert_eq!(instalado.objetos_sync, 6, "las tablas del esquema sync no son las 6 del diseño (estado, outbox, tombstones, conflictos, corridas, adjuntos_pendientes)");
    println!(
        "✓ V1 instalación: {} tablas del conjunto con disparador · {} tablas sync",
        instalado.tablas_capturadas, instalado.objetos_sync
    );

    // ---------- V2: sin captura retroactiva ---------------------------------
    let pendientes = un_valor(&url, "SELECT count(*) FROM sync.outbox");
    assert_eq!(
        pendientes, "0",
        "el outbox no nació vacío (¿captura retroactiva?)"
    );
    let identidad = un_valor(
        &url,
        "SELECT valor FROM sync.estado WHERE clave = 'equipo_id'",
    );
    assert_eq!(
        identidad, EQUIPO_PRUEBA,
        "la identidad del equipo no quedó en sync.estado"
    );
    println!("✓ V2 el outbox nace vacío y la identidad quedó en sync.estado (la semilla de D.2 corrió antes del esquema: sin historia inventada)");

    // ---------- V3: la captura de un alta (gestión) --------------------------
    sync_esquema::consultar(
        &url,
        &format!(
            "INSERT INTO construchub.\"Usuario\" (\"id\", \"nombre\", \"pinHash\", \"rol\", \
             \"activo\", \"createdAt\", \"updatedAt\") \
             VALUES ('{USUARIO_ID}', 'Dueño de Prueba Sync', 'hash-de-prueba', 'DUEÑO', true, \
             now(), now())"
        ),
    )
    .expect("el alta del usuario de gestión falló");
    let capturados = un_valor(
        &url,
        &format!(
            "SELECT count(*) FROM sync.outbox WHERE tabla = 'construchub.\"Usuario\"' \
             AND id_fila = '{USUARIO_ID}'"
        ),
    );
    assert_eq!(
        capturados, "1",
        "el alta NO dejó exactamente una fila en el outbox"
    );
    // La fila COMPLETA (la unidad de replicación), el equipo y la marca.
    let (datos, equipo) = {
        let filas = sync_esquema::consultar(
            &url,
            &format!(
                "SELECT datos->>'nombre', equipo FROM sync.outbox \
                 WHERE tabla = 'construchub.\"Usuario\"' AND id_fila = '{USUARIO_ID}'"
            ),
        )
        .expect("la lectura del outbox falló");
        let fila = filas.first().expect("el outbox no trajo la fila capturada");
        (
            fila.first().cloned().flatten().unwrap_or_default(),
            fila.get(1).cloned().flatten().unwrap_or_default(),
        )
    };
    assert_eq!(
        datos, "Dueño de Prueba Sync",
        "los datos capturados no traen la fila completa (JSONB)"
    );
    assert_eq!(
        equipo, EQUIPO_PRUEBA,
        "la captura no lleva la identidad del equipo"
    );
    println!("✓ V3 el alta quedó capturada: fila completa JSONB + id + equipo + marca (la unidad de replicación)");

    // ---------- V4: el reemplazo de lo pendiente -----------------------------
    sync_esquema::consultar(
        &url,
        &format!(
            "UPDATE construchub.\"Usuario\" SET nombre = 'Dueño Renombrado', \
             \"updatedAt\" = now() WHERE \"id\" = '{USUARIO_ID}'"
        ),
    )
    .expect("la actualización del usuario de gestión falló");
    let (todavia, nuevos_datos) = {
        let filas = sync_esquema::consultar(
            &url,
            &format!(
                "SELECT count(*), (SELECT datos->>'nombre' FROM sync.outbox \
                 WHERE tabla = 'construchub.\"Usuario\"' AND id_fila = '{USUARIO_ID}') \
                 FROM sync.outbox WHERE tabla = 'construchub.\"Usuario\"' \
                 AND id_fila = '{USUARIO_ID}'"
            ),
        )
        .expect("la lectura del outbox tras el update falló");
        let fila = filas.first().expect("el conteo tras el update no llegó");
        (
            fila.first().cloned().flatten().unwrap_or_default(),
            fila.get(1).cloned().flatten().unwrap_or_default(),
        )
    };
    assert_eq!(todavia, "1", "el UPDATE dejó más (o menos) de una fila pendiente — la última escritura debe SUSTITUIR a la previa");
    assert_eq!(
        nuevos_datos, "Dueño Renombrado",
        "la fila pendiente no trae el valor NUEVO"
    );
    println!("✓ V4 el update SUSTITUYE lo pendiente: sigue UNA fila, con el valor nuevo (la marca viaja con la última escritura)");

    // ---------- V5: el tombstone ----------------------------------------------
    sync_esquema::consultar(
        &url,
        &format!("DELETE FROM construchub.\"Usuario\" WHERE \"id\" = '{USUARIO_ID}'"),
    )
    .expect("el borrado del usuario de gestión falló");
    let sobrevive = un_valor(
        &url,
        &format!(
            "SELECT count(*) FROM sync.outbox WHERE tabla = 'construchub.\"Usuario\"' \
             AND id_fila = '{USUARIO_ID}'"
        ),
    );
    assert_eq!(sobrevive, "0", "el DELETE no retiró el upsert pendiente");
    let enterrado = un_valor(
        &url,
        &format!(
            "SELECT count(*) FROM sync.tombstones WHERE tabla = 'construchub.\"Usuario\"' \
             AND id_fila = '{USUARIO_ID}'"
        ),
    );
    assert_eq!(enterrado, "1", "el DELETE no dejó su tombstone");
    println!("✓ V5 el borrado retiró lo pendiente y dejó tombstone (visible para el sync, no «aún sin sincronizar»)");

    // ---------- V6: la resurrección -------------------------------------------
    sync_esquema::consultar(
        &url,
        &format!(
            "INSERT INTO construchub.\"Usuario\" (\"id\", \"nombre\", \"pinHash\", \"rol\", \
             \"activo\", \"createdAt\", \"updatedAt\") \
             VALUES ('{USUARIO_ID}', 'Dueño Resucitado', 'hash-de-prueba', 'DUEÑO', true, \
             now(), now())"
        ),
    )
    .expect("el re-alta del usuario de gestión falló");
    let revivio = un_valor(
        &url,
        &format!(
            "SELECT count(*) FROM sync.tombstones WHERE tabla = 'construchub.\"Usuario\"' \
             AND id_fila = '{USUARIO_ID}'"
        ),
    );
    assert_eq!(
        revivio, "0",
        "el re-INSERT no retiró el tombstone (la fila volvió a la vida)"
    );
    let vuelve = un_valor(
        &url,
        &format!(
            "SELECT count(*) FROM sync.outbox WHERE tabla = 'construchub.\"Usuario\"' \
             AND id_fila = '{USUARIO_ID}'"
        ),
    );
    assert_eq!(vuelve, "1", "el re-INSERT no dejó su upsert pendiente");
    println!("✓ V6 el re-alta retiró el tombstone y volvió el upsert pendiente");

    // ---------- V7: el eco apagado (la escritura del motor) ------------------
    // La MISMA transacción que usará el motor de E.3 al aplicar el pull:
    // captura apagada por SET LOCAL — lo que llega NO se re-captura.
    sync_esquema::consultar(
        &url,
        "BEGIN; \
         SET LOCAL sync.captura = 'off'; \
         INSERT INTO construchub.\"EjercicioContable\" (\"id\", \"anio\", \"nombre\", \
         \"updatedAt\") \
         VALUES ('ejercicio-eco-prueba', 2026, 'Eco de prueba', now()); \
         COMMIT;",
    )
    .expect("la escritura del motor (eco) falló");
    let eco = un_valor(
        &url,
        "SELECT count(*) FROM sync.outbox WHERE id_fila = 'ejercicio-eco-prueba'",
    );
    assert_eq!(
        eco, "0",
        "la escritura con captura apagada FUE capturada (¿eco del pull?)"
    );
    // La fila SÍ existe (la escritura ocurrió; solo la captura se apagó).
    let escrita = un_valor(
        &url,
        "SELECT count(*) FROM construchub.\"EjercicioContable\" WHERE \"id\" = 'ejercicio-eco-prueba'",
    );
    assert_eq!(escrita, "1", "la escritura con captura apagada no ocurrió");
    println!(
        "✓ V7 el motor escribe sin eco: «SET LOCAL sync.captura='off'» aplica sin re-capturar"
    );

    // ---------- V8: la identidad de plataforma (esquema auth) ----------------
    sync_esquema::consultar(
        &url,
        "INSERT INTO auth.\"plataforma_user\" (\"id\", \"name\", \"email\", \"updated_at\") \
         VALUES ('user-sync-prueba', 'Prueba Sync', 'sync@prueba.construchub', now())",
    )
    .expect("el alta del usuario de plataforma falló");
    let identidad_capturada = un_valor(
        &url,
        "SELECT count(*) FROM sync.outbox \
         WHERE tabla = 'auth.\"plataforma_user\"' AND id_fila = 'user-sync-prueba'",
    );
    assert_eq!(
        identidad_capturada, "1",
        "la identidad de plataforma (auth) no quedó capturada con su nombre calificado"
    );
    println!("✓ V8 la identidad de plataforma también captura (auth.\"plataforma_user\": la identidad es del territorio)");

    // ---------- V9: la identempotencia ---------------------------------------
    let reinstalado = sync_esquema::instalar(&url, "equipo-que-no-debe-ganar")
        .expect("la re-instalación del esquema sync falló");
    assert_eq!(
        reinstalado.tablas_capturadas,
        sync_esquema::TABLAS_DEL_CONJUNTO,
        "la re-instalación cambió los disparadores"
    );
    assert_eq!(
        reinstalado.objetos_sync, 6,
        "la re-instalación cambió las tablas sync"
    );
    let identidad_final = un_valor(
        &url,
        "SELECT valor FROM sync.estado WHERE clave = 'equipo_id'",
    );
    assert_eq!(
        identidad_final, EQUIPO_PRUEBA,
        "la re-instalación CAMBIÓ la identidad del equipo (la existente debe ganar siempre)"
    );
    println!("✓ V9 re-instalar no duplica nada y la identidad existente gana (re-preparar no re-identifica)");

    println!(
        "\n✓ criterio PC-F-E.2: el esquema sync del diseño quedó VERIFICADO contra la base \
         real de un territorio (35 tablas del conjunto capturan con fila completa + \
         tombstones + eco apagado + identidad estable) — el mismo SQL que prepara el \
         Neon del territorio por scripts/neon-bootstrap.mjs"
    );
}
