// =============================================================================
// PRUEBA DEL CRITERIO PC-F-E.4 — ESCENARIOS DE CONFLICTO RESUELTOS CON
// EVIDENCIA (la UI de sincronización)
// =============================================================================
// QUÉ HACE: el criterio de la sección, eslabón a eslabón — la CADENA que
// hace que un conflicto se resuelva CON EVIDENCIA (el usuario ve ambas
// filas, decide, y el territorio entero converge a SU decisión):
//
//   U1  EL ESTADO LO VE TODO: la puerta estado() del motor entrega la cola
//       pendiente (por tabla), la última corrida y los conflictos con AMBAS
//       filas — el DATO que el comando IPC sirve a la página.
//   U2  MANTENER LA GANADORA: la decisión conservadora archiva el conflicto
//       y NO escribe nada — la fila queda como el LWW decidió.
//   U3  RESTAURAR LA PERDEDORA — LA EVIDENCIA DEL CRITERIO: la fila
//       perdedora vuelve como escritura NUEVA del usuario (captura activa,
//       marca de AHORA), queda visible en la cola, y UNA corrida la lleva
//       al extremo remoto donde GANA por ser la más nueva — decisión →
//       corrida → convergencia del territorio al valor ELEGIDO.
//   U4  EL BORRADO PERDEDOR: cuando el perdedor era un borrado (la fila
//       resucitó más nueva en el otro extremo), restaurarlo APLICA el
//       borrado — la fila desaparece aquí y el borrado viaja y gana allá.
//   U5  LOS ERRORES SON CLAROS: un uuid inexistente o ya resuelto, y uno
//       sin forma de uuid, se rechazan con SU diagnóstico en español.
//   U6  EL DISPARADOR AUTOMÁTICO (§9): con política de milisegundos, el
//       bucle sincroniza SOLO; con la llave tomada (una corrida manual
//       viva) NO corre — y al soltar, retoma; detener() lo apaga.
//   U7  LA PÁGINA EXISTE: paginas/sincronizacion/ con sus tres piezas y el
//       JS invocando los TRES comandos (patrón N3 de novedades).
//   U8  EL MENÚ Y LOS COMANDOS: «Sincronización…» en el menú nativo, su
//       despacho navega a la página, y los tres comandos están declarados
//       (con la guarda de origen local) y registrados en el invoke_handler
//       (patrón N4/N5 de novedades).
//
// POR QUÉ así: «escenarios de conflicto resueltos con evidencia» es una
// CADENA (motor → comando → página → menú) y cada eslabón que falle se
// descubre aquí, no en la pantalla del usuario. U1–U6 corren contra DOS
// réplicas reales (el mismo arnés de la prueba del motor E.3); U7/U8 son el
// atado barato de fuente (corren donde haya Rust, sin PG ni Node).
//
// Requisitos del entorno para U1–U6 (los mismos que sync.rs): PG
// localizable, vendor instalado y artefacto construido.
// =============================================================================
#[path = "comun/mod.rs"]
mod comun;

use construchub_orquestacion::{
    arrancar, cancelacion_nueva, sync, sync_esquema, Configuracion, FormaCierre,
};
use std::sync::Arc;

/// El territorio de la prueba (la misma familia de las demás).
const BASE_TERRITORIO: &str = "isla_juventud";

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

/** Un alta de obra DIRECTA en la base (captura activa: el disparador la
 *  deja pendiente en el outbox — la forma mínima de escribir negocio sin
 *  montar la suite entera, la misma que E.2 usó para probar la captura).
 *  El usuario dueño se siembra aparte (la FK Obra_usuarioId_fkey es real:
 *  el usuario viaja a B por el canal ANTES de que el push de la obra
 *  llegue — el orden FK del lote del motor lo garantiza). */
fn alta_obra(url: &str, id: &str, nombre: &str) {
    sync_esquema::consultar(
        url,
        &format!(
            "INSERT INTO construchub.\"Obra\" (\"id\", \"nombre\", \"instalacionHotelera\", \
             \"cadenaHotelera\", \"habitacionesTotales\", \"usuarioId\", \"createdAt\", \"updatedAt\") \
             VALUES ('{id}', '{nombre}', 'Instalación', 'Cadena', 0, 'usuario-prueba-ui', now(), now())",
        ),
    )
    .expect("el alta de obra de la prueba falló");
}

/** Una edición de obra DIRECTA con marca de AHORA (cada UPDATE mueve la
 *  marca: la comparación LWW es por (marca, equipo) — el reloj de la
 *  máquina separa las marcas con dormir(60 ms) entre ediciones). */
fn editar_obra(url: &str, id: &str, nombre: &str) {
    sync_esquema::consultar(
        url,
        &format!(
            "UPDATE construchub.\"Obra\" SET nombre = '{nombre}', \"updatedAt\" = now() \
             WHERE \"id\" = '{id}'",
        ),
    )
    .expect("la edición de obra de la prueba falló");
}

#[test]
fn escenarios_de_conflicto_resueltos_con_evidencia() {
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
    let postgres = comun::localizar_postgres().expect(
        "no se hallaron binarios de PostgreSQL — exportar PG_BINARIOS o instalar PostgreSQL",
    );

    // ---------- las dos réplicas del territorio --------------------------------
    let a = comun::ClusterEfimero::nuevo(&postgres).expect("no nació la réplica A (local)");
    let b = comun::ClusterEfimero::nuevo(&postgres).expect("no nació la réplica B (remota)");
    println!("· réplicas: A=local:{} · B=remota:{}", a.puerto, b.puerto);
    let url_a = a.url_con_base(BASE_TERRITORIO);
    let url_b = b.url_con_base(BASE_TERRITORIO);

    // Ambas nacen por el ARRANQUE REAL (migraciones + semilla + esquema sync
    // con SU identidad de equipo) y se cierran enseguida: esta prueba no
    // necesita la suite arriba — escribe negocio directo (captura activa) y
    // lee por las puertas del motor.
    for (nombre, url) in [("A", &url_a), ("B", &url_b)] {
        let dir_config = comun::directorio_temporal(&format!("sync-ui-config-{nombre}"));
        let mut cfg = Configuracion::nueva(&raiz, url.clone());
        cfg.config_dir = Some(dir_config);
        let runtime = arrancar(&cfg, &cancelacion_nueva())
            .unwrap_or_else(|fallo| panic!("el arranque de la réplica {nombre} falló: {fallo}"));
        let cierre = runtime.detener();
        assert_eq!(
            (cierre.forma, cierre.codigo),
            (FormaCierre::Limpio, Some(0)),
            "el cierre de la réplica {nombre} no fue limpio"
        );
    }
    println!(
        "✓ réplicas preparadas (migraciones + semilla + esquema sync, cada una con SU identidad)"
    );

    // La corrida del motor contra las dos réplicas (canal de adjuntos
    // desconectado: esta prueba no lo toca — el escaneo no sube nada).
    let cfg_sync = sync::ConfigSync {
        pg_url_local: url_a.clone(),
        pg_url_remota: url_b.clone(),
        dir_adjuntos: None,
        cloudinary: None,
    };

    // ---------- U1: el estado lo ve todo ---------------------------------------
    // El usuario de GESTIÓN dueño de las obras de la prueba (la FK
    // Obra_usuarioId_fkey apunta a construchub."Usuario" — el del PIN, no
    // el de plataforma): se siembra en A y la PRIMERA corrida lo lleva a B
    // (la tabla está en el conjunto de captura); después, cualquier obra
    // suya pasa la FK en ambos extremos (el orden FK del lote del motor).
    sync_esquema::consultar(
        &url_a,
        "INSERT INTO construchub.\"Usuario\" (\"id\", \"nombre\", \"pinHash\", \"rol\", \
         \"activo\", \"createdAt\", \"updatedAt\") \
         VALUES ('usuario-prueba-ui', 'Prueba UI Sync', 'hash-de-prueba', 'USUARIO', true, \
         now(), now())",
    )
    .expect("la siembra del usuario de la prueba falló");
    alta_obra(&url_a, "obra-ui", "Obra original");
    let estado = sync::estado(&url_a).expect("la consulta de estado falló");
    assert!(
        !estado.equipo.is_empty(),
        "el estado no trajo la identidad del equipo"
    );
    assert!(
        estado
            .pendientes
            .iter()
            .any(|p| p.tabla.contains("Obra") && p.filas == 1),
        "la cola visible no muestra la obra pendiente: {:?}",
        estado.pendientes
    );
    assert!(
        estado.ultima_corrida.is_none(),
        "no debería haber corridas registradas todavía"
    );
    println!("✓ U1a el estado muestra la identidad, la cola pendiente y (todavía) sin corridas");

    sync::sincronizar(&cfg_sync).expect("la corrida de ida falló");
    let estado = sync::estado(&url_a).expect("la consulta de estado falló");
    assert!(
        estado.pendientes.is_empty(),
        "tras la corrida la cola debería estar vacía: {:?}",
        estado.pendientes
    );
    let corrida = estado
        .ultima_corrida
        .expect("la corrida no quedó registrada");
    assert!(corrida.fin_en.is_some(), "la corrida quedó sin cerrar");
    assert!(
        corrida.conteos.contains("\"gestion\""),
        "los conteos de la corrida no traen la gestión: {}",
        corrida.conteos
    );
    println!("✓ U1b tras la corrida: cola vacía y la corrida registrada con sus conteos");

    // El conflicto REAL: la misma fila editada en A y en B, B DESPUÉS (la
    // marca mayor gana — el LWW de E.1).
    editar_obra(&url_a, "obra-ui", "Versión de A");
    std::thread::sleep(std::time::Duration::from_millis(60));
    editar_obra(&url_b, "obra-ui", "Versión de B");
    let r_conflicto = sync::sincronizar(&cfg_sync).expect("la corrida del conflicto falló");
    assert!(
        r_conflicto.gestion.conflictos >= 1,
        "el conflicto no se detectó: {:?}",
        r_conflicto.gestion
    );
    let estado = sync::estado(&url_a).expect("la consulta de estado falló");
    assert_eq!(
        estado.conflictos.len(),
        1,
        "el estado no muestra exactamente el conflicto pendiente"
    );
    let conflicto = &estado.conflictos[0];
    assert!(
        conflicto.tabla.contains("Obra") && conflicto.id_fila == "obra-ui",
        "el conflicto no identifica su fila: {}/{}",
        conflicto.tabla,
        conflicto.id_fila
    );
    // LA EVIDENCIA: ambas filas viajan al estado (la página las pinta lado
    // a lado — el usuario decide con los datos a la vista).
    assert!(
        conflicto.fila_ganadora.contains("Versión de B"),
        "la ganadora no es la versión de B: {}",
        conflicto.fila_ganadora
    );
    assert!(
        conflicto.fila_perdedora.contains("Versión de A"),
        "la perdedora no es la versión de A: {}",
        conflicto.fila_perdedora
    );
    assert_eq!(
        un_valor(
            &url_a,
            "SELECT nombre FROM construchub.\"Obra\" WHERE \"id\" = 'obra-ui'"
        ),
        "Versión de B",
        "la fila local no quedó con la ganadora"
    );
    let uuid = conflicto.uuid.clone();
    println!(
        "✓ U1c el conflicto está en el estado con AMBAS filas (la evidencia antes de decidir)"
    );

    // ---------- U2: mantener la ganadora ---------------------------------------
    sync::resolver_conflicto(&url_a, &uuid, sync::DecisionConflicto::MantenerGanadora)
        .expect("la decisión de mantener falló");
    let estado = sync::estado(&url_a).expect("la consulta de estado falló");
    assert!(
        estado.conflictos.is_empty(),
        "el conflicto no quedó resuelto tras mantener"
    );
    assert_eq!(
        un_valor(
            &url_a,
            "SELECT nombre FROM construchub.\"Obra\" WHERE \"id\" = 'obra-ui'"
        ),
        "Versión de B",
        "mantener no debe cambiar la fila (el LWW ya decidió)"
    );
    // La corrida siguiente no mueve nada: la decisión conservadora no escribe.
    let r_tras_mantener = sync::sincronizar(&cfg_sync).expect("la corrida tras mantener falló");
    assert_eq!(
        r_tras_mantener.gestion.conflictos, 0,
        "mantener la ganadora no debe producir conflictos nuevos"
    );
    println!(
        "✓ U2 mantener la ganadora: archivado sin escribir — la fila sigue como el LWW decidió"
    );

    // ---------- U3: restaurar la perdedora — LA EVIDENCIA DEL CRITERIO --------
    // Un segundo conflicto (A edita, B edita DESPUÉS: B gana otra vez)…
    editar_obra(&url_a, "obra-ui", "La buena de A");
    std::thread::sleep(std::time::Duration::from_millis(60));
    editar_obra(&url_b, "obra-ui", "La apresurada de B");
    sync::sincronizar(&cfg_sync).expect("la corrida del segundo conflicto falló");
    let estado = sync::estado(&url_a).expect("la consulta de estado falló");
    assert_eq!(
        estado.conflictos.len(),
        1,
        "el segundo conflicto no quedó pendiente"
    );
    let uuid2 = estado.conflictos[0].uuid.clone();
    assert!(
        estado.conflictos[0]
            .fila_perdedora
            .contains("La buena de A"),
        "la perdedora del segundo conflicto no es la de A"
    );
    // …y el usuario decide que LA PERDEDORA era lo correcto.
    sync::resolver_conflicto(&url_a, &uuid2, sync::DecisionConflicto::RestaurarPerdedora)
        .expect("la decisión de restaurar falló");
    // La fila local volvió al valor perdedor y la reescritura quedó PENDIENTE
    // en la cola (captura activa: viaja como escritura nueva del usuario).
    assert_eq!(
        un_valor(
            &url_a,
            "SELECT nombre FROM construchub.\"Obra\" WHERE \"id\" = 'obra-ui'"
        ),
        "La buena de A",
        "la perdedora no volvió a la fila local"
    );
    let estado = sync::estado(&url_a).expect("la consulta de estado falló");
    assert!(
        estado
            .pendientes
            .iter()
            .any(|p| p.tabla.contains("Obra") && p.filas == 1),
        "la reescritura de la perdedora no quedó visible en la cola: {:?}",
        estado.pendientes
    );
    println!("✓ U3a la perdedora volvió como escritura nueva y la cola la muestra pendiente");
    // UNA corrida y el territorio ENTERO converge a la decisión del usuario:
    // la marca de AHORA gana en el extremo remoto.
    sync::sincronizar(&cfg_sync).expect("la corrida tras restaurar falló");
    assert_eq!(
        un_valor(
            &url_b,
            "SELECT nombre FROM construchub.\"Obra\" WHERE \"id\" = 'obra-ui'"
        ),
        "La buena de A",
        "LA DECISIÓN DEL USUARIO NO GANÓ EN EL EXTREMO REMOTO — la evidencia del criterio falló"
    );
    println!("✓ U3b LA EVIDENCIA: la fila perdedora restaurada GANÓ en el territorio (decisión → corrida → convergencia)");

    // ---------- U4: el borrado perdedor ----------------------------------------
    // El borrado en A viaja, pero B resucitó la fila DESPUÉS (marca mayor):
    // el borrado pierde y queda archivado con la marca __borrada__.
    sync_esquema::consultar(
        &url_a,
        "DELETE FROM construchub.\"Obra\" WHERE \"id\" = 'obra-ui'",
    )
    .expect("el borrado en A falló");
    std::thread::sleep(std::time::Duration::from_millis(60));
    editar_obra(&url_b, "obra-ui", "Resucitada en B");
    sync::sincronizar(&cfg_sync).expect("la corrida del conflicto de borrado falló");
    let estado = sync::estado(&url_a).expect("la consulta de estado falló");
    assert_eq!(
        estado.conflictos.len(),
        1,
        "el conflicto de borrado no quedó pendiente"
    );
    let uuid3 = estado.conflictos[0].uuid.clone();
    assert!(
        estado.conflictos[0].fila_perdedora.contains("__borrada__"),
        "el perdedor del conflicto de borrado no trae la marca: {}",
        estado.conflictos[0].fila_perdedora
    );
    // El usuario decide APLICAR el borrado: la fila desaparece aquí y el
    // borrado viaja (la página lo pinta como «aplicar el borrado»).
    sync::resolver_conflicto(&url_a, &uuid3, sync::DecisionConflicto::RestaurarPerdedora)
        .expect("la decisión de aplicar el borrado falló");
    assert_eq!(
        un_conteo(
            &url_a,
            "SELECT count(*) FROM construchub.\"Obra\" WHERE \"id\" = 'obra-ui'",
        ),
        0,
        "la fila no desapareció tras aplicar el borrado"
    );
    let estado = sync::estado(&url_a).expect("la consulta de estado falló");
    assert!(
        estado.tombstones_pendientes >= 1,
        "el borrado aplicado no quedó pendiente de viajar"
    );
    // UNA corrida y el borrado del usuario gana en el territorio.
    sync::sincronizar(&cfg_sync).expect("la corrida tras aplicar el borrado falló");
    assert_eq!(
        un_conteo(
            &url_b,
            "SELECT count(*) FROM construchub.\"Obra\" WHERE \"id\" = 'obra-ui'",
        ),
        0,
        "el borrado decidido por el usuario no ganó en el extremo remoto"
    );
    println!("✓ U4 el borrado perdedor se aplica, viaja y gana — la fila desapareció en todo el territorio");

    // ---------- U5: los errores son claros -------------------------------------
    let inexistente = sync::resolver_conflicto(
        &url_a,
        "00000000-0000-4000-8000-000000000000",
        sync::DecisionConflicto::MantenerGanadora,
    );
    assert!(
        inexistente
            .clone()
            .unwrap_err()
            .contains("no existe o ya está resuelto"),
        "el uuid inexistente no dio SU diagnóstico: {inexistente:?}"
    );
    let mal_forma = sync::resolver_conflicto(
        &url_a,
        "no-es-un-uuid",
        sync::DecisionConflicto::MantenerGanadora,
    );
    assert!(
        mal_forma
            .clone()
            .unwrap_err()
            .contains("no tiene forma de uuid"),
        "el uuid mal formado no dio SU diagnóstico: {mal_forma:?}"
    );
    println!("✓ U5 los errores del uuid (inexistente y sin forma) llegan con su diagnóstico");

    // ---------- U6: el disparador automático (§9) -------------------------------
    // La escritura «del otro PC» en B que el disparador debe traer solo.
    alta_obra(&url_b, "obra-del-otro", "Obra del otro PC");
    let milimetrica = sync::ConfigDisparador {
        primera_espera: std::time::Duration::from_millis(150),
        intervalo_exito: std::time::Duration::from_millis(80),
        espera_inicial_fallo: std::time::Duration::from_millis(50),
        tope_fallo: std::time::Duration::from_millis(200),
    };
    let llave: Arc<std::sync::Mutex<()>> = Arc::new(std::sync::Mutex::new(()));
    let disparador =
        sync::DisparadorSync::lanzar(cfg_sync.clone(), milimetrica.clone(), llave.clone());
    std::thread::sleep(std::time::Duration::from_millis(900));
    assert_eq!(
        un_valor(
            &url_a,
            "SELECT nombre FROM construchub.\"Obra\" WHERE \"id\" = 'obra-del-otro'",
        ),
        "Obra del otro PC",
        "el disparador automático no trajo la escritura del otro PC"
    );
    println!("✓ U6a el disparador automático sincronizó SOLO (primera corrida tras su espera)");

    // La llave tomada (una corrida manual viva): la automática NO corre —
    // «jamás una corrida automática mientras una vive» (§9).
    {
        let _toma = llave
            .lock()
            .unwrap_or_else(|envenenado| envenenado.into_inner());
        alta_obra(&url_b, "obra-bloqueada", "Obra mientras hay manual");
        std::thread::sleep(std::time::Duration::from_millis(600));
        assert_eq!(
            un_conteo(
                &url_a,
                "SELECT count(*) FROM construchub.\"Obra\" WHERE \"id\" = 'obra-bloqueada'",
            ),
            0,
            "el disparador corrió con la llave tomada (¿un manual y un automático a la vez?)"
        );
        // Al soltar la llave, el disparador retoma su ciclo y la trae.
    }
    std::thread::sleep(std::time::Duration::from_millis(700));
    assert_eq!(
        un_valor(
            &url_a,
            "SELECT nombre FROM construchub.\"Obra\" WHERE \"id\" = 'obra-bloqueada'",
        ),
        "Obra mientras hay manual",
        "el disparador no retomó su ciclo tras soltar la llave"
    );
    // Y detener() lo apaga de verdad: nada más viaja tras la cancelación.
    disparador.detener();
    alta_obra(&url_b, "obra-tras-detener", "Obra tras detener");
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(
        un_conteo(
            &url_a,
            "SELECT count(*) FROM construchub.\"Obra\" WHERE \"id\" = 'obra-tras-detener'",
        ),
        0,
        "el disparador detenido volvió a correr"
    );
    println!("✓ U6b la llave evita el solape, el ciclo retoma al soltar y detener() lo apaga");

    // Limpieza: los clústeres efímeros caen con el Drop del arnés.
    println!("✓ criterio PC-F-E.4: escenarios de conflicto resueltos con evidencia");
}

// ---------- U7: la página «Sincronización» existe en los assets ------------------

#[test]
fn u7_la_pagina_de_sincronizacion_existe_y_llama_sus_comandos() {
    let raiz = comun::raiz_repo();
    let paginas = raiz.join("src-tauri/paginas/sincronizacion");
    for pieza in ["index.html", "sincronizacion.css", "sincronizacion.js"] {
        assert!(
            paginas.join(pieza).is_file(),
            "falta paginas/sincronizacion/{pieza} — la página no se muestra sin sus tres piezas"
        );
    }
    // El HTML referencia sus recursos con rutas relativas (la CSP 'self') y
    // el JS invoca los TRES comandos de la sección (el puente que U8 ata).
    let html = std::fs::read_to_string(paginas.join("index.html"))
        .expect("no se pudo leer el index de sincronización");
    assert!(
        html.contains("sincronizacion.css"),
        "el HTML no carga su CSS"
    );
    assert!(html.contains("sincronizacion.js"), "el HTML no carga su JS");
    let js = std::fs::read_to_string(paginas.join("sincronizacion.js"))
        .expect("no se pudo leer el JS de sincronización");
    for comando in [
        "sync_estado",
        "sync_correr",
        "sync_conflicto_resolver",
        "runtime_navegar",
    ] {
        assert!(
            js.contains(&format!("\"{comando}\"")) || js.contains(&format!("'{comando}'")),
            "el JS no invoca el comando {comando}"
        );
    }
    // La decisión asistida pinta AMBAS filas (la evidencia) y la que escribe
    // exige DOS clics (el patrón de la página de respaldo).
    assert!(
        js.contains(".ganadora") && js.contains(".perdedora"),
        "el JS no pinta ambas filas del conflicto (la evidencia del criterio)"
    );
    assert!(
        js.contains("confirmando"),
        "la decisión que escribe no exige confirmación de dos clics"
    );
    println!(
        "✓ U7 la página existe con sus tres piezas, invoca sus comandos y decide con evidencia"
    );
}

// ---------- U8: el menú enlaza la página y los comandos están registrados --------

#[test]
fn u8_el_menu_enlaza_la_pagina_y_los_comandos_estan_registrados() {
    let raiz = comun::raiz_repo();
    // El menú nativo de la cáscara: «Sincronización…» y su despacho.
    let libreria = std::fs::read_to_string(raiz.join("src-tauri/src/lib.rs"))
        .expect("no se pudo leer lib.rs de la cáscara");
    assert!(
        libreria.contains("\"Sincronización…\""),
        "el menú nativo no lleva «Sincronización…»"
    );
    assert!(
        libreria.contains(
            "\"sincronizacion\" => navegar_local(manejador, \"/sincronizacion/index.html\")"
        ),
        "el despacho del menú no navega a la página de sincronización"
    );
    // Los tres comandos: declarados en comandos.rs (con la guarda de origen
    // local, como todos) y registrados en el invoke_handler.
    let comandos = std::fs::read_to_string(raiz.join("src-tauri/src/comandos.rs"))
        .expect("no se pudo leer comandos.rs");
    for comando in [
        "pub fn sync_estado",
        "pub fn sync_correr",
        "pub fn sync_conflicto_resolver",
    ] {
        assert!(
            comandos.contains(comando),
            "comandos.rs debe declarar {comando} (con la guarda pagina_local)"
        );
    }
    for registro in [
        "comandos::sync_estado,",
        "comandos::sync_correr,",
        "comandos::sync_conflicto_resolver,",
    ] {
        assert!(
            libreria.contains(registro),
            "el invoke_handler no registra {registro}"
        );
    }
    // La guarda de origen local: la suite servida NO invoca el sync (el
    // mínimo privilegio de C.3 aplicado a la sección).
    assert!(
        comandos.contains("pub fn sync_correr(vista: WebviewWindow, manejador: AppHandle)"),
        "sync_correr debe llevar la vista (la guarda de origen local)"
    );
    println!("✓ U8 el menú enlaza la página y los tres comandos están declarados y registrados");
}
