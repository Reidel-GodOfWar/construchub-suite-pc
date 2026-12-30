// =============================================================================
// SHA-256 — el resumen criptográfico del respaldo territorial (PC-F-D.3)
// =============================================================================
// QUÉ HACE: SHA-256 (FIPS 180-4) a mano, std puro: `sha256(datos)` devuelve
// los 32 bytes del resumen y `a_hex` los pinta en minúsculas.
//
// POR QUÉ a mano y no un crate: el motor es std puro A PROPÓSITO (PC-F-C.2:
// cero dependencias, compila en segundos en cualquier runner) y el respaldo
// necesita el SHA-256 en LOS DOS extremos — al crear el archivo (resumir el
// contenido) y al restaurarlo (verificar que el archivo no se corrompió).
// La alternativa de siempre (delegar a Node, como el scrypt de la semilla)
// no aplica aquí: el resumen lo consume el MOTOR al restaurar, dentro de su
// propio paso, y arrancar un proceso por verificación es un costo que no
// compra nada — SHA-256 son ~90 líneas deterministas, no criptografía
// inventada: la especificación es pública y los vectores de prueba de NIST
// (abajo) fijan que la implementación es EXACTA.
//
// CONVENCIONES DE LA SUITE que respeta:
//   - PC-F-B.3 ya fija el patrón «SHA-256 en el archivo» (scripts/pg.pin.json:
//     el pin de los binarios de PG trae su SHA-256 verificado en la
//     descarga); el respaldo aplica la MISMA idea al dato del territorio.
//   - Directriz 1: comentarios en español con QUÉ/POR QUÉ/convención; la
//     tabla de constantes y los vectores citan su fuente.
// =============================================================================

/** Constantes de ronda de SHA-256 (FIPS 180-4 §4.2.2): las primeras 32 bits
 *  de las partes fraccionarias de las raíces cúbicas de los primeros 64
 *  primos — las cita la especificación tal cual, no se derivan aquí. */
const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/** El resumen SHA-256 de `datos` (FIPS 180-4): 32 bytes crudos.
 *
 *  El algoritmo: relleno a múltiplo de 64 bytes (bit «1», ceros y el largo
 *  original en 64 bits big-endian), el calendario de 64 palabras por bloque
 *  (las 16 del bloque + 48 derivadas) y 64 rondas de mezcla sobre 8 palabras
 *  de estado. Sin dependencias y sin secretos: es una función pública. */
pub(crate) fn sha256(datos: &[u8]) -> [u8; 32] {
    // Estado inicial (FIPS 180-4 §5.3.3): las primeras 32 bits de las partes
    // fraccionarias de las raíces CUADRADAS de los primeros 8 primos.
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    // Relleno: «0x80», ceros hasta 56 mod 64, y el largo EN BITS como u64
    // big-endian (los 8 bytes finales del último bloque).
    let largo_bits = (datos.len() as u64) * 8;
    let mut mensaje = datos.to_vec();
    mensaje.push(0x80);
    while mensaje.len() % 64 != 56 {
        mensaje.push(0);
    }
    mensaje.extend_from_slice(&largo_bits.to_be_bytes());

    // Un bloque de 64 bytes a la vez (el relleno garantiza múltiplo exacto —
    // as_chunks: la forma canónica de hoy para el corte en bloques fijos).
    let (bloques, _) = mensaje.as_chunks::<64>();
    for bloque in bloques {
        // Calendario de mensajes: w[0..16] del bloque big-endian; w[16..64]
        // con la mezcla σ1/σ0 de la especificación.
        let mut w = [0u32; 64];
        for (i, palabra) in w.iter_mut().enumerate().take(16) {
            *palabra = u32::from_be_bytes(
                bloque[i * 4..i * 4 + 4]
                    .try_into()
                    .expect("cortes de 4 bytes en un bloque de 64"),
            );
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        // La ronda de compresión (FIPS 180-4 §6.2.2), tal cual la fórmula.
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        // Acumular (wrapping: la aritmética de SHA-2 es módulo 2^32).
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    // Las 8 palabras de estado, big-endian, son los 32 bytes del resumen.
    let mut resumen = [0u8; 32];
    for (i, palabra) in h.iter().enumerate() {
        resumen[i * 4..i * 4 + 4].copy_from_slice(&palabra.to_be_bytes());
    }
    resumen
}

/** Los 32 bytes del resumen como hex minúscula (64 caracteres) — la forma
 *  en que viaja en el archivo de respaldo y en la que se pinta en pantalla. */
pub(crate) fn a_hex(bytes: &[u8]) -> String {
    let mut texto = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        texto.push_str(&format!("{byte:02x}"));
    }
    texto
}

// ---------- pruebas unitarias (los vectores de NIST, tal cual) -------------------
#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn los_vectores_de_nist_dan_exacto() {
        // FIPS 180-4 / NIST CSfC — los tres vectores canónicos:
        assert_eq!(
            a_hex(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            a_hex(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // El vector de dos bloques (56 bytes: fuerza el relleno a DOS bloques
        // — el borde clásico de las implementaciones apuradas).
        assert_eq!(
            a_hex(&sha256(
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
            )),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn el_largo_multiplo_de_bloque_tambien_se_rellena() {
        // Un dato de EXACTAMENTE 64 bytes: el relleno agrega un bloque entero
        // (0x80 + ceros + largo) — otro borde que las implementaciones
        // apuradas rompen (vector calculado con hashlib de Python, la
        // referencia interopera del entorno de desarrollo).
        let dato = [b'x'; 64];
        assert_eq!(
            a_hex(&sha256(&dato)),
            "7ce100971f64e7001e8fe5a51973ecdfe1ced42befe7ee8d5fd6219506b5393c"
        );
    }

    #[test]
    fn un_cambio_de_un_bit_cambia_el_resumen() {
        // La propiedad que el respaldo explota: archivos distintos jamás
        // comparten resumen en la práctica (avalancha).
        let a = sha256(b"respaldo del territorio");
        let b = sha256(b"respaldo del territorip"); // un bit (una letra)
        assert_ne!(a, b);
    }
}
