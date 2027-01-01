// =============================================================================
// SCRAM-SHA-256 — la autenticación del territorio Neon (PC-F-E.3, ADR-0005)
// =============================================================================
// QUÉ HACE: el cliente SCRAM-SHA-256 del protocolo PostgreSQL (RFC 5802 con
// los parámetros de RFC 7677): Neon —como todo PostgreSQL moderno— autentica
// por SASL/SCRAM, no por contraseña en claro. Este módulo produce el par de
// mensajes del cliente (primero y final) y verifica la firma del servidor:
//
//   cliente-1:  n=<usuario>,r=<nonce-cliente>
//   servidor-1: r=<nonce-combinado>,s=<salt-b64>,i=<iteraciones>
//   cliente-2:  c=biws,r=<nonce-combinado>,p=<prueba-b64>
//   servidor-2: v=<firma-servidor-b64>   ← la que este módulo VERIFICA
//
// La criptografía encima del SHA-256 a mano de PC-F-D.3 (sha256.rs):
//   - HMAC-SHA256 (RFC 2104): ipad/opad de 64 bytes — ~20 líneas.
//   - PBKDF2 (RFC 8018): iteraciones de HMAC con la sal — ~15 líneas.
//   - La deriva SCRAM: SaltedPassword → ClientKey → StoredKey → prueba.
// Todas son PRIMITIVAS CONGELADAS con especificación pública y vectores
// publicados (abajo): la categoría que ADR-0005 permite a mano — a diferencia
// de TLS, que vive en rustls.
//
// POR QUÉ verificar «v=»: confirma que el servidor CONOCE la contraseña
// (StoredKey) — sin ello, cualquier servidor que respondiera seguiría la
// conversación y un intermediario podría recoger… nada, en realidad: la
// prueba no revela la clave. Se verifica igual: es el contrato del RFC y
// delatar un falso servidor es gratis.
// =============================================================================

use crate::sha256::sha256;

// ---------- base64 (RFC 4648 — el alfabeto que SCRAM usa) ----------------------

/** Codifica a base64 estándar (con relleno «=»): la forma en que viajan el
 *  nonce, la sal y las pruebas en los mensajes SCRAM. */
pub(crate) fn a_base64(bytes: &[u8]) -> String {
    const TABLA: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut texto = String::with_capacity(bytes.len().div_ceil(3) * 4);
    let (tripletas, resto) = bytes.as_chunks::<3>();
    for tripleta in tripletas {
        let n =
            (u32::from(tripleta[0]) << 16) | (u32::from(tripleta[1]) << 8) | u32::from(tripleta[2]);
        texto.push(TABLA[(n >> 18) as usize & 63] as char);
        texto.push(TABLA[(n >> 12) as usize & 63] as char);
        texto.push(TABLA[(n >> 6) as usize & 63] as char);
        texto.push(TABLA[n as usize & 63] as char);
    }
    // El resto de as_chunks es la COLA CRUDA (1 o 2 bytes): patrones por
    // longitud con desreferencia explícita.
    match resto {
        [a] => {
            let n = u32::from(*a) << 16;
            texto.push(TABLA[(n >> 18) as usize & 63] as char);
            texto.push(TABLA[(n >> 12) as usize & 63] as char);
            texto.push('=');
            texto.push('=');
        }
        [a, b] => {
            let n = (u32::from(*a) << 16) | (u32::from(*b) << 8);
            texto.push(TABLA[(n >> 18) as usize & 63] as char);
            texto.push(TABLA[(n >> 12) as usize & 63] as char);
            texto.push(TABLA[(n >> 6) as usize & 63] as char);
            texto.push('=');
        }
        _ => {}
    }
    texto
}

/** Decodifica base64 estándar (ignora saltos de línea; error si hay carácter
 *  fuera del alfabeto o relleno mal puesto — 0, 1 o 2 «=» EXCLUSIVAMENTE al
 *  final, nada después de ellos). */
pub(crate) fn de_base64(texto: &str) -> Result<Vec<u8>, String> {
    fn valor(caracter: char) -> Result<u32, String> {
        match caracter {
            'A'..='Z' => Ok(caracter as u32 - 'A' as u32),
            'a'..='z' => Ok(caracter as u32 - 'a' as u32 + 26),
            '0'..='9' => Ok(caracter as u32 - '0' as u32 + 52),
            '+' => Ok(62),
            '/' => Ok(63),
            _ => Err(format!("carácter fuera del base64: {caracter:?}")),
        }
    }
    let limpio: Vec<char> = texto
        .chars()
        .filter(|c| !matches!(c, '\n' | '\r'))
        .collect();

    // El relleno: «=» solo al final (0, 1 o 2 — y nada distinto después).
    let (cuerpo, relleno) = match limpio.iter().position(|c| *c == '=') {
        Some(posicion) => {
            let cola = &limpio[posicion..];
            if cola.len() > 2 || cola.iter().any(|c| *c != '=') {
                return Err("relleno base64 mal puesto (solo 1-2 «=» al final)".into());
            }
            (&limpio[..posicion], cola.len())
        }
        None => (&limpio[..], 0usize),
    };
    // Con p «=» el cuerpo mide 0/2/3 módulo 4 (p=0 → 0, p=1 → 3, p=2 → 2).
    let modulo_esperado = match relleno {
        0 => 0,
        1 => 3,
        _ => 2,
    };
    if cuerpo.len() % 4 != modulo_esperado {
        return Err("longitud base64 inválida".into());
    }

    let mut bytes = Vec::with_capacity(cuerpo.len() / 4 * 3);
    let mut grupo = [0u32; 4];
    for (posicion, caracter) in cuerpo.iter().enumerate() {
        grupo[posicion % 4] = valor(*caracter)?;
        if posicion % 4 == 3 {
            let n = (grupo[0] << 18) | (grupo[1] << 12) | (grupo[2] << 6) | grupo[3];
            bytes.push((n >> 16) as u8);
            bytes.push((n >> 8) as u8);
            bytes.push(n as u8);
        }
    }
    // El grupo final corto: 2 caracteres → 1 byte; 3 → 2 bytes.
    match cuerpo.len() % 4 {
        2 => {
            let n = (grupo[0] << 18) | (grupo[1] << 12);
            bytes.push((n >> 16) as u8);
        }
        3 => {
            let n = (grupo[0] << 18) | (grupo[1] << 12) | (grupo[2] << 6);
            bytes.push((n >> 16) as u8);
            bytes.push((n >> 8) as u8);
        }
        _ => {}
    }
    Ok(bytes)
}

// ---------- HMAC-SHA256 (RFC 2104) ----------------------------------------------

/** HMAC-SHA256 de `datos` con `clave` (RFC 2104): clave a 64 bytes (hash si
 *  es más larga, relleno de ceros si es corta), XOR con ipad/opad y el doble
 *  hash canónico. Los vectores de RFC 4231 fijan la exactitud (abajo). */
pub(crate) fn hmac_sha256(clave: &[u8], datos: &[u8]) -> [u8; 32] {
    // Clave a tamaño de bloque (64): la larga se resume, la corta se rellena.
    let mut clave_bloque = [0u8; 64];
    if clave.len() > 64 {
        clave_bloque[..32].copy_from_slice(&sha256(clave));
    } else {
        clave_bloque[..clave.len()].copy_from_slice(clave);
    }
    // ipad (0x36) para el hash interior, opad (0x5c) para el exterior.
    let mut interior = Vec::with_capacity(64 + datos.len());
    let mut exterior = Vec::with_capacity(64 + 32);
    for byte in clave_bloque {
        interior.push(byte ^ 0x36);
        exterior.push(byte ^ 0x5c);
    }
    interior.extend_from_slice(datos);
    exterior.extend_from_slice(&sha256(&interior));
    sha256(&exterior)
}

// ---------- PBKDF2 (RFC 8018) ----------------------------------------------------

/** PBKDF2-HMAC-SHA256 con dkLen=32 (UN bloque: todo lo que SCRAM pide):
 *  U1 = HMAC(clave, sal || INT(1)), Ui = HMAC(clave, U(i-1)), XOR acumulado.
 *  El conteo de iteraciones lo dicta el servidor (Neon trae 4096). */
pub(crate) fn pbkdf2_sha256(clave: &[u8], sal: &[u8], iteraciones: u32) -> [u8; 32] {
    // El índice de bloque es 1 (big-endian de 4 bytes) — fijo con dkLen=32.
    let mut bloque_inicial = sal.to_vec();
    bloque_inicial.extend_from_slice(&1u32.to_be_bytes());
    let mut u = hmac_sha256(clave, &bloque_inicial);
    let mut resultado = u;
    for _ in 1..iteraciones {
        u = hmac_sha256(clave, &u);
        for (acumulado, nuevo) in resultado.iter_mut().zip(u.iter()) {
            *acumulado ^= nuevo;
        }
    }
    resultado
}

// ---------- el intercambio SCRAM-SHA-256 -----------------------------------------

/** El mensaje primero del cliente COMPLETO — con su encabezado gs2 «n,,»
 *  (sin autorización, sin canal): la forma EXACTA que libpq manda a
 *  PostgreSQL. El servidor deriva el «c=» del mensaje final de ESE encabezado
 *  y el AuthMessage de la verificación lo incluye: sin él, la prueba no
 *  cuadra (y el servidor puede protestar el protocolo antes de eso).
 *
 *  El nonce es de 18 bytes aleatorios (la práctica de libpq): /dev/urandom en
 *  POSIX, y la mezcla de reloj+pid+sha256 donde no exista (misma fuente de
 *  azar que la identidad de equipo de perfiles — no es criptografía de
 *  secreto, es no-repetición). */
pub(crate) fn cliente_primero(usuario: &str) -> (String, Vec<u8>) {
    let nonce_bytes: [u8; 18] = std::fs::File::open("/dev/urandom")
        .and_then(|mut azar| {
            use std::io::Read;
            let mut bytes = [0u8; 18];
            azar.read_exact(&mut bytes).map(|_| bytes)
        })
        .unwrap_or_else(|_| {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default();
            let mezcla =
                crate::sha256::sha256(format!("{nanos}-{}", std::process::id()).as_bytes());
            let mut bytes = [0u8; 18];
            bytes.copy_from_slice(&mezcla[..18]);
            bytes
        });
    let nonce = a_base64(&nonce_bytes);
    (format!("n,,n={usuario},r={nonce}"), nonce_bytes.to_vec())
}

/** La deriva SCRAM a partir de la contraseña y los parámetros del servidor
 *  (lo que un servidor guarda en verificador — aquí se usa para COMPUTAR la
 *  prueba del cliente y verificar la firma del servidor). */
struct Deriva {
    /// HMAC(SaltedPassword, "Client Key") — lo que la prueba enmascara.
    clave_cliente: [u8; 32],
    /// SHA256(ClientKey) — lo que la firma del cliente usa como llave HMAC.
    clave_almacenada: [u8; 32],
    /// HMAC(SaltedPassword, "Server Key") — produce la firma del servidor.
    clave_servidor: [u8; 32],
}

/** Calcula la deriva completa: PBKDF2 con la sal y las iteraciones del
 *  servidor, y las dos llaves derivadas de la contraseña salada. */
fn deriva(contraasena: &str, sal: &[u8], iteraciones: u32) -> Deriva {
    // SCRAM normaliza la contraseña a SASLprep (RFC 4013); para contraseñas
    // ASCII imprimibles es la identidad — la práctica de libpq y la realidad
    // de las credenciales que Neon genera. Documentado, no ignorado.
    let salada = pbkdf2_sha256(contraasena.as_bytes(), sal, iteraciones);
    let clave_cliente = hmac_sha256(&salada, b"Client Key");
    let clave_servidor = hmac_sha256(&salada, b"Server Key");
    Deriva {
        clave_almacenada: sha256(&clave_cliente),
        clave_cliente,
        clave_servidor,
    }
}

/** El mensaje final del cliente y la verificación pendiente del servidor.
 *
 *  ENTRADA: el mensaje primero YA ENVIADO (sin gs2), el primero del servidor
 *  (r/s/i), el final del servidor (v=) llega DESPUÉS — por eso el struct.
 *  La prueba p = ClientKey XOR HMAC(StoredKey, AuthMessage). */
pub(crate) struct ScramCliente {
    /// El mensaje final del cliente, listo para enviar («c=biws,r=…,p=…»).
    pub mensaje_final: String,
    /// La firma que el servidor DEBE responder (v=) — verificable después.
    firma_esperada: [u8; 32],
}

/** Computa el mensaje final del cliente a partir del primero del servidor.
 *  Falla con diagnóstico si el mensaje del servidor no trae r/s/i completos
 *  o el nonce combinado no empieza por el del cliente (RFC 5802 §5). */
pub(crate) fn cliente_final(
    mensaje_primero_cliente: &str,
    nonce_cliente: &[u8],
    servidor_primero: &str,
    contrasena: &str,
) -> Result<ScramCliente, String> {
    // Los atributos del servidor: r= (nonce combinado), s= (sal b64), i=.
    let mut nonce_combinado = String::new();
    let mut sal = Vec::new();
    let mut iteraciones = 0u32;
    for atributo in servidor_primero.split(',') {
        if let Some(valor) = atributo.strip_prefix("r=") {
            nonce_combinado = valor.to_string();
        } else if let Some(valor) = atributo.strip_prefix("s=") {
            sal = de_base64(valor)?;
        } else if let Some(valor) = atributo.strip_prefix("i=") {
            iteraciones = valor.parse().map_err(|_| "iteraciones SCRAM inválidas")?;
        }
    }
    if nonce_combinado.is_empty() || sal.is_empty() || iteraciones == 0 {
        return Err("el mensaje del servidor no trae r/s/i completos".into());
    }
    // El nonce combinado debe EMPEZAR por el nuestro (el servidor lo extiende,
    // jamás lo sustituye — la regla anti-reinyección del RFC). El nonce del
    // cliente son 18 bytes = 24 caracteres base64 EXACTOS (sin relleno): la
    // comparación por prefijo texto es entonces exacta byte a byte.
    if !nonce_combinado.starts_with(&a_base64(nonce_cliente)) {
        return Err("el nonce del servidor no extiende el del cliente".into());
    }

    // El encabezado gs2 («n,,» sin autorización, sin canal) NO entra en el
    // AuthMessage: el RFC 5802 §7 lo define con el client-first BARE — su
    // representación en la verificación es el c=biws del mensaje final.
    // (LECCIÓN de la corrida real contra Neon: incluir el gs2 duplica su
    // peso y la prueba no cuadra aunque TODO lo demás sea exacto.)
    let cliente_final_sin_prueba = format!("c=biws,r={nonce_combinado}");
    let primero_bare = mensaje_primero_cliente
        .strip_prefix("n,,")
        .unwrap_or(mensaje_primero_cliente);
    let mensaje_autenticacion =
        format!("{primero_bare},{servidor_primero},{cliente_final_sin_prueba}");

    // La deriva y la prueba: p = ClientKey XOR HMAC(StoredKey, AuthMessage).
    let d = deriva(contrasena, &sal, iteraciones);
    let firma_cliente = hmac_sha256(&d.clave_almacenada, mensaje_autenticacion.as_bytes());
    let mut prueba = d.clave_cliente;
    for (byte, firma) in prueba.iter_mut().zip(firma_cliente.iter()) {
        *byte ^= firma;
    }

    // La firma del servidor (v=) que el RFC manda verificar: HMAC(ServerKey,
    // AuthMessage). Se guarda para cuando llegue su mensaje final.
    let firma_servidor = hmac_sha256(&d.clave_servidor, mensaje_autenticacion.as_bytes());

    Ok(ScramCliente {
        mensaje_final: format!("{cliente_final_sin_prueba},p={}", a_base64(&prueba)),
        firma_esperada: firma_servidor,
    })
}

impl ScramCliente {
    /** Verifica el mensaje final del servidor («v=<b64>»): la firma que solo
     *  un servidor con la contraseña (su verificador) puede producir. */
    pub fn verificar_servidor(&self, servidor_final: &str) -> Result<(), String> {
        let firma = servidor_final
            .strip_prefix("v=")
            .ok_or("el mensaje final del servidor no trae v=")?;
        if de_base64(firma)? != self.firma_esperada {
            return Err("la firma del servidor NO cuadra (¿un intermediario?)".into());
        }
        Ok(())
    }
}

// ---------- pruebas unitarias (vectores publicados, tal cual) ---------------------
#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::sha256::a_hex;

    #[test]
    fn base64_ida_y_vuelta_con_los_tres_rellenos() {
        // RFC 4648 §10: los cuatro vectores canónicos del alfabeto estándar.
        assert_eq!(a_base64(b""), "");
        assert_eq!(a_base64(b"f"), "Zg==");
        assert_eq!(a_base64(b"fo"), "Zm8=");
        assert_eq!(a_base64(b"foo"), "Zm9v");
        assert_eq!(a_base64(b"foob"), "Zm9vYg==");
        assert_eq!(a_base64(b"fooba"), "Zm9vYmE=");
        assert_eq!(a_base64(b"foobar"), "Zm9vYmFy");
        // Y la vuelta (incluye los rellenos y el rechazo de lo roto).
        for original in [&b""[..], b"f", b"fo", b"foo", b"foob", b"fooba", b"foobar"] {
            assert_eq!(de_base64(&a_base64(original)).unwrap(), original);
        }
        assert!(de_base64("A").is_err(), "un carácter suelto no es base64");
        assert!(
            de_base64("AB=A").is_err(),
            "relleno en el medio es inválido"
        );
    }

    #[test]
    fn hmac_los_vectores_de_rfc_4231() {
        // Caso 1: clave de 20 bytes 0x0b, datos «Hi There».
        assert_eq!(
            a_hex(&hmac_sha256(&[0x0b; 20], b"Hi There")),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );
        // Caso 2: clave «Jefe» (más corta que el bloque), datos largos.
        assert_eq!(
            a_hex(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn pbkdf2_los_vectores_publicados() {
        // PBKDF2-HMAC-SHA256 con P=«password», S=«salt» — los tres conteos
        // citados por RFC 7914 §11 y la documentación de la FAQ de Django.
        assert_eq!(
            a_hex(&pbkdf2_sha256(b"password", b"salt", 1)),
            "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"
        );
        assert_eq!(
            a_hex(&pbkdf2_sha256(b"password", b"salt", 2)),
            "ae4d0c95af6b46d32d0adff928f06dd02a303f8ef3c251dfd6e2d85a95474c43"
        );
        // 4096 iteraciones es el conteo que Neon pide en la práctica.
        assert_eq!(
            a_hex(&pbkdf2_sha256(b"password", b"salt", 4096)),
            "c5e478d59288c841aa530db6845c4c8d962893a001ce4e11a4963873aa98134a"
        );
    }

    #[test]
    fn scram_la_prueba_cuadra_y_la_firma_se_verifica() {
        // Un intercambio COMPLETO contra un servidor simulado con las mismas
        // primitivas (la verificación matemática del RFC: la prueba del
        // cliente revela ClientKey solo para quien conoce StoredKey, y la
        // firma del servidor solo sale de ServerKey).
        let (primero, nonce) = cliente_primero("usuario-prueba");
        assert!(primero.starts_with("n,,n=usuario-prueba,r="));

        // El servidor (simulado): nonce combinado, sal, 4096 iteraciones.
        let nonce_combinado = format!("{}extension", a_base64(&nonce));
        let servidor_primero = format!(
            "r={nonce_combinado},s={},i=4096",
            a_base64(b"sal-de-prueba")
        );

        let cliente = cliente_final(&primero, &nonce, &servidor_primero, "pencil").unwrap();
        // La forma del mensaje final: c fijo (gs2 sin canal), r completo, p b64.
        assert!(cliente.mensaje_final.starts_with("c=biws,r="));
        assert!(cliente.mensaje_final.contains(&nonce_combinado));

        // El servidor simulado recalcula TODO con su verificador y produce
        // la MISMA firma que el cliente espera (v=) — si no cuadra, el
        // intercambio es un fraude. El AuthMessage se reconstruye con el
        // client-first BARE (sin gs2): la forma del RFC 5802 §7.
        let bare = primero.strip_prefix("n,,").unwrap_or(&primero);
        let mensaje_autenticacion = format!("{bare},{servidor_primero},c=biws,r={nonce_combinado}");
        let salada = pbkdf2_sha256(b"pencil", b"sal-de-prueba", 4096);
        let clave_servidor = hmac_sha256(&salada, b"Server Key");
        let firma_servidor = hmac_sha256(&clave_servidor, mensaje_autenticacion.as_bytes());
        cliente
            .verificar_servidor(&format!("v={}", a_base64(&firma_servidor)))
            .unwrap();
        // Y una firma ajena (otra contraseña) NO pasa la verificación.
        let mala = hmac_sha256(
            &pbkdf2_sha256(b"otra", b"sal-de-prueba", 4096),
            b"Server Key",
        );
        let firma_mala = hmac_sha256(&mala, mensaje_autenticacion.as_bytes());
        assert!(cliente
            .verificar_servidor(&format!("v={}", a_base64(&firma_mala)))
            .is_err());
    }

    #[test]
    fn scram_la_prueba_cuadra_con_la_referencia_de_hashlib() {
        // La verificación INTEROPERABLE de la cadena completa: las mismas
        // entradas calculadas con hashlib/hmac de Python con el AuthMessage
        // del RFC (client-first BARE — la referencia independiente que la
        // corrida real contra Neon exigió). La contraseña del vector es
        // SINTÉTICA: la credencial real del territorio JAMÁS vive en el
        // repo, ni siquiera como vector de prueba (directriz 2 — la lección
        // amarga de la sesión 19: en E.3 quedó la real por la depuración
        // contra el servidor, y la caza de secretos la destapó).
        let primero = "n,,n=neondb_owner,r=ABCDEFghiJKLmnoPQRst".to_string();
        let nonce = de_base64("ABCDEFghiJKLmnoPQRst").unwrap();
        let servidor = "r=ABCDEFghiJKLmnoPQRst12345678,s=8+z7m68Gtt2iiDOm6hht4g==,i=4096";
        let cliente = cliente_final(&primero, &nonce, servidor, "secreto-sintetico-scram").unwrap();
        // La prueba del cliente: la que hashlib calculó para ESTAS entradas.
        assert!(
            cliente
                .mensaje_final
                .ends_with("p=+/RCes51KCl4f+P8VlpamXKgiYfxA1EMa7jhhcdkiPU="),
            "la prueba no cuadra con la referencia: {}",
            cliente.mensaje_final
        );
        // Y la firma del servidor esperada (v=) también.
        cliente
            .verificar_servidor("v=+lsJyo/0lT6aFgEEm6LGV7zR7qCBRr8yiYl+RMXR68Y=")
            .unwrap();
    }

    #[test]
    fn scram_rechaza_nonce_que_no_extiende() {
        let (primero, nonce) = cliente_primero("u");
        // El servidor responde un nonce combinado que NO empieza por el del
        // cliente — reinyección: el RFC manda reventar.
        let trampa = "r=OTRACOSATOTALMENTE,s=aG9sYQ==,i=4096";
        assert!(cliente_final(&primero, &nonce, trampa, "p").is_err());
    }
}
