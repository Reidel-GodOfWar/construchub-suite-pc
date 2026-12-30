// =============================================================================
// MOTOR DE SINCRONIZACIÓN TERRITORIAL — criterio PC-F-E.3
// =============================================================================
// QUÉ HACE: EL CRITERIO de la sección, ejecutable: «prueba de ida y vuelta
// con dos réplicas y red simulada intermitente» (Plan Maestro §8; el diseño
// de la prueba: diseno-sync-territorial.md §12). Dos clústeres efímeros de
// PostgreSQL hacen de las dos réplicas del territorio — A (la base local
// del perfil, con la SUITE REAL del pin arriba: el arranque completo de la
// fase D) y B (el «Neon del territorio», sin TLS en la prueba — la capa
// rustls se ejercita contra el Neon real en la corrida operativa de la
// bitácora):
//
//   S1  IDA: escrituras REALES de la suite en A (login de gestión → alta de
//       obra → FOTO por multipart — el flujo de D.4) → UNA corrida del
//       motor → la obra y la foto están en B con los mismos valores.
//   S2  VUELTA: escritura directa en B (SQL por el protocolo del motor,
//       simulando el otro PC del territorio) → corrida → está en A.
//   S3  CONFLICTO LWW: la MISMA fila editada en A y en B (marcas distintas,
//       la de B posterior) → corrida → gana la de B EN AMBOS LADOS y el
//       perdedor queda archivado en sync.conflictos EN AMBAS réplicas (el
//       push lo archiva donde gana; el pull lo copia donde se decidió) —
//       nunca en silencio (E.4 lo pintará).
//   S4  RECUPERACIÓN: reescribir al perdedor (escritura nueva, la más
//       reciente) → corrida → converge en el valor recuperado.
//   S5  TOMBSTONES: borrar en A → corrida → desaparece en B; borrar en B →
//       corrida → desaparece en A (el borrado viaja en ambas direcciones).
//   S6  CONTROLOBRA: alta directa en A → corrida → está en B; alta en B →
//       corrida → está en A (marca de agua + guarda por rev del pin).
//   S7  CATÁLOGO: B publica la versión 2 del catálogo → corrida → A la
//       tiene (estado «actualizada» con el conteo de novedades).
//   S8  ADJUNTOS: el canal de réplica sube el JPEG de S1 al extremo de
//       prueba (la forma de respuesta de Cloudinary) y REESCRIBE la URL —
//       una corrida más la lleva a B; la segunda corrida NO sube nada (el
//       conteo del servidor de prueba es la evidencia de la idempotencia).
//   S9  RED INTERMITENTE: parar el clúster B (pg_ctl immediate) → la
//       corrida FALLA con diagnóstico, nada quedó a medias (lo pendiente de
//       A sigue pendiente) y la corrida quedó con su error; rearmar B → la
//       corrida converge TODO.
//
// POR QUÉ contra clústeres locales y no el Neon real: el criterio es del
// MOTOR (su semántica), y la red intermitente se simula PARANDO el clúster
// — contra el Neon real eso no se puede hacer. La corrida operativa contra
// el Neon del territorio (con rustls y SCRAM de verdad) es la evidencia
// complementaria de la bitácora.
//
// Requisitos del entorno (los mismos que adjuntos/respaldo): PG localizable,
// vendor instalado y artefacto construido (node scripts/build.mjs).
// =============================================================================
#[path = "comun/mod.rs"]
mod comun;

use construchub_orquestacion::{
    arrancar, cancelacion_nueva, perfiles::CredencialesNube, sync, sync_esquema, Configuracion,
    FormaCierre,
};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// El territorio de la prueba (la misma familia de las demás).
const BASE_TERRITORIO: &str = "isla_juventud";

/// El usuario de gestión de la prueba (el mismo que D.4).
const USUARIO_ID: &str = "usuario-prueba-sync";
const USUARIO_PIN: &str = "4321";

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

/** Un servidor de PRUEBA con la forma de respuesta de Cloudinary: cuenta
 *  las peticiones y responde {secure_url, public_id, bytes} — la MISMA
 *  forma que el motor parsea contra la nube real. */
struct ExtremoCloudinary {
    peticiones: Arc<AtomicUsize>,
    _hilo: std::thread::JoinHandle<()>,
}

impl ExtremoCloudinary {
    fn nuevo() -> (Self, u16) {
        let oyente =
            TcpListener::bind("127.0.0.1:0").expect("no se pudo abrir el extremo de prueba");
        let puerto = oyente.local_addr().expect("sin dirección").port();
        let peticiones = Arc::new(AtomicUsize::new(0));
        let contador = Arc::clone(&peticiones);
        let hilo = std::thread::spawn(move || {
            for flujo in oyente.incoming() {
                let Ok(mut flujo) = flujo else { break };
                contador.fetch_add(1, Ordering::SeqCst);
                // Leer el pedido completo (cabeceras + Content-Length): el
                // multipart binario llega entero antes de responder.
                let mut cabecera = Vec::new();
                let mut byte = [0u8; 1];
                while !cabecera.ends_with(b"\r\n\r\n") {
                    if flujo.read_exact(&mut byte).is_err() {
                        break;
                    }
                    cabecera.push(byte[0]);
                }
                let texto = String::from_utf8_lossy(&cabecera).to_ascii_lowercase();
                let largo: usize = texto
                    .lines()
                    .find_map(|linea| {
                        linea
                            .strip_prefix("content-length:")
                            .and_then(|valor| valor.trim().parse().ok())
                    })
                    .unwrap_or(0);
                let mut cuerpo = vec![0u8; largo];
                let _ = flujo.read_exact(&mut cuerpo);
                // La respuesta con la FORMA de Cloudinary (D.4/E.1 §6).
                let json = r#"{"secure_url":"https://res.cloudinary.com/prueba/image/upload/foto-sync-prueba","public_id":"foto-sync-prueba","bytes":38}"#;
                let respuesta = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{json}",
                    json.len()
                );
                let _ = flujo.write_all(respuesta.as_bytes());
            }
        });
        (
            Self {
                peticiones,
                _hilo: hilo,
            },
            puerto,
        )
    }
}

#[test]
fn ida_y_vuelta_con_dos_replicas_y_red_intermitente() {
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

    // A nace por el ARRANQUE REAL (migraciones + semilla + esquema sync —
    // el paso nuevo del motor — + sidecar) y queda ARRIBA: las escrituras
    // de S1 son de la suite de verdad, contra el runtime de verdad.
    let dir_config_a = comun::directorio_temporal("sync-config-a");
    let mut cfg_a = Configuracion::nueva(&raiz, url_a.clone());
    cfg_a.config_dir = Some(dir_config_a.clone());
    let runtime_a = arrancar(&cfg_a, &cancelacion_nueva())
        .expect("el arranque de la réplica A (con el esquema sync) falló");
    let puerto_a = runtime_a.puerto();
    println!("✓ réplica A arriba (runtime del pin + esquema sync instalado por el arranque)");

    // B nace igual (su base queda en el linaje del pin con SU identidad de
    // equipo) y se cierra enseguida: hace de territorio remoto, sin runtime.
    let dir_config_b = comun::directorio_temporal("sync-config-b");
    let mut cfg_b = Configuracion::nueva(&raiz, url_b.clone());
    cfg_b.config_dir = Some(dir_config_b);
    let runtime_b =
        arrancar(&cfg_b, &cancelacion_nueva()).expect("el arranque de la réplica B falló");
    let cierre_b = runtime_b.detener();
    assert_eq!(
        (cierre_b.forma, cierre_b.codigo),
        (FormaCierre::Limpio, Some(0))
    );
    println!("✓ réplica B preparada (migraciones + semilla + esquema sync) y cerrada");

    // ---------- S1: las escrituras REALES de la suite en A --------------------
    let app_vendor = raiz.join(".vendor/construchub-suite/apps/plataforma");
    let auxiliar = raiz.join("src-tauri/orquestacion/tests/auxiliares/sembrar-usuario-gestion.mjs");
    let salida = std::process::Command::new("node")
        .arg(&auxiliar)
        .args([
            app_vendor.to_string_lossy().as_ref(),
            url_a.as_str(),
            USUARIO_ID,
            "Dueño de Prueba Sync",
            USUARIO_PIN,
        ])
        .output()
        .expect("no se pudo lanzar el auxiliar de siembra");
    assert!(
        salida.status.success(),
        "la siembra del usuario de gestión falló: {}",
        String::from_utf8_lossy(&salida.stderr)
    );
    // Login legado → alta de obra → FOTO (el flujo completo de D.4).
    let cuerpo_login = format!("{{\"usuarioId\":\"{USUARIO_ID}\",\"pin\":\"{USUARIO_PIN}\"}}");
    let login = comun::pedido_http(
        puerto_a,
        "POST",
        "/gestion/api/auth/login",
        &[
            ("Content-Type", "application/json"),
            ("Origin", &format!("http://127.0.0.1:{puerto_a}")),
        ],
        Some(&cuerpo_login),
    )
    .expect("el login no respondió");
    assert_eq!(login.estado, 200, "el login falló: {}", login.cuerpo);
    let cookie = login.cookies().join("; ");
    let obra = comun::pedido_http(
        puerto_a,
        "POST",
        "/gestion/api/obras",
        &[
            ("Content-Type", "application/json"),
            ("Cookie", &cookie),
        ],
        Some(r#"{"nombre":"Obra de ida del sync","instalacionHotelera":"Instalación","cadenaHotelera":"Cadena","habitacionesTotales":0}"#),
    )
    .expect("el alta de obra no respondió");
    assert_eq!(obra.estado, 201, "el alta de obra falló: {}", obra.cuerpo);
    let obra_id = comun::valor_de_json(&obra.cuerpo, "id").expect("sin id de obra");
    let foto = comun::jpeg_prueba();
    let cuerpo_foto = comun::multipart(
        "----sync-e3",
        ("foto-sync.jpg", "image/jpeg", &foto),
        &[
            ("obraId", obra_id.as_str()),
            ("descripcion", "Foto del criterio E.3"),
            ("periodo", "DETALLADO"),
        ],
    );
    let subida = comun::pedido_http_bytes(
        puerto_a,
        "POST",
        "/gestion/api/fotos-obra",
        &[
            ("Content-Type", "multipart/form-data; boundary=----sync-e3"),
            ("Cookie", &cookie),
        ],
        Some(cuerpo_foto),
    )
    .expect("la subida de la foto no respondió");
    assert_eq!(
        subida.estado,
        201,
        "la foto no subió: {}",
        String::from_utf8_lossy(&subida.cuerpo)
    );
    let foto_url = comun::valor_de_json(&String::from_utf8_lossy(&subida.cuerpo), "url")
        .expect("sin url de foto");
    assert!(
        foto_url.starts_with("/gestion/api/adjuntos/archivo/"),
        "la URL de la foto no es del almacén local: {foto_url}"
    );
    // El runtime se cierra: las escrituras de la suite ya están capturadas
    // por los disparadores del esquema sync (el arranque lo instaló).
    let cierre_a = runtime_a.detener();
    assert_eq!(
        (cierre_a.forma, cierre_a.codigo),
        (FormaCierre::Limpio, Some(0))
    );
    let pendientes_a = un_conteo(&url_a, "SELECT count(*) FROM sync.outbox WHERE NOT drenado");
    assert!(
        pendientes_a >= 2,
        "las escrituras de la suite no quedaron capturadas (pendientes: {pendientes_a})"
    );
    println!("✓ S1 preparado: obra + foto escritas por la SUITE REAL y capturadas ({pendientes_a} pendientes)");

    // ---------- el extremo de adjuntos de prueba + la configuración ----------
    let (extremo, puerto_extremo) = ExtremoCloudinary::nuevo();
    // La puerta de pruebas del canal (mismo patrón que CONSTRUHUB_ARTEFACTO):
    // apunta la subida al servidor local con la forma de Cloudinary.
    std::env::set_var(
        "CONSTRUHUB_ADJUNTOS_ENDPOINT",
        format!("http://127.0.0.1:{puerto_extremo}"),
    );
    let cfg_sync = sync::ConfigSync {
        pg_url_local: url_a.clone(),
        pg_url_remota: url_b.clone(),
        dir_adjuntos: Some(dir_config_a.join("adjuntos").join(BASE_TERRITORIO)),
        cloudinary: Some(CredencialesNube {
            nube: "prueba".into(),
            clave_api: "clave-de-prueba".into(),
            secreto_api: "secreto-de-prueba".into(),
        }),
    };

    // ---------- S1 (la corrida de IDA) + S8 (adjuntos) ------------------------
    let r1 = sync::sincronizar(&cfg_sync).expect("la primera corrida del sync falló");
    assert!(
        r1.gestion.aplicadas >= 2,
        "la ida no aplicó las escrituras de la suite: {:?}",
        r1.gestion
    );
    // La obra está en B con el mismo nombre.
    let nombre_en_b = un_valor(
        &url_b,
        &format!("SELECT nombre FROM construchub.\"Obra\" WHERE \"id\" = '{obra_id}'"),
    );
    assert_eq!(
        nombre_en_b, "Obra de ida del sync",
        "la obra no llegó igual a B"
    );
    // La foto llegó con su URL local (la réplica la reescribe en S8).
    let foto_en_b = un_conteo(
        &url_b,
        &format!("SELECT count(*) FROM construchub.\"FotoObra\" WHERE \"obraId\" = '{obra_id}'"),
    );
    assert_eq!(foto_en_b, 1, "la foto no llegó a B");
    // S8: el canal subió el JPEG (UNA petición) y reescribió la URL en A.
    assert_eq!(
        extremo.peticiones.load(Ordering::SeqCst),
        1,
        "el canal de adjuntos no subió exactamente UNA vez"
    );
    let reescrita = un_valor(
        &url_a,
        &format!("SELECT url FROM construchub.\"FotoObra\" WHERE \"obraId\" = '{obra_id}'"),
    );
    assert!(
        reescrita.starts_with("https://res.cloudinary.com/"),
        "la URL de la foto en A no quedó reescrita a la nube: {reescrita}"
    );
    println!(
        "✓ S1 ida: la obra y la foto están en B · S8: el adjunto subió y la URL se reescribió"
    );

    // La SEGUNDA corrida: lleva la reescritura a B y NO sube nada más
    // (idempotencia del canal por public_id — el conteo no se mueve).
    let r2 = sync::sincronizar(&cfg_sync).expect("la segunda corrida falló");
    let _ = r2;
    assert_eq!(
        extremo.peticiones.load(Ordering::SeqCst),
        1,
        "la segunda corrida volvió a subir el adjunto (¿idempotencia?)"
    );
    let url_foto_b = un_valor(
        &url_b,
        &format!("SELECT url FROM construchub.\"FotoObra\" WHERE \"obraId\" = '{obra_id}'"),
    );
    assert_eq!(
        url_foto_b, reescrita,
        "la URL reescrita no llegó a B con la segunda corrida"
    );
    println!("✓ S8 idempotencia: la segunda corrida sube CERO y B ve la URL de la nube");

    // ---------- S2: la vuelta (escritura «del otro PC» en B) ------------------
    sync_esquema::consultar(
        &url_b,
        "INSERT INTO construchub.\"Obra\" (\"id\", \"nombre\", \"instalacionHotelera\", \
         \"cadenaHotelera\", \"habitacionesTotales\", \"usuarioId\", \"createdAt\", \"updatedAt\") \
         VALUES ('obra-de-b', 'Obra de vuelta del sync', 'Instalación B', 'Cadena B', 0, \
         'usuario-prueba-sync', now(), now())",
    )
    .expect("la escritura directa en B falló");
    sync::sincronizar(&cfg_sync).expect("la corrida de vuelta falló");
    let nombre_en_a = un_valor(
        &url_a,
        "SELECT nombre FROM construchub.\"Obra\" WHERE \"id\" = 'obra-de-b'",
    );
    assert_eq!(
        nombre_en_a, "Obra de vuelta del sync",
        "la escritura de B no llegó a A"
    );
    println!("✓ S2 vuelta: la escritura de B está en A");

    // ---------- S3: el conflicto LWW real --------------------------------------
    // La misma fila editada en A y en B, la de B DESPUÉS (el reloj de la
    // prueba es el de la máquina: 60 ms separan las marcas de sobra).
    sync_esquema::consultar(
        &url_a,
        &format!(
            "UPDATE construchub.\"Obra\" SET nombre = 'Versión de A', \"updatedAt\" = now() \
             WHERE \"id\" = '{obra_id}'"
        ),
    )
    .expect("la edición en A falló");
    std::thread::sleep(std::time::Duration::from_millis(60));
    sync_esquema::consultar(
        &url_b,
        &format!(
            "UPDATE construchub.\"Obra\" SET nombre = 'Versión de B', \"updatedAt\" = now() \
             WHERE \"id\" = '{obra_id}'"
        ),
    )
    .expect("la edición en B falló");
    let r_conflicto = sync::sincronizar(&cfg_sync).expect("la corrida del conflicto falló");
    assert!(
        r_conflicto.gestion.conflictos >= 1,
        "el conflicto no se detectó: {:?}",
        r_conflicto.gestion
    );
    // Gana la de B (marca posterior) EN AMBAS réplicas.
    for (etiqueta, url) in [("A", &url_a), ("B", &url_b)] {
        let nombre = un_valor(
            url,
            &format!("SELECT nombre FROM construchub.\"Obra\" WHERE \"id\" = '{obra_id}'"),
        );
        assert_eq!(
            nombre, "Versión de B",
            "el LWW no convergió en {etiqueta}: {nombre}"
        );
    }
    // Y el perdedor quedó archivado EN AMBAS (el push archiva donde gana; el
    // pull copia el conflicto a la otra réplica — el usuario lo ve en SU PC).
    for (etiqueta, url) in [("A", &url_a), ("B", &url_b)] {
        let archivados = un_conteo(
            url,
            &format!(
                "SELECT count(*) FROM sync.conflictos WHERE id_fila = '{obra_id}' AND NOT resuelto"
            ),
        );
        assert!(
            archivados >= 1,
            "el perdedor no está archivado en {etiqueta}"
        );
        let perdedora = un_valor(
            url,
            &format!(
                "SELECT fila_perdedora->>'nombre' FROM sync.conflictos \
                 WHERE id_fila = '{obra_id}' ORDER BY id DESC LIMIT 1"
            ),
        );
        assert_eq!(
            perdedora, "Versión de A",
            "el archivado no trae al perdedor con su valor en {etiqueta}"
        );
    }
    println!("✓ S3 conflicto: gana la marca mayor en AMBAS réplicas y el perdedor quedó archivado (con su valor) en las dos");

    // ---------- S4: la recuperación del perdedor --------------------------------
    // Reescribir al perdedor es una escritura NUEVA (la más reciente): debe
    // ganar y converger — el camino de decisión asistida de E.4, a mano.
    sync_esquema::consultar(
        &url_a,
        &format!(
            "UPDATE construchub.\"Obra\" SET nombre = 'Versión recuperada', \"updatedAt\" = now() \
             WHERE \"id\" = '{obra_id}'"
        ),
    )
    .expect("la recuperación en A falló");
    std::thread::sleep(std::time::Duration::from_millis(60));
    sync::sincronizar(&cfg_sync).expect("la corrida de recuperación falló");
    for (etiqueta, url) in [("A", &url_a), ("B", &url_b)] {
        let nombre = un_valor(
            url,
            &format!("SELECT nombre FROM construchub.\"Obra\" WHERE \"id\" = '{obra_id}'"),
        );
        assert_eq!(
            nombre, "Versión recuperada",
            "la recuperación no convergió en {etiqueta}: {nombre}"
        );
    }
    println!(
        "✓ S4 recuperación: reescribir al perdedor gana (es la escritura más nueva) y converge"
    );

    // ---------- S5: los tombstones ----------------------------------------------
    sync_esquema::consultar(
        &url_a,
        "DELETE FROM construchub.\"Obra\" WHERE \"id\" = 'obra-de-b'",
    )
    .expect("el borrado en A falló");
    sync::sincronizar(&cfg_sync).expect("la corrida del tombstone A→B falló");
    let queda_en_b = un_conteo(
        &url_b,
        "SELECT count(*) FROM construchub.\"Obra\" WHERE \"id\" = 'obra-de-b'",
    );
    assert_eq!(queda_en_b, 0, "el borrado de A no llegó a B");
    sync_esquema::consultar(
        &url_b,
        &format!("DELETE FROM construchub.\"Obra\" WHERE \"id\" = '{obra_id}'"),
    )
    .expect("el borrado en B falló");
    sync::sincronizar(&cfg_sync).expect("la corrida del tombstone B→A falló");
    let queda_en_a = un_conteo(
        &url_a,
        &format!("SELECT count(*) FROM construchub.\"Obra\" WHERE \"id\" = '{obra_id}'"),
    );
    assert_eq!(queda_en_a, 0, "el borrado de B no llegó a A");
    println!("✓ S5 tombstones: el borrado viaja en ambas direcciones (la fila no resucita)");

    // ---------- S6: el canal controlobra -----------------------------------------
    sync_esquema::consultar(
        &url_a,
        "INSERT INTO controlobra.obras (id, nombre, constructor, numero_contrato, \
         created_at, updated_at, rev, deleted) \
         VALUES ('3f1e2b0a-1111-4222-8333-444455556666', 'Obra CO de A', 'Constructor A', \
         'NC-1', now(), now(), 1, 0)",
    )
    .expect("el alta en controlobra A falló");
    sync::sincronizar(&cfg_sync).expect("la corrida de controlobra A→B falló");
    let co_en_b = un_valor(
        &url_b,
        "SELECT nombre FROM controlobra.obras WHERE id = '3f1e2b0a-1111-4222-8333-444455556666'",
    );
    assert_eq!(
        co_en_b, "Obra CO de A",
        "la fila de controlobra no llegó a B"
    );
    sync_esquema::consultar(
        &url_b,
        "INSERT INTO controlobra.obras (id, nombre, constructor, numero_contrato, \
         created_at, updated_at, rev, deleted) \
         VALUES ('3f1e2b0a-9999-4222-8333-444455557777', 'Obra CO de B', 'Constructor B', \
         'NC-2', now(), now(), 1, 0)",
    )
    .expect("el alta en controlobra B falló");
    sync::sincronizar(&cfg_sync).expect("la corrida de controlobra B→A falló");
    let co_en_a = un_valor(
        &url_a,
        "SELECT nombre FROM controlobra.obras WHERE id = '3f1e2b0a-9999-4222-8333-444455557777'",
    );
    assert_eq!(
        co_en_a, "Obra CO de B",
        "la fila de controlobra no llegó a A"
    );
    println!(
        "✓ S6 controlobra: ida y vuelta por la marca de agua (la guarda por rev del pin intacta)"
    );

    // ---------- S7: el catálogo ---------------------------------------------------
    // HALLAZGO de E.3 (documentado en la bitácora): las migraciones del pin
    // NO crean las tablas del catálogo precons — nacen con la carga inicial
    // (PC-F-E.5). La prueba las crea en AMBAS réplicas simulando esa carga
    // (el DDL es el de los modelos del schema.prisma del pin), con la
    // versión 1 sembrada; B publica la 2 y el ciclo la trae.
    for url in [&url_a, &url_b] {
        for ddl in [
            "CREATE TABLE IF NOT EXISTS public.\"SobreGrupo\" (\"codigo\" TEXT PRIMARY KEY, \
             \"descripcion\" TEXT NOT NULL, \"orden\" INTEGER NOT NULL, \
             \"versionBase\" INTEGER NOT NULL, \"activo\" BOOLEAN NOT NULL DEFAULT true)",
            "CREATE TABLE IF NOT EXISTS public.\"Grupo\" (\"codigo\" TEXT PRIMARY KEY, \
             \"descripcion\" TEXT NOT NULL, \"sobreGrupoId\" TEXT NOT NULL, \
             \"versionBase\" INTEGER NOT NULL, \"activo\" BOOLEAN NOT NULL DEFAULT true)",
            "CREATE TABLE IF NOT EXISTS public.\"SubGrupo\" (\"codigo\" TEXT PRIMARY KEY, \
             \"descripcion\" TEXT NOT NULL, \"grupoId\" TEXT NOT NULL, \
             \"versionBase\" INTEGER NOT NULL, \"activo\" BOOLEAN NOT NULL DEFAULT true)",
            "CREATE TABLE IF NOT EXISTS public.\"Renglon\" (\"codigo\" TEXT PRIMARY KEY, \
             \"descripcion\" TEXT NOT NULL, \"unidad\" TEXT, \"total\" DECIMAL(12,4), \
             \"sinMat\" DECIMAL(12,4), \"mat\" DECIMAL(12,4), \"mo\" DECIMAL(12,4), \
             \"eq\" DECIMAL(12,4), \"peso\" DECIMAL(12,4), \"subGrupoId\" TEXT NOT NULL, \
             \"versionBase\" INTEGER NOT NULL, \"activo\" BOOLEAN NOT NULL DEFAULT true)",
            "CREATE TABLE IF NOT EXISTS public.\"VersionBase\" (\"version\" INTEGER PRIMARY KEY, \
             \"fecha\" TIMESTAMPTZ NOT NULL, \"descripcion\" TEXT NOT NULL, \
             \"sha256\" TEXT NOT NULL UNIQUE)",
        ] {
            sync_esquema::consultar(url, ddl).expect("la tabla del catálogo no se pudo crear");
        }
        sync_esquema::consultar(
            url,
            "INSERT INTO public.\"VersionBase\" (\"version\", \"fecha\", \"descripcion\", \"sha256\") \
             VALUES (1, now(), 'Base inicial', 'sha-de-prueba-1')",
        )
        .expect("la versión 1 del catálogo no se pudo sembrar");
        sync_esquema::consultar(
            url,
            "INSERT INTO public.\"SobreGrupo\" (\"codigo\", \"descripcion\", \"orden\", \
             \"versionBase\", \"activo\") VALUES ('01', 'Administración', 1, 1, true)",
        )
        .expect("el sobre grupo 01 no se pudo sembrar");
    }
    // B publica la 2: un sobre grupo nuevo.
    sync_esquema::consultar(
        &url_b,
        "INSERT INTO public.\"VersionBase\" (\"version\", \"fecha\", \"descripcion\", \"sha256\") \
         VALUES (2, now(), 'Prueba E.3', 'sha-de-prueba-2')",
    )
    .expect("la versión 2 no se pudo publicar en B");
    sync_esquema::consultar(
        &url_b,
        "INSERT INTO public.\"SobreGrupo\" (\"codigo\", \"descripcion\", \"orden\", \
         \"versionBase\", \"activo\") VALUES ('99', 'Prueba E.3', 99, 2, true)",
    )
    .expect("el sobre grupo 99 no se pudo publicar en B");
    let r_catalogo = sync::sincronizar(&cfg_sync).expect("la corrida del catálogo falló");
    assert_eq!(
        r_catalogo.catalogo,
        Some(sync::ResultadoCatalogo::Actualizada {
            version_base: 2,
            novedades: 1,
        }),
        "el ciclo del catálogo no reportó la actualización"
    );
    let nuevo_en_a = un_conteo(
        &url_a,
        "SELECT count(*) FROM public.\"SobreGrupo\" WHERE \"codigo\" = '99'",
    );
    assert_eq!(nuevo_en_a, 1, "la novedad del catálogo no llegó a A");
    let version_a = un_valor(
        &url_a,
        "SELECT max(\"version\")::text FROM public.\"VersionBase\"",
    );
    assert_eq!(version_a, "2", "la versión del catálogo de A no avanzó");
    println!("✓ S7 catálogo: la versión 2 de B está en A (estado «actualizada», 1 novedad)");

    // ---------- S9: la red intermitente -------------------------------------------
    // Más escritura en A, y el clúster B SE PARA a mitad del ciclo: la
    // corrida debe fallar con diagnóstico SIN perder nada (lo pendiente
    // sigue pendiente — nada a medias) y la corrida queda con su error.
    sync_esquema::consultar(
        &url_a,
        "INSERT INTO construchub.\"Obra\" (\"id\", \"nombre\", \"instalacionHotelera\", \
         \"cadenaHotelera\", \"habitacionesTotales\", \"usuarioId\", \"createdAt\", \"updatedAt\") \
         VALUES ('obra-intermitente', 'Obra de la red intermitente', 'I', 'C', 0, \
         'usuario-prueba-sync', now(), now())",
    )
    .expect("el alta intermitente en A falló");
    let parada = b
        .comando("pg_ctl")
        .args(["-D", b.dir.to_str().unwrap(), "-m", "immediate", "stop"])
        .output()
        .expect("no se pudo parar el clúster B");
    assert!(parada.status.success(), "la parada de B falló");
    let fallo =
        sync::sincronizar(&cfg_sync).expect_err("la corrida con el territorio CAÍDO debía fallar");
    assert!(
        !fallo.is_empty(),
        "el fallo de la red debía traer diagnóstico"
    );
    // Nada a medias: la escritura sigue pendiente en A (nada drenado).
    let pendiente = un_conteo(
        &url_a,
        "SELECT count(*) FROM sync.outbox WHERE NOT drenado AND id_fila = 'obra-intermitente'",
    );
    assert_eq!(pendiente, 1, "la corrida fallida drenó lo que no aplicó");
    // Y la corrida quedó con su error (la traza auditable).
    let errores = un_conteo(
        &url_a,
        "SELECT count(*) FROM sync.corridas WHERE error IS NOT NULL",
    );
    assert!(
        errores >= 1,
        "la corrida fallida no dejó su error registrado"
    );
    // Rearmar B y converger: TODO lo pendiente llega.
    let arranque = b
        .comando("pg_ctl")
        .args([
            "-D",
            b.dir.to_str().unwrap(),
            "-l",
            b.dir.join("pg-ctl-rearme.log").to_str().unwrap(),
            "-o",
            &b.opciones_arranque(),
            "-w",
            "-t",
            "30",
            "start",
        ])
        .output()
        .expect("no se pudo rearmar el clúster B");
    assert!(arranque.status.success(), "el rearme de B falló");
    sync::sincronizar(&cfg_sync).expect("la corrida tras el rearme falló");
    let intermitente_en_b = un_valor(
        &url_b,
        "SELECT nombre FROM construchub.\"Obra\" WHERE \"id\" = 'obra-intermitente'",
    );
    assert_eq!(
        intermitente_en_b, "Obra de la red intermitente",
        "lo pendiente de la corrida fallida no llegó tras el rearme"
    );
    println!("✓ S9 red intermitente: la corrida caída no perdió nada y el rearme convergió todo");

    // La traza: TODAS las corridas quedaron en sync.corridas con sus conteos.
    let corridas = un_conteo(
        &url_a,
        "SELECT count(*) FROM sync.corridas WHERE fin_en IS NOT NULL",
    );
    assert!(
        corridas >= 8,
        "las corridas no quedaron trazadas ({corridas})"
    );

    println!(
        "\n✓ criterio PC-F-E.3: ida y vuelta con dos réplicas y red intermitente — \
         los TRES canales del diseño (gestión con LWW/tombstones/conflictos, \
         controlobra por marca de agua, catálogo por diff-pull) y el canal de \
         adjuntos, convergieron en cada dirección, sobrevivieron el corte de red \
         sin perder nada y dejaron su traza en sync.corridas"
    );
}

// =============================================================================
// LA CORRIDA OPERATIVA contra el Neon REAL del territorio (evidencia de
// PC-F-E.3, complementaria al criterio: rustls + SCRAM de verdad contra el
// proyecto Neon «isla-juventud-db» preparado por E.2). IGNORADA a propósito:
// exige la credencial del territorio por entorno (directriz 2: jamás en el
// repo) y NO corre en la CI — la ejecuta el agente o el propietario:
//
//   CONSTRUHUB_SYNC_NEON_URL='postgresql://…neon.tech/neondb?sslmode=require' \
//     cargo test -p construchub-orquestacion --test sync neon_real -- --ignored --nocapture
//
// QUÉ demuestra: TLS (rustls) + SCRAM-SHA-256 contra el Neon real, la
// escritura local viaja al territorio, la escritura del «otro PC» (hecha
// DIRECTO en Neon) vuelve, y la corrida queda trazada.
// =============================================================================
#[test]
#[ignore = "exige la credencial del territorio por entorno (ver cabecera)"]
fn neon_real_la_corrida_operativa_del_territorio() {
    let neon_url = std::env::var("CONSTRUHUB_SYNC_NEON_URL")
        .expect("falta CONSTRUHUB_SYNC_NEON_URL (la credencial vive en el canal privado)");
    let raiz = comun::raiz_repo();
    let postgres = comun::localizar_postgres().expect("sin binarios de PostgreSQL");

    // El territorio local: clúster efímero + arranque completo (la base nace
    // migrada, sembrada y con el esquema sync del motor).
    let cluster = comun::ClusterEfimero::nuevo(&postgres).expect("no nació el clúster local");
    let url_local = cluster.url_con_base(BASE_TERRITORIO);
    let dir_config = comun::directorio_temporal("sync-neon-real");
    let mut cfg = Configuracion::nueva(&raiz, url_local.clone());
    cfg.config_dir = Some(dir_config);
    let runtime =
        arrancar(&cfg, &cancelacion_nueva()).expect("el arranque del territorio local falló");
    let cierre = runtime.detener();
    assert_eq!(
        (cierre.forma, cierre.codigo),
        (FormaCierre::Limpio, Some(0))
    );

    // Una escritura local (capturada por los disparadores con la identidad
    // de ESTA instalación).
    sync_esquema::consultar(
        &url_local,
        "INSERT INTO construchub.\"Usuario\" (\"id\", \"nombre\", \"pinHash\", \"rol\", \
         \"activo\", \"createdAt\", \"updatedAt\") \
         VALUES ('usuario-neon-real', 'Dueño de la corrida real', 'hash', 'DUEÑO', \
         true, now(), now())",
    )
    .expect("la escritura local falló");

    // LA CORRIDA: local ↔ el Neon real del territorio (rustls + SCRAM).
    let resumen = sync::sincronizar(&sync::ConfigSync {
        pg_url_local: url_local.clone(),
        pg_url_remota: neon_url.clone(),
        dir_adjuntos: None,
        cloudinary: None, // sin credenciales Cloudinary: el canal queda desconectado
    })
    .expect("la corrida contra el Neon real falló");
    println!(
        "· corrida real: gestion {:?} · controlobra {:?} · catalogo {:?}",
        resumen.gestion, resumen.controlobra, resumen.catalogo
    );
    assert!(
        resumen.gestion.aplicadas >= 1,
        "la escritura local no llegó al Neon real"
    );

    // La escritura llegó al territorio Neon (verificación directa allí).
    let en_neon = sync_esquema::consultar_remota(
        &neon_url,
        "SELECT nombre FROM construchub.\"Usuario\" WHERE \"id\" = 'usuario-neon-real'",
    )
    .expect("no se pudo consultar el Neon real");
    let nombre_neon = en_neon
        .first()
        .and_then(|f| f.first().cloned())
        .flatten()
        .unwrap_or_default();
    assert_eq!(
        nombre_neon, "Dueño de la corrida real",
        "la fila no está en el Neon del territorio"
    );
    println!("✓ la escritura local está en el Neon del territorio (por rustls + SCRAM)");

    // Y la escritura del «otro PC», hecha DIRECTO en Neon, vuelve:
    sync_esquema::consultar_remota(
        &neon_url,
        "INSERT INTO construchub.\"Usuario\" (\"id\", \"nombre\", \"pinHash\", \"rol\", \
         \"activo\", \"createdAt\", \"updatedAt\") \
         VALUES ('usuario-otro-pc', 'Dueño del otro PC', 'hash', 'DUEÑO', true, now(), now())",
    )
    .expect("la escritura directa en Neon falló");
    sync::sincronizar(&sync::ConfigSync {
        pg_url_local: url_local.clone(),
        pg_url_remota: neon_url.clone(),
        dir_adjuntos: None,
        cloudinary: None,
    })
    .expect("la segunda corrida contra el Neon real falló");
    let en_local = sync_esquema::consultar(
        &url_local,
        "SELECT nombre FROM construchub.\"Usuario\" WHERE \"id\" = 'usuario-otro-pc'",
    )
    .expect("no se pudo consultar la base local");
    let nombre_local = en_local
        .first()
        .and_then(|f| f.first().cloned())
        .flatten()
        .unwrap_or_default();
    assert_eq!(
        nombre_local, "Dueño del otro PC",
        "la escritura del «otro PC» no volvió del Neon"
    );
    println!("✓ la escritura del «otro PC» (directa en Neon) volvió al local");

    // La limpieza: las filas de la corrida operativa se retiran del
    // territorio (dejarlas sería ensuciar el dato real del orquestador).
    sync_esquema::consultar_remota(
        &neon_url,
        "DELETE FROM construchub.\"Usuario\" WHERE \"id\" IN ('usuario-neon-real', 'usuario-otro-pc')",
    )
    .expect("la limpieza en Neon falló");
    println!("✓ limpieza hecha (las filas de la corrida salieron del territorio)");
}
