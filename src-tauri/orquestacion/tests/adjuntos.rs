// =============================================================================
// ADAPTADOR LOCAL DE ADJUNTOS — criterio PC-F-D.4
// =============================================================================
// QUÉ HACE: EL CRITERIO DE ACEPTACIÓN de la sección, ejecutable: «Con red
// cortada: alta de obra con foto funciona y el adjunto queda local». La
// prueba recorre el FLUJO REAL del usuario contra la suite del pin con el
// overlay «adjuntos-locales» aplicado al artefacto (lo trae el build):
//
//   A1  ARRANQUE del territorio (el motor: base → migraciones → semilla →
//       sidecar). El sidecar fija CONSTRUHUB_ADJUNTOS_DIR a la carpeta del
//       territorio de la configuración de la corrida — el modo local del
//       overlay.
//   A2  EL PRIMER USUARIO DE GESTIÓN: siembra del dueño (PIN con bcrypt de
//       la MISMA librería del pin, INSERT por el prisma del vendor — el
//       auxiliar de la prueba) e INICIO DE SESIÓN real con PIN
//       (/gestion/api/auth/login → cookie de la pila legada; el login
//       además crea el ejercicio contable activo, como en producción).
//   A3  EL ALTA DE OBRA: POST /gestion/api/obras → 201 (la obra del
//       criterio, en el ejercicio activo de la sesión).
//   A4  LA FOTO — EL CRITERIO: POST /gestion/api/fotos-obra con el archivo
//       por multipart → 201 (Created, como responde la ruta del pin) y la
//       URL de la foto es la RELATIVA del almacén
//       local (/gestion/api/adjuntos/archivo/<nombre canónico>) — NO una
//       URL de Cloudinary: el adaptador local atendió la subida SIN tocar
//       la red (el artefacto no tiene credenciales de la nube: el modo
//       remoto habría respondido 500 «Cloudinary no configurado»).
//   A5  EL ADJUNTO SIRVE: GET de la URL relativa (contra el origen del
//       runtime, como hace la WebView) → 200 con los MISMOS BYTES, byte a
//       byte.
//   A6  EL ADJUNTO QUEDÓ LOCAL: el archivo vive en la carpeta del
//       territorio de la configuración (<config>/adjuntos/<territorio>/)
//       con el nombre canónico de la URL y el tamaño exacto.
//   A7  EL FLUJO DIRECTO DEL CLIENTE (el de los 6 formularios de anexos
//       del expediente): el sondeo de modo (GET /gestion/api/adjuntos/
//       archivo → {modo:"local"}) y la subida local (POST multipart →
//       {secure_url, public_id, bytes} — la FORMA de Cloudinary) con su
//       verificación de bytes.
//   A8  La salud sirve y el cierre es limpio (el adaptador no rompe el
//       ciclo de C.2).
//
// POR QUÉ el login y no una cookie fabricada: la sesión legada se verifica
// EN CADA PETICIÓN contra la base (SEC-05 del pin: fila en Sesion + JWT) —
// fabricarla sería reimplementar el JWT y su revocación. El flujo real es
// más barato y más fiel: el propio servidor del pin firma y verifica.
//
// Requisitos del entorno (los mismos que migraciones/semilla/respaldo):
//   - binarios de PostgreSQL: PG_BINARIOS > PATH > /usr/lib/postgresql/* >
//     ~/herramientas/pg*/bin
//   - vendor instalado + artefacto construido CON el overlay:
//     node scripts/build.mjs
//   - pnpm y node en el PATH
// =============================================================================
#[path = "comun/mod.rs"]
mod comun;

use construchub_orquestacion::{arrancar, cancelacion_nueva, Configuracion, FormaCierre};

/// La base del territorio de la prueba (la misma familia de las demás).
const BASE_TERRITORIO: &str = "isla_juventud";

/// El usuario de gestión de la prueba (id fijo: el login lo pide tal cual).
const USUARIO_ID: &str = "usuario-prueba-adjuntos";
const USUARIO_NOMBRE: &str = "Dueño de Prueba";
const USUARIO_PIN: &str = "4321";

/// Un JPEG mínimo y DETERMINISTA (la prueba verifica los bytes de ida y
/// vuelta: SOI + APP0/JFIF + carga útil + EOI — un sobre bien formado que
/// cualquier visor trata como JPEG truncado y el servidor, como bytes).
fn jpeg_prueba() -> Vec<u8> {
    let mut bytes = vec![
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x01, 0x01, 0x00,
        0x48, 0x00, 0x48, 0x00, 0x00,
    ];
    // Carga útil reconocible (para que la comparación byte a byte no pase
    // por casualidad): una escalera fija de 16 bytes.
    bytes.extend_from_slice(&[
        0xC0, 0xFF, 0xEE, 0xBA, 0xBE, 0x00, 0x0F, 0xA5, 0x5A, 0x99, 0x12, 0x34, 0x56, 0x78, 0x9A,
        0xBC,
    ]);
    bytes.extend_from_slice(&[0xFF, 0xD9]); // EOI
    bytes
}

/** Arma un cuerpo multipart/form-data a mano (std puro): un archivo con su
 *  nombre y tipo, y los campos de texto que la ruta pide. */
fn multipart(borde: &str, archivo: (&str, &str, &[u8]), campos: &[(&str, &str)]) -> Vec<u8> {
    let mut cuerpo = Vec::new();
    // El texto por partes (la forma de escribir directo sin closures que
    // presten el vector a medias — E0499).
    macro_rules! parte {
        ($texto:expr) => {
            cuerpo.extend_from_slice($texto.as_bytes())
        };
    }
    parte!(format!("--{borde}\r\n"));
    parte!(format!(
        "Content-Disposition: form-data; name=\"archivo\"; filename=\"{}\"\r\n",
        archivo.0
    ));
    parte!(format!("Content-Type: {}\r\n\r\n", archivo.1));
    cuerpo.extend_from_slice(archivo.2);
    parte!("\r\n");
    for (nombre, valor) in campos {
        parte!(format!("--{borde}\r\n"));
        parte!(format!(
            "Content-Disposition: form-data; name=\"{nombre}\"\r\n\r\n"
        ));
        parte!(valor);
        parte!("\r\n");
    }
    parte!(format!("--{borde}--\r\n"));
    cuerpo
}

/** Extrae el valor de una clave textual de un JSON chato de respuesta (la
 *  forma que las rutas del pin devuelven: {"foto":{"id":"…","url":"…"}}).
 *  Sin parser: las pruebas de las secciones anteriores leen el JSON por
 *  contenido, y la clave con su valor entre comillas basta aquí. */
fn valor_de_json(texto: &str, clave: &str) -> Option<String> {
    let marca = format!("\"{clave}\":\"");
    let inicio = texto.find(&marca)? + marca.len();
    let fin = texto[inicio..].find('"')? + inicio;
    Some(texto[inicio..fin].to_string())
}

#[test]
fn con_red_cortada_el_alta_de_obra_con_foto_funciona_y_queda_local() {
    // Prerrequisitos con diagnóstico claro (directriz 1): el artefacto debe
    // traer el overlay — el build lo aplica y lo asienta en su MANIFEST.
    let raiz = comun::raiz_repo();
    assert!(
        raiz.join("dist").is_dir(),
        "falta dist/ — el artefacto del pin no está construido. Correr antes: node scripts/build.mjs"
    );
    let manifest =
        std::fs::read_to_string(raiz.join("dist/plataforma-standalone-995a8e4525db/MANIFEST.json"))
            .expect("falta el MANIFEST del artefacto");
    assert!(
        manifest.contains("adjuntos-locales"),
        "el artefacto NO trae el overlay «adjuntos-locales» — reconstruir: node scripts/build.mjs"
    );
    let app_vendor = raiz.join(".vendor/construchub-suite/apps/plataforma");
    assert!(
        app_vendor.join("node_modules").is_dir(),
        "el vendor no está instalado (el auxiliar de siembra usa su prisma). Correr antes: node scripts/build.mjs"
    );
    let postgres = comun::localizar_postgres().expect(
        "no se hallaron binarios de PostgreSQL — exportar PG_BINARIOS o instalar PostgreSQL",
    );

    let cluster = comun::ClusterEfimero::nuevo(&postgres)
        .expect("no se pudo levantar el clúster efímero de PostgreSQL");
    println!(
        "· clúster efímero: puerto {} · territorio «{BASE_TERRITORIO}»",
        cluster.puerto
    );

    // ---------- A1: el arranque del territorio (con el almacén local) -----
    let dir_config = comun::directorio_temporal("adjuntos-config");
    let url = cluster.url_con_base(BASE_TERRITORIO);
    let mut cfg = Configuracion::nueva(&raiz, url.clone());
    cfg.config_dir = Some(dir_config.clone());
    let manejable = arrancar(&cfg, &cancelacion_nueva())
        .expect("el arranque del territorio (con el almacén de adjuntos) falló");
    let puerto = manejable.puerto();
    println!("✓ A1 arranque: runtime listo en el puerto {puerto} (CONSTRUHUB_ADJUNTOS_DIR fijado por el sidecar)");

    // ---------- A2: el primer usuario de gestión y el login real ----------
    let auxiliar = raiz.join("src-tauri/orquestacion/tests/auxiliares/sembrar-usuario-gestion.mjs");
    let salida = std::process::Command::new("node")
        .arg(&auxiliar)
        .args([
            app_vendor.to_string_lossy().as_ref(),
            url.as_str(),
            USUARIO_ID,
            USUARIO_NOMBRE,
            USUARIO_PIN,
        ])
        .output()
        .expect("no se pudo lanzar el auxiliar de siembra de gestión");
    assert!(
        salida.status.success(),
        "la siembra del usuario de gestión falló: {}",
        String::from_utf8_lossy(&salida.stderr)
    );
    let cuerpo_login = format!("{{\"usuarioId\":\"{USUARIO_ID}\",\"pin\":\"{USUARIO_PIN}\"}}");
    let login = comun::pedido_http(
        puerto,
        "POST",
        "/gestion/api/auth/login",
        &[
            ("Content-Type", "application/json"),
            ("Origin", &format!("http://127.0.0.1:{puerto}")),
        ],
        Some(&cuerpo_login),
    )
    .expect("el login de gestión no respondió");
    assert_eq!(
        login.estado,
        200,
        "EL LOGIN con el PIN sembrado falló ({}): {}",
        login.estado,
        login.cuerpo.chars().take(200).collect::<String>()
    );
    let galletas = login.cookies();
    assert!(
        !galletas.is_empty(),
        "el login no fijó la cookie de la sesión legada"
    );
    let cookie_sesion = galletas.join("; ");
    println!("✓ A2 login de gestión: 200 + cookie legada (el bcrypt del pin verificado por el servidor real)");

    // ---------- A3: el alta de obra ------------------------------------------
    let cuerpo_obra = r#"{"nombre":"Obra de prueba de adjuntos","instalacionHotelera":"Instalación de prueba","cadenaHotelera":"Cadena de prueba","habitacionesTotales":0}"#;
    let obra = comun::pedido_http(
        puerto,
        "POST",
        "/gestion/api/obras",
        &[
            ("Content-Type", "application/json"),
            ("Cookie", &cookie_sesion),
        ],
        Some(cuerpo_obra),
    )
    .expect("el alta de obra no respondió");
    assert_eq!(
        obra.estado,
        201,
        "el ALTA DE OBRA falló ({}): {}",
        obra.estado,
        obra.cuerpo.chars().take(300).collect::<String>()
    );
    let obra_id =
        valor_de_json(&obra.cuerpo, "id").expect("la respuesta del alta de obra no trajo su id");
    println!("✓ A3 alta de obra: 201 (obra «{obra_id}» en el ejercicio activo)");

    // ---------- A4: LA FOTO — el criterio ------------------------------------
    let foto = jpeg_prueba();
    let cuerpo_multipart = multipart(
        "----criterio-pc-f-d-4",
        ("foto-obra-prueba.jpg", "image/jpeg", &foto),
        &[
            ("obraId", obra_id.as_str()),
            ("descripcion", "Foto del criterio PC-F-D.4"),
            ("periodo", "DETALLADO"),
        ],
    );
    let subida = comun::pedido_http_bytes(
        puerto,
        "POST",
        "/gestion/api/fotos-obra",
        &[
            (
                "Content-Type",
                "multipart/form-data; boundary=----criterio-pc-f-d-4",
            ),
            ("Cookie", &cookie_sesion),
        ],
        Some(cuerpo_multipart),
    )
    .expect("la subida de la foto no respondió");
    // 201 Created: lo que la ruta del pin responde al crear la foto (el
    // criterio es la URL LOCAL, no el código — pero se fija igual: si el
    // pin cambia su contrato, la prueba debe delatarlo).
    assert_eq!(
        subida.estado,
        201,
        "LA SUBIDA DE LA FOTO falló ({}): {}",
        subida.estado,
        String::from_utf8_lossy(&subida.cuerpo)
            .chars()
            .take(300)
            .collect::<String>()
    );
    let cuerpo_texto = String::from_utf8_lossy(&subida.cuerpo).into_owned();
    let url_foto =
        valor_de_json(&cuerpo_texto, "url").expect("la respuesta de la foto no trajo su url");
    assert!(
        url_foto.starts_with("/gestion/api/adjuntos/archivo/"),
        "la URL de la foto NO es del almacén local (¿el overlay?): {url_foto}"
    );
    assert!(
        !url_foto.contains("cloudinary.com"),
        "la URL de la foto apunta a Cloudinary: el adaptador local no atendió"
    );
    println!("✓ A4 la foto subió SIN red: 201 con URL del almacén local ({url_foto})");

    // ---------- A5: el adjunto sirve (bytes exactos) -------------------------
    let servido = comun::pedido_http_bytes(
        puerto,
        "GET",
        &url_foto,
        &[("Cookie", &cookie_sesion)],
        None,
    )
    .expect("el adjunto no respondió al ser servido");
    assert_eq!(
        servido.estado, 200,
        "el adjunto local no se sirvió ({})",
        servido.estado
    );
    assert_eq!(
        servido.cuerpo, foto,
        "los bytes servidos NO son los subidos (byte a byte)"
    );
    println!(
        "✓ A5 el adjunto sirve: GET {} → 200 con los {} bytes exactos",
        url_foto,
        foto.len()
    );

    // ---------- A6: el adjunto quedó LOCAL en disco ---------------------------
    let carpeta_adjuntos = dir_config.join("adjuntos").join(BASE_TERRITORIO);
    let nombre_archivo = url_foto.rsplit('/').next().unwrap_or_default();
    let ruta_archivo = carpeta_adjuntos.join(nombre_archivo);
    let en_disco = std::fs::read(&ruta_archivo).unwrap_or_else(|fallo| {
        panic!(
            "el adjunto NO quedó en disco ({}): {fallo}",
            ruta_archivo.display()
        )
    });
    assert_eq!(
        en_disco, foto,
        "el archivo del almacén local no son los bytes subidos"
    );
    println!(
        "✓ A6 el adjunto quedó local: {} ({} bytes, carpeta del territorio)",
        ruta_archivo.display(),
        en_disco.len()
    );

    // ---------- A7: el flujo directo del cliente (expedientes) ----------------
    // El sondeo de modo: la librería del cliente (overlaid) pregunta aquí
    // antes de pedir firma — 200 {modo:"local"} solo en el escritorio. Con
    // la cookie de la sesión: el middleware del pin (SEC-10) protege TODA
    // la API de gestión salvo su lista pública, y el cliente real sondea
    // desde DENTRO de la sesión abierta (la WebView manda sus cookies).
    let sondeo = comun::pedido_http(
        puerto,
        "GET",
        "/gestion/api/adjuntos/archivo",
        &[("Cookie", &cookie_sesion)],
        None,
    )
    .expect("el sondeo de modo no respondió");
    assert_eq!(
        sondeo.estado, 200,
        "el sondeo del modo local no respondió 200"
    );
    assert!(
        sondeo.cuerpo.contains("\"modo\":\"local\""),
        "el sondeo no dijo modo local: {}",
        sondeo.cuerpo
    );

    // La subida local: multipart (archivo + carpeta) → la FORMA de Cloudinary.
    let anexo = jpeg_prueba();
    let cuerpo_anexo = multipart(
        "----criterio-pc-f-d-4-anexo",
        ("acta-inicio-prueba.jpg", "image/jpeg", &anexo),
        &[("carpeta", "construchub/expedientes/documentos")],
    );
    let subida_directa = comun::pedido_http_bytes(
        puerto,
        "POST",
        "/gestion/api/adjuntos/archivo",
        &[
            (
                "Content-Type",
                "multipart/form-data; boundary=----criterio-pc-f-d-4-anexo",
            ),
            ("Cookie", &cookie_sesion),
        ],
        Some(cuerpo_anexo),
    )
    .expect("la subida local directa no respondió");
    assert_eq!(
        subida_directa.estado,
        200,
        "la subida local directa falló ({}): {}",
        subida_directa.estado,
        String::from_utf8_lossy(&subida_directa.cuerpo)
            .chars()
            .take(300)
            .collect::<String>()
    );
    let cuerpo_directo = String::from_utf8_lossy(&subida_directa.cuerpo).into_owned();
    let url_anexo = valor_de_json(&cuerpo_directo, "secure_url")
        .expect("la subida local no trajo secure_url (la forma de Cloudinary)");
    let public_id = valor_de_json(&cuerpo_directo, "public_id")
        .expect("la subida local no trajo public_id (la forma de Cloudinary)");
    assert!(
        url_anexo.starts_with("/gestion/api/adjuntos/archivo/"),
        "la subida local no devolvió URL del almacén: {url_anexo}"
    );
    assert_eq!(
        public_id,
        url_anexo.rsplit('/').next().unwrap_or_default(),
        "el public_id es el nombre canónico del archivo"
    );
    // Y sirve, byte a byte, igual que la foto.
    let servido_anexo = comun::pedido_http_bytes(
        puerto,
        "GET",
        &url_anexo,
        &[("Cookie", &cookie_sesion)],
        None,
    )
    .expect("el anexo directo no respondió");
    assert_eq!(servido_anexo.estado, 200, "el anexo directo no se sirvió");
    assert_eq!(
        servido_anexo.cuerpo, anexo,
        "el anexo directo sirvió otros bytes"
    );
    // El archivo del anexo también quedó en la carpeta del territorio.
    assert!(
        carpeta_adjuntos.join(public_id).is_file(),
        "el anexo directo no quedó en la carpeta del territorio"
    );
    println!(
        "✓ A7 flujo directo del cliente: sondeo «local» + subida con la forma de Cloudinary + bytes servidos"
    );

    // ---------- A8: la salud y el cierre limpio --------------------------------
    assert_eq!(
        comun::estado_salud(puerto).unwrap_or(0),
        200,
        "el runtime con adjuntos locales no sirve la suite (salud ≠ 200)"
    );
    let cierre = manejable.detener();
    assert_eq!(
        (cierre.forma, cierre.codigo),
        (FormaCierre::Limpio, Some(0)),
        "el cierre del runtime con adjuntos no fue limpio"
    );

    println!(
        "\n✓ criterio PC-F-D.4: con la red fuera del juego (ningún flujo tocó la nube — el \
         artefacto no trae credenciales), el alta de obra con foto funcionó por el flujo real \
         (login → obra → foto) y el adjunto quedó LOCAL (URL relativa servida byte a byte + \
         archivo en la carpeta del territorio) — y el flujo directo del cliente (los anexos \
         del expediente) tiene su extremo local verificado"
    );
}
