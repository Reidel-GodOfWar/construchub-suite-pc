// =============================================================================
// SEMILLA INICIAL DEL TERRITORIO — PC-F-D.2 (arranque vacío, decisión del
// orquestador)
// =============================================================================
// QUÉ HACE: el paso de la secuencia que decide QUÉ DATOS entran en la base
// del territorio la primera vez. El orquestador eligió ARRANQUE VACÍO: la
// base nace con las migraciones del original (PC-F-D.1) y SIN dato de
// producción alguno — y como en una base vacía no existiría nadie con quien
// entrar a la suite, este paso siembra (capa de PEGAMENTO, sin tocar el
// original) el USUARIO ADMINISTRADOR inicial del territorio:
//
//   1. CUENTA los usuarios de la base (la MISMA tabla plataforma_user que
//      Better Auth lee): si YA HAY (segundo arranque, base restaurada…),
//      no se siembra NADA — la idempotencia se decide contra la verdad de
//      la base, no contra un marcador (la lección de PC-F-D.1).
//   2. Si la base está VACÍA: `node sidecar/semilla.mjs --generar` produce
//      credenciales frescas (contraseña legible aleatoria + hash en el
//      formato EXACTO del better-auth del pin + ids) y persiste el registro
//      local del usuario en <config>/semilla-<base>.json (contraseña con
//      permisos de usuario, jamás en el repo ni en el registro — directriz 2).
//   3. Los INSERT del usuario y su cuenta credential, en TRANSACCIÓN por el
//      cliente mínimo del protocolo (protocolo_pg.rs): la MISMA forma que
//      siembra el e2e del original (e2e/seed.ts: user con rol ADMIN +
//      account providerId «credential»), por los MISMOS nombres de tabla
//      sin calificar que usa el prisma del original (las vistas puente de
//      public sobre las tablas físicas de auth — la puerta de siempre).
//   4. Re-verifica con CONTEOS: usuario 1, cuenta 1. La línea del registro
//      los pinta — es la evidencia del criterio de la sección.
//
// LA ENTREGA AL USUARIO (por pantalla, como fijó la decisión): la cáscara,
// tras SIDECAR_LISTO, mira `leer(…).mostrada` y abre la PÁGINA DE
// CREDENCIALES (paginas/credenciales) con correo y contraseña; el botón
// «Entrar a la suite» la marca (marcar_mostrada) y navega. Si el usuario
// cierra la app sin entrar, el flag sigue en false y la página vuelve al
// próximo arranque — las credenciales no se pierden por un cierre a medias.
//
// POR QUÉ el generador es Node (semilla.mjs) y los INSERT son Rust: el crate
// del motor es std puro a propósito (PC-F-C.2); la aleatoriedad criptográfica
// y el scrypt de Better Auth viven de serie en Node (el mismo motor del
// sidecar — ADR-0002), y el protocolo de PostgreSQL ya estaba aquí desde
// D.1. Cada pieza en su lenguaje natural, el contrato entre ambas es UNA
// línea JSON sin la contraseña (directriz 2).
//
// CONVENCIONES DE LA SUITE que respeta:
//   - ADR-0004: el usuario y su cuenta nacen con la MISMA forma del e2e del
//     original; el hash replica el formato del pin (better-auth 1.7.30 →
//     @better-auth/utils 0.5.2, scrypt N=16384 r=16 p=1 dkLen=64,
//     «salt:clave» en hex) — la prueba de aceptación de la sección lo
//     demuestra INGRESANDO con las credenciales sembradas contra el
//     artefacto real del pin (tests/semilla.rs).
//   - Directriz 2: la contraseña NO viaja por stdout del generador (vive en
//     semilla-<base>.json, 0600), NO se registra (los INSERT viajan por la
//     conexión, jamás por el registro) y el fallo del generador se reporta
//     sin valores. El archivo es por TERRITORIO: cambiar de perfil no pisa
//     las credenciales del otro (ADR-0003).
//   - Directriz 1: comentarios en español con QUÉ/POR QUÉ/convención; los
//     errores, con la causa real en español.
// =============================================================================
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use crate::perfiles;
use crate::perfiles::json;
use crate::perfiles::Valor;
use crate::protocolo_pg::{
    analizar_dsn, entrecomillar_literal, ClientePg, DsnPg, ErrorPg, Respuesta,
};
use crate::{Cancelacion, Configuracion, Fallo, Registro};

// ---------- el registro local del usuario (semilla-<base>.json) -----------------

/** Las credenciales iniciales del territorio, tal como las consume la
 *  cáscara: lo que la página pinta y el flag que decide si hay que
 *  mostrarlas otra vez. */
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CredencialesIniciales {
    /// Correo del administrador inicial (lo escribe el usuario en /ingresar).
    pub correo: String,
    /// Contraseña generada al primer arranque (legible: grupos separados
    /// por guiones) — vive SOLO en el registro local, nunca en el repo ni
    /// en el registro del arranque.
    pub contrasena: String,
    /// ¿La página de credenciales ya la entregó al usuario? False = hay
    /// que mostrarla al próximo arranque (la cáscara decide con esto).
    pub mostrada: bool,
}

/** ¿El nombre de la base sirve para nombrar el archivo de la semilla? La
 *  MISMA regla que exige el generador (semilla.mjs): minúsculas, dígitos,
 *  guiones y guiones bajos, hasta 63 — sin espacios ni separadores de ruta.
 *  Los perfiles del producto nacen con esa forma (isla_juventud…); un
 *  nombre exótico recibe el diagnóstico en vez de un archivo roto. */
fn es_nombre_seguro(base: &str) -> bool {
    !base.is_empty()
        && base.len() <= 63
        && base
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-'))
}

/** El nombre del archivo de la semilla para la URL de un perfil: valida la
 *  forma y arma «semilla-<base>.json». La base sale del MISMO análisis de
 *  DSN que usan los INSERT — el archivo y la base no pueden discrepar. */
fn ruta_semilla(dir_config: &Path, pg_url: &str) -> Result<PathBuf, String> {
    let dsn = analizar_dsn(pg_url)?;
    if !es_nombre_seguro(&dsn.base) {
        return Err(format!(
            "el nombre de la base «{}» no sirve para el archivo de la semilla: use minúsculas, \
             dígitos, guiones y guiones bajos (hasta 63 caracteres)",
            dsn.base
        ));
    }
    Ok(dir_config.join(format!("semilla-{}.json", dsn.base)))
}

/** Lee las credenciales iniciales del territorio (None si no hay archivo o
 *  está dañado): la puerta pública de la CÁSCARA para la página de
 *  credenciales. Sin secreto por aquí — el archivo es del usuario, en su
 *  configuración local. */
pub fn leer(dir_config: &Path, pg_url: &str) -> Option<CredencialesIniciales> {
    let ruta = ruta_semilla(dir_config, pg_url).ok()?;
    let texto = std::fs::read_to_string(ruta).ok()?;
    let valor = json::analizar(&texto).ok()?;
    let objeto = como_objeto(&valor)?;
    Some(CredencialesIniciales {
        correo: campo_texto(objeto, "correo")?,
        contrasena: campo_texto(objeto, "contrasena")?,
        mostrada: campo_booleano(objeto, "mostrada")?,
    })
}

/** Marca las credenciales como ENTREGADAS (la página lo invoca con el botón
 *  «Entrar a la suite»): reescribe el archivo con mostrada=true, con la
 *  MISMA escritura atómica de perfiles.json — el resto de los campos
 *  (contraseña incluida) se conservan tal cual estaban. */
pub fn marcar_mostrada(dir_config: &Path, pg_url: &str) -> Result<(), String> {
    let ruta = ruta_semilla(dir_config, pg_url)?;
    let texto = std::fs::read_to_string(&ruta).map_err(|fallo| {
        format!(
            "no se pudo leer el registro de la semilla ({}): {fallo}",
            ruta.display()
        )
    })?;
    let mut valor = json::analizar(&texto)
        .map_err(|detalle| format!("el registro de la semilla está dañado: {detalle}"))?;
    let objeto = como_objeto_mut(&mut valor)
        .ok_or_else(|| "el registro de la semilla no es un objeto JSON".to_string())?;
    // Reemplazar el flag SI EXISTE; si no, añadirlo (un archivo viejo sin
    // el campo se normaliza aquí — mostrada pasa a true, que es lo que
    // pide quien llama: entregar y no volver a molestar).
    match objeto.iter().position(|(clave, _)| clave == "mostrada") {
        Some(posicion) => objeto[posicion].1 = Valor::Booleano(true),
        None => objeto.push(("mostrada".into(), Valor::Booleano(true))),
    }
    escribir_atomica(&ruta, &format!("{}\n", json::serializar(&valor)))
}

/** Escritura atómica con permisos de usuario: tmp + rename + 0600 en POSIX
 *  — el MISMO patrón de perfiles.rs::guardar y secretos.json (B.4): un
 *  corte a mitad de escritura jamás deja el registro a medio hacer. */
fn escribir_atomica(ruta: &Path, texto: &str) -> Result<(), String> {
    let temporal = ruta.with_extension(format!("json.tmp-{}", std::process::id()));
    std::fs::write(&temporal, texto.as_bytes())
        .map_err(|fallo| format!("no se pudo escribir el registro de la semilla: {fallo}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // El modo de creación pasa por el umask: se fuerza 0600 a mano
        // (mismo comentario de perfiles.rs y configuracion.mjs).
        if let Err(fallo) =
            std::fs::set_permissions(&temporal, std::fs::Permissions::from_mode(0o600))
        {
            let _ = std::fs::remove_file(&temporal);
            return Err(format!(
                "no se pudo fijar el permiso del registro de la semilla: {fallo}"
            ));
        }
    }
    std::fs::rename(&temporal, ruta)
        .map_err(|fallo| format!("no se pudo instalar el registro de la semilla: {fallo}"))
}

// ---------- el contrato con el generador (sidecar/semilla.mjs) -------------------

/** Lo que el generador entrega por stdout (UNA línea JSON, SIN la
 *  contraseña): todo lo que los INSERT necesitan, validado en forma. */
#[derive(Debug, Clone, PartialEq, Eq)]
struct PiezaSemilla {
    correo: String,
    nombre: String,
    hash: String,
    id_usuario: String,
    id_cuenta: String,
}

/** ¿Texto hex de largo exacto? (validación de forma de los ids y del hash). */
fn es_hex(texto: &str, largo: usize) -> bool {
    texto.len() == largo && texto.bytes().all(|b| b.is_ascii_hexdigit())
}

/** El hash en el formato EXACTO del better-auth del pin: «salt(32 hex):
 *  clave(128 hex)» — scrypt N=16384 r=16 p=1 dkLen=64. Validarlo aquí
 *  protege el INSERT de un generador roto: un hash de otra forma dejaría
 *  un usuario imposible de autenticar (y la prueba de aceptación lo caza
 *  de punta a punta con el ingreso real). */
fn es_hash_better_auth(texto: &str) -> bool {
    match texto.split_once(':') {
        Some((salt, clave)) => es_hex(salt, 32) && es_hex(clave, 128),
        None => false,
    }
}

/** Analiza la línea JSON del generador y valida la forma de cada pieza.
 *  Los fallos citan el campo: quien depura sabe qué contrato se rompió. */
fn analizar_pieza(linea: &str) -> Result<PiezaSemilla, String> {
    let valor = json::analizar(linea)?;
    let objeto = como_objeto(&valor).ok_or("la línea del generador no es un objeto JSON")?;
    let campo = |clave: &str| {
        campo_texto(objeto, clave)
            .ok_or_else(|| format!("la línea del generador no trae el campo «{clave}»"))
    };
    let pieza = PiezaSemilla {
        correo: campo("correo")?,
        nombre: campo("nombre")?,
        hash: campo("hash")?,
        id_usuario: campo("id_usuario")?,
        id_cuenta: campo("id_cuenta")?,
    };
    if !pieza.correo.contains('@') {
        return Err(format!(
            "el correo del generador no tiene forma de correo: «{}»",
            pieza.correo
        ));
    }
    if pieza.nombre.trim().is_empty() {
        return Err("el nombre del generador quedó vacío".into());
    }
    if !es_hex(&pieza.id_usuario, 32) {
        return Err("el id del usuario del generador no es hex de 32 caracteres".into());
    }
    if !es_hex(&pieza.id_cuenta, 32) {
        return Err("el id de la cuenta del generador no es hex de 32 caracteres".into());
    }
    if !es_hash_better_auth(&pieza.hash) {
        return Err(
            "el hash del generador no tiene la forma del better-auth del pin \
             (salt 32 hex : clave 128 hex)"
                .into(),
        );
    }
    Ok(pieza)
}

// ---------- los INSERT (la MISMA forma del e2e del original) ---------------------

/** El INSERT del usuario: la forma del e2e del original (e2e/seed.ts) —
 *  rol ADMIN, correo verificado y activo — con los literales entrecomillados
 *  por el camino canónico de PG (protocolo_pg::entrecomillar_literal).
 *  Las tablas van SIN calificar: la MISMA puerta del prisma del original
 *  (las vistas puente de public sobre las tablas físicas de auth). */
fn sql_insertar_usuario(pieza: &PiezaSemilla) -> Result<String, String> {
    Ok(format!(
        "INSERT INTO plataforma_user \
         (id, name, email, email_verified, created_at, updated_at, rol, activo) \
         VALUES ({id}, {nombre}, {correo}, true, NOW(), NOW(), 'ADMIN', true)",
        id = entrecomillar_literal(&pieza.id_usuario)?,
        nombre = entrecomillar_literal(&pieza.nombre)?,
        correo = entrecomillar_literal(&pieza.correo)?,
    ))
}

/** El INSERT de la cuenta credential: providerId «credential» con el hash
 *  de la contraseña — la fila con la que Better Auth autentica el ingreso.
 *  account_id = el id del usuario (la forma del e2e del original). */
fn sql_insertar_cuenta(pieza: &PiezaSemilla) -> Result<String, String> {
    Ok(format!(
        "INSERT INTO plataforma_account \
         (id, user_id, account_id, provider_id, password, created_at, updated_at) \
         VALUES ({id_cuenta}, {id_usuario}, {id_usuario}, 'credential', {hash}, NOW(), NOW())",
        id_cuenta = entrecomillar_literal(&pieza.id_cuenta)?,
        id_usuario = entrecomillar_literal(&pieza.id_usuario)?,
        hash = entrecomillar_literal(&pieza.hash)?,
    ))
}

/** Siembra el usuario y su cuenta EN TRANSACCIÓN: o quedan los DOS INSERT
 *  o ninguno — un arranque que muere a mitad deja la base SIN usuarios (el
 *  conteo sigue en 0) y el próximo arranque siembra de nuevo con
 *  credenciales frescas; jamás queda un usuario sin contraseña con quien
 *  nadie puede entrar. */
fn sembrar(dsn: &DsnPg, pieza: &PiezaSemilla) -> Result<(), String> {
    // El SQL se arma ANTES de abrir la transacción: un fallo de forma no
    // abre nada que haya que cerrar.
    let sql_usuario = sql_insertar_usuario(pieza)?;
    let sql_cuenta = sql_insertar_cuenta(pieza)?;
    let mut cliente = ClientePg::conectar(dsn, &dsn.base)?;
    let resultado = (|| -> Result<(), ErrorPg> {
        cliente.consultar("BEGIN")?;
        cliente.consultar(&sql_usuario)?;
        cliente.consultar(&sql_cuenta)?;
        cliente.consultar("COMMIT")?;
        Ok(())
    })();
    if let Err(error) = resultado {
        // ROLLBACK de cortesía: la conexión quedó en reposo tras el error
        // (la lección de D.1 — drenar hasta ReadyForQuery); si hasta el
        // ROLLBACK falla, la conexión muere con el terminar() y la
        // transacción aborta sola en el servidor.
        let _ = cliente.consultar("ROLLBACK");
        cliente.terminar();
        return Err(format!(
            "no se pudo sembrar el usuario inicial en la base «{}»: {error}",
            dsn.base
        ));
    }
    cliente.terminar();
    Ok(())
}

/** El número de un SELECT COUNT(*) ya resuelto (la primera columna de la
 *  primera fila, en texto — la única forma que trae el protocolo simple). */
fn numero_de(respuesta: &Respuesta) -> Result<u64, String> {
    respuesta
        .filas
        .first()
        .and_then(|fila| fila.first())
        .and_then(|celda| celda.as_ref())
        .and_then(|texto| texto.parse().ok())
        .ok_or_else(|| "el COUNT llegó sin su número".to_string())
}

/** Cuenta los usuarios y las cuentas de la base: los CONTEOS del criterio.
 *  Una base sin la tabla (42P01) es un paso de semilla sin migraciones —
 *  el diagnóstico dice exactamente eso. */
fn contar(dsn: &DsnPg) -> Result<(u64, u64), String> {
    let mut cliente = ClientePg::conectar(dsn, &dsn.base)?;
    let usuarios = cliente
        .consultar("SELECT COUNT(*) FROM plataforma_user")
        .map_err(|error| {
            if error.es("42P01") {
                format!(
                    "la tabla de usuarios no existe en la base «{}» — el paso de semilla exige \
                     las migraciones del original aplicadas (PC-F-D.1)",
                    dsn.base
                )
            } else {
                format!(
                    "no se pudo contar los usuarios de la base «{}»: {error}",
                    dsn.base
                )
            }
        })?;
    let cuentas = cliente
        .consultar("SELECT COUNT(*) FROM plataforma_account")
        .map_err(|error| {
            format!(
                "no se pudo contar las cuentas de la base «{}»: {error}",
                dsn.base
            )
        });
    cliente.terminar();
    Ok((numero_de(&usuarios)?, numero_de(&cuentas?)?))
}

// ---------- el paso de la secuencia ----------------------------------------------

/** Resuelve el directorio de configuración de ESTA corrida: el explícito de
 *  la configuración (la cáscara siempre pasa el del perfil) o el canónico
 *  del SO (el MISMO que resuelve perfiles.rs para perfiles.json). */
fn resolver_dir_config(cfg: &Configuracion) -> Result<PathBuf, Fallo> {
    match &cfg.config_dir {
        Some(dir) => Ok(dir.clone()),
        None => {
            perfiles::directorio_config().map_err(|fallo| Fallo::Configuracion(fallo.to_string()))
        }
    }
}

/** Llama al generador (node sidecar/semilla.mjs --generar) y analiza su
 *  línea de contrato. La salida se captura SIN pasar por el registro: la
 *  contraseña no viaja en ella, pero el hash tampoco tiene negocio en los
 *  logs (directriz 2 — se registra el HECHO, no los valores). */
fn generar(cfg: &Configuracion, dsn: &DsnPg, dir_config: &Path) -> Result<PiezaSemilla, Fallo> {
    let guion = cfg.raiz.join("sidecar").join("semilla.mjs");
    if !guion.is_file() {
        return Err(Fallo::Configuracion(format!(
            "no existe el generador de la semilla: {} — ¿raíz correcta? ({})",
            guion.display(),
            cfg.raiz.display()
        )));
    }
    let salida = Command::new("node")
        .arg(&guion)
        .args(["--generar", "--config-dir"])
        .arg(dir_config)
        .arg("--base")
        .arg(&dsn.base)
        .current_dir(&cfg.raiz)
        .stdin(Stdio::null())
        .output()
        .map_err(|fallo| Fallo::Semilla {
            detalle: format!(
                "no se pudo lanzar node para el generador de la semilla ({fallo}) — Node es \
                     el motor del runtime (ADR-0002); en el producto empaquetado llega con el \
                     instalador (PC-F-F)"
            ),
        })?;
    if !salida.status.success() {
        // La cola del error del generador (sin secretos: su contrato no los
        // imprime); el filtro del motor por si acaso (directriz 2).
        let texto = format!(
            "{}{}",
            String::from_utf8_lossy(&salida.stdout),
            String::from_utf8_lossy(&salida.stderr)
        );
        let limpio = super::enmudecer_texto(&cfg.pg_url, &texto);
        let todas: Vec<&str> = limpio.lines().collect();
        let desde = todas.len().saturating_sub(10);
        return Err(Fallo::Semilla {
            detalle: format!(
                "el generador de la semilla falló (código {}):\n{}",
                salida.status.code().unwrap_or(-1),
                todas[desde..].join("\n")
            ),
        });
    }
    // La línea del contrato: la PRIMERA línea no vacía de stdout.
    let linea = String::from_utf8_lossy(&salida.stdout)
        .lines()
        .find(|linea| !linea.trim().is_empty())
        .unwrap_or_default()
        .to_string();
    analizar_pieza(&linea).map_err(|detalle| Fallo::Semilla {
        detalle: format!("el generador de la semilla respondió fuera de contrato: {detalle}"),
    })
}

/** El paso de la secuencia (el mismo lugar que migraciones::preparar):
 *  decide contra la VERDAD de la base y siembra si está vacía. Las líneas
 *  del registro son la evidencia del criterio — con los CONTEOS. */
pub(crate) fn preparar(
    cfg: &Configuracion,
    cancelacion: &Cancelacion,
    registro: &Registro,
) -> Result<(), Fallo> {
    if cancelacion.load(std::sync::atomic::Ordering::Relaxed) {
        return Err(Fallo::Cancelado);
    }
    let inicio = Instant::now();

    // El DSN y el archivo de la semilla comparten la MISMA validación: un
    // nombre de base que no sirve para el archivo falla AQUÍ, con la causa.
    let dsn = analizar_dsn(&cfg.pg_url).map_err(Fallo::Configuracion)?;
    let dir_config = resolver_dir_config(cfg)?;
    ruta_semilla(&dir_config, &cfg.pg_url).map_err(Fallo::Configuracion)?;

    // 1. ¿Hay vida en la base? (la verdad única: los usuarios que ya existen)
    let (usuarios, _cuentas) = contar(&dsn).map_err(|detalle| Fallo::Semilla { detalle })?;
    if usuarios > 0 {
        registro.agregar(format!(
            "· orquestación: la base ya tenía usuarios ({usuarios}): no se siembra nada \
             (arranque vacío ya resuelto)"
        ));
        return Ok(());
    }

    // 2. Base vacía: credenciales frescas del generador (el registro local
    //    del usuario queda escrito con permisos de usuario — directriz 2).
    let pieza = generar(cfg, &dsn, &dir_config)?;

    // 3. Los INSERT en transacción — la MISMA forma del e2e del original.
    sembrar(&dsn, &pieza).map_err(|detalle| Fallo::Semilla { detalle })?;

    // 4. La verdad de la base, CON CONTEOS: exactamente 1 usuario y 1 cuenta
    //    (la base estaba vacía y la transacción insertó uno de cada). Si la
    //    cuenta no cuadra, el arranque NO continúa con una semilla a medias.
    let (usuarios_tras, cuentas_tras) =
        contar(&dsn).map_err(|detalle| Fallo::Semilla { detalle })?;
    if (usuarios_tras, cuentas_tras) != (1, 1) {
        return Err(Fallo::Semilla {
            detalle: format!(
                "la siembra terminó pero los conteos no cuadran en la base «{}»: usuarios \
                 {usuarios_tras} y cuentas {cuentas_tras} (se esperaba 1 y 1)",
                dsn.base
            ),
        });
    }
    registro.agregar(format!(
        "· orquestación: usuario inicial sembrado (primer arranque: base vacía → \
         {usuarios_tras} usuario admin + {cuentas_tras} cuenta credential, {:.1} s) — \
         credenciales en la configuración local",
        inicio.elapsed().as_secs_f32()
    ));
    Ok(())
}

// ---------- utilidades del mini-JSON (la misma gramática de perfiles) ------------

/** El objeto de un Valor::Objeto (None si no es objeto). */
fn como_objeto(valor: &Valor) -> Option<&Vec<(String, Valor)>> {
    match valor {
        Valor::Objeto(campos) => Some(campos),
        _ => None,
    }
}

/** La versión mutable de como_objeto (para marcar_mostrada). */
fn como_objeto_mut(valor: &mut Valor) -> Option<&mut Vec<(String, Valor)>> {
    match valor {
        Valor::Objeto(campos) => Some(campos),
        _ => None,
    }
}

/** Un campo de texto obligatorio del objeto (None si falta o no es texto). */
fn campo_texto(objeto: &[(String, Valor)], clave: &str) -> Option<String> {
    match objeto.iter().find(|(nombre, _)| nombre == clave) {
        Some((_, Valor::Texto(texto))) => Some(texto.clone()),
        _ => None,
    }
}

/** Un campo booleano obligatorio del objeto. */
fn campo_booleano(objeto: &[(String, Valor)], clave: &str) -> Option<bool> {
    match objeto.iter().find(|(nombre, _)| nombre == clave) {
        Some((_, Valor::Booleano(valor))) => Some(*valor),
        _ => None,
    }
}

// ---------- pruebas unitarias (std puro, sin PostgreSQL ni node) -----------------
#[cfg(test)]
mod pruebas {
    use super::*;

    /** Un hash con la forma del better-auth del pin, ARMADO POR PROGRAMA:
     *  contar 128 hex a mano en un literal es justo el tipo de fixture que
     *  miente (la lección de D.1 — el fixture con la forma del contrato). */
    fn hash_prueba() -> String {
        format!("{}:{}", "0".repeat(32), "1".repeat(128))
    }

    /** La línea del generador con la forma del contrato (los valores son
     *  hex de prueba: ningún dato real). */
    fn linea_generador() -> String {
        format!(
            concat!(
                r#"{{"correo":"admin@construchub.local","nombre":"Administrador","hash":"{}","#,
                r#""id_usuario":"00112233445566778899aabbccddeeff","#,
                r#""id_cuenta":"ffeeddccbbaa99887766554433221100"}}"#
            ),
            hash_prueba()
        )
    }

    #[test]
    fn analiza_la_linea_del_generador() {
        let pieza = analizar_pieza(&linea_generador()).unwrap();
        assert_eq!(pieza.correo, "admin@construchub.local");
        assert_eq!(pieza.nombre, "Administrador");
        assert_eq!(pieza.id_usuario, "00112233445566778899aabbccddeeff");
        assert_eq!(pieza.id_cuenta, "ffeeddccbbaa99887766554433221100");
        // La forma del hash: salt 32 hex + «:» + clave 128 hex.
        assert!(es_hash_better_auth(&pieza.hash));
    }

    #[test]
    fn rechaza_lineas_fuera_de_contrato() {
        let hash = hash_prueba();
        // Sin hash.
        assert!(analizar_pieza(r#"{"correo":"a@b.c","nombre":"n"}"#).is_err());
        // Hash de otra forma (la de bcrypt, por ejemplo).
        assert!(analizar_pieza(
            r#"{"correo":"a@b.c","nombre":"n","hash":"$2b$12$xyz","id_usuario":"00112233445566778899aabbccddeeff","id_cuenta":"ffeeddccbbaa99887766554433221100"}"#
        )
        .is_err());
        // Correo sin forma de correo.
        assert!(analizar_pieza(&format!(
            r#"{{"correo":"plano","nombre":"n","hash":"{hash}","id_usuario":"00112233445566778899aabbccddeeff","id_cuenta":"ffeeddccbbaa99887766554433221100"}}"#
        ))
        .is_err());
        // Id que no es hex de 32.
        assert!(analizar_pieza(&format!(
            r#"{{"correo":"a@b.c","nombre":"n","hash":"{hash}","id_usuario":"corto","id_cuenta":"ffeeddccbbaa99887766554433221100"}}"#
        ))
        .is_err());
        // Clave del hash corta (la forma exacta del pin, no «cualquier hex»).
        let hash_corto = format!("{}:{}", "0".repeat(32), "1".repeat(64));
        assert!(analizar_pieza(&format!(
            r#"{{"correo":"a@b.c","nombre":"n","hash":"{hash_corto}","id_usuario":"00112233445566778899aabbccddeeff","id_cuenta":"ffeeddccbbaa99887766554433221100"}}"#
        ))
        .is_err());
    }

    #[test]
    fn el_nombre_seguro_es_el_del_producto() {
        assert!(es_nombre_seguro("isla_juventud"));
        assert!(es_nombre_seguro("cayo-largo-2"));
        // Espacios, mayúsculas, separadores de ruta y el vacío: fuera.
        assert!(!es_nombre_seguro("Isla de la Juventud"));
        assert!(!es_nombre_seguro("isla/juventud"));
        assert!(!es_nombre_seguro(""));
        assert!(!es_nombre_seguro(&"x".repeat(64)));
    }

    #[test]
    fn la_ruta_de_la_semilla_sigue_a_la_base_del_perfil() {
        // QUÉ: el archivo se llama semilla-<base>.json con la base del DSN.
        // POR QUÉ: la semilla es por TERRITORIO (ADR-0003) — dos perfiles no
        // se pisan las credenciales; y el nombre sale del MISMO análisis de
        // DSN que los INSERT: archivo y base no pueden discrepar.
        let ruta = ruta_semilla(
            Path::new("/tmp/cfg"),
            "postgresql://suite@127.0.0.1:5432/isla_juventud",
        )
        .unwrap();
        assert_eq!(ruta, Path::new("/tmp/cfg/semilla-isla_juventud.json"));
        // Una base con nombre que no sirve para archivo: diagnóstico claro.
        let fallo = ruta_semilla(
            Path::new("/tmp/cfg"),
            "postgresql://suite@127.0.0.1:5432/Isla%20Juventud",
        )
        .unwrap_err();
        assert!(fallo.contains("no sirve"), "el fallo explica: {fallo}");
    }

    #[test]
    fn lee_y_marca_el_registro_local_del_usuario() {
        // El fixture con la MISMA forma que escribe el generador
        // (sidecar/semilla.mjs): la contraseña aquí es de prueba, jamás
        // accedió a base alguna.
        let dir = std::env::temp_dir().join(format!(
            "semilla-registro-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let url = "postgresql://suite@127.0.0.1:5432/isla_juventud";
        std::fs::write(
            dir.join("semilla-isla_juventud.json"),
            concat!(
                "{\n  \"version\": 1,\n  \"generado_en\": \"2026-12-30T00:00:00.000Z\",\n",
                "  \"base\": \"isla_juventud\",\n  \"correo\": \"admin@construchub.local\",\n",
                "  \"nombre\": \"Administrador\",\n  \"contrasena\": \"abcd-wxyz-2345-6789\",\n",
                "  \"mostrada\": false\n}\n"
            ),
        )
        .unwrap();

        // Leer: las credenciales con su flag.
        let credenciales = leer(&dir, url).unwrap();
        assert_eq!(credenciales.correo, "admin@construchub.local");
        assert_eq!(credenciales.contrasena, "abcd-wxyz-2345-6789");
        assert!(!credenciales.mostrada);

        // Marcar mostrada: el flag cambia y el RESTO se conserva (la
        // contraseña sigue ahí — es el registro del usuario, no un log).
        marcar_mostrada(&dir, url).unwrap();
        let tras = leer(&dir, url).unwrap();
        assert!(tras.mostrada);
        assert_eq!(tras.contrasena, "abcd-wxyz-2345-6789");
        assert_eq!(tras.correo, "admin@construchub.local");

        // Sin archivo (otra base, otro territorio): None, no pánico.
        let otra = "postgresql://suite@127.0.0.1:5432/cayo_largo";
        assert!(leer(&dir, otra).is_none());
        assert!(marcar_mostrada(&dir, otra).is_err());

        // Archivo dañado: leer devuelve None (la página avisa «sin
        // credenciales») — no hay nada que adivinar.
        std::fs::write(dir.join("semilla-isla_juventud.json"), "{no json").unwrap();
        assert!(leer(&dir, url).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn los_insert_llevan_la_forma_del_e2e_del_original() {
        let pieza = analizar_pieza(&linea_generador()).unwrap();
        let sql_usuario = sql_insertar_usuario(&pieza).unwrap();
        assert!(sql_usuario.contains("INSERT INTO plataforma_user"));
        // La forma del e2e del original: rol ADMIN, correo verificado.
        assert!(sql_usuario.contains("true, NOW(), NOW(), 'ADMIN', true"));
        assert!(sql_usuario.contains("'admin@construchub.local'"));

        let sql_cuenta = sql_insertar_cuenta(&pieza).unwrap();
        assert!(sql_cuenta.contains("INSERT INTO plataforma_account"));
        // providerId «credential» con el hash; account_id = el id del usuario.
        assert!(sql_cuenta.contains("'credential'"));
        assert!(
            sql_cuenta
                .matches("'00112233445566778899aabbccddeeff'")
                .count()
                == 2,
            "user_id y account_id son el id del usuario: {sql_cuenta}"
        );
    }

    #[test]
    fn los_literales_de_los_insert_se_escapan() {
        // Defensivo: un valor con comilla simple doblada jamás escapa del
        // literal (el camino canónico de PG — protocolo_pg).
        let pieza = PiezaSemilla {
            correo: "o'brien@local".into(),
            nombre: "O'Brien".into(),
            hash: hash_prueba(),
            id_usuario: "00112233445566778899aabbccddeeff".into(),
            id_cuenta: "ffeeddccbbaa99887766554433221100".into(),
        };
        let sql = sql_insertar_usuario(&pieza).unwrap();
        assert!(sql.contains("'O''Brien'"), "la comilla se dobla: {sql}");
        assert!(sql.contains("'o''brien@local'"));
    }
}
