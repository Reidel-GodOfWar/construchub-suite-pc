// =============================================================================
// SHA-1 — la firma de la API de Cloudinary en el canal de adjuntos (PC-F-E.3)
// =============================================================================
// QUÉ HACE: SHA-1 (FIPS 180-4) a mano, std puro: `sha1(datos)` devuelve los
// 20 bytes del resumen.
//
// POR QUÉ SHA-1, que está roto para colisiones desde 2017: NO se usa como
// función de seguridad propia — es el algoritmo que la API de Cloudinary
// EXIGE para firmar sus subidas (firma = sha1(params_ordenados + api_secret),
// su especificación lo fija y el servidor lo verifica). No hay elección: es
// el contrato de ESA API. Para TODO lo demás (integridad de respaldos,
// resúmenes propios) la casa usa SHA-256 (sha256.rs, PC-F-D.3).
//
// POR QUÉ a mano y no un crate: mismo criterio de siempre — la familia
// FIPS 180 son algoritmos CONGELADOS con especificación pública y vectores
// de NIST; ~80 líneas deterministas, no criptografía viva (la frontera que
// fija ADR-0005: TLS sí es de las que no se escriben a mano).
// =============================================================================

/** Constantes de ronda de SHA-1 (FIPS 180-4 §4.2.3): las primeras 32 bits de
 *  las partes fraccionarias de las raíces CUADRADAS de los primeros 4 primos
 *  — repetidas 4 veces por cada tramo de 20 rondas. */
const K: [u32; 4] = [0x5a827999, 0x6ed9eba1, 0x8f1bbcdc, 0xca62c1d6];

/** El resumen SHA-1 de `datos` (FIPS 180-4 §6.1): 20 bytes crudos.
 *
 *  Misma forma que sha256: relleno a múltiplo de 64 bytes (bit «1», ceros y
 *  el largo original en 64 bits big-endian), calendario de 80 palabras por
 *  bloque y 80 rondas sobre 5 palabras de estado. */
pub(crate) fn sha1(datos: &[u8]) -> [u8; 20] {
    // Estado inicial (FIPS 180-4 §5.3.1).
    let mut h: [u32; 5] = [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0];

    // Relleno idéntico al de SHA-256 (la familia comparte el formato).
    let largo_bits = (datos.len() as u64) * 8;
    let mut mensaje = datos.to_vec();
    mensaje.push(0x80);
    while mensaje.len() % 64 != 56 {
        mensaje.push(0);
    }
    mensaje.extend_from_slice(&largo_bits.to_be_bytes());

    let (bloques, _) = mensaje.as_chunks::<64>();
    for bloque in bloques {
        // Calendario: w[0..16] del bloque big-endian; w[16..80] con la mezcla
        // (rotación izquierda de 1 XOR rotación izquierda de 8 XOR >> 3).
        let mut w = [0u32; 80];
        for (i, palabra) in w.iter_mut().enumerate().take(16) {
            *palabra = u32::from_be_bytes(
                bloque[i * 4..i * 4 + 4]
                    .try_into()
                    .expect("cortes de 4 bytes en un bloque de 64"),
            );
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }

        // Las 80 rondas: cuatro tramos con su función f y su constante.
        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for i in 0..80 {
            let f = match i / 20 {
                0 => (b & c) | ((!b) & d),
                1 => b ^ c ^ d,
                2 => (b & c) | (b & d) | (c & d),
                _ => b ^ c ^ d,
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(K[i / 20])
                .wrapping_add(w[i]);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }

    let mut resumen = [0u8; 20];
    for (i, palabra) in h.iter().enumerate() {
        resumen[i * 4..i * 4 + 4].copy_from_slice(&palabra.to_be_bytes());
    }
    resumen
}

// ---------- pruebas unitarias (los vectores de NIST, tal cual) -------------------
#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::sha256::a_hex;

    #[test]
    fn los_vectores_de_nist_dan_exacto() {
        // FIPS 180-4 — los tres vectores canónicos de SHA-1.
        assert_eq!(
            a_hex(&sha1(b"")),
            "da39a3ee5e6b4b0d3255bfef95601890afd80709"
        );
        assert_eq!(
            a_hex(&sha1(b"abc")),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
        // El vector del borde de 56 bytes (fuerza el relleno a DOS bloques).
        assert_eq!(
            a_hex(&sha1(
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
            )),
            "84983e441c3bd26ebaae4aa1f95129e5e54670f1"
        );
    }

    #[test]
    fn el_largo_multiplo_de_bloque_tambien_se_rellena() {
        // 64 bytes exactos: el relleno agrega un bloque entero — el mismo
        // borde que el test de SHA-256 cubre (referencia: hashlib de Python).
        let dato = [b'x'; 64];
        assert_eq!(
            a_hex(&sha1(&dato)),
            "bb2fa3ee7afb9f54c6dfb5d021f14b1ffe40c163"
        );
    }
}
