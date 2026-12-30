#!/usr/bin/env node
// =============================================================================
// SEMILLA — generador del usuario inicial del territorio (PC-F-D.2)
// =============================================================================
// QUÉ HACE: genera, en modo `--generar`, las credenciales del ADMINISTRADOR
// inicial del territorio (decisión del orquestador: arranque vacío) y las
// piezas que la siembra necesita:
//
//   - CONTRASEÑA legible por humanos: 4 grupos de 4 caracteres de un
//     alfabeto SIN ambiguos (sin i/l/o/0/1), separados por guiones — la
//     escribe a mano el usuario en /ingresar; 16 caracteres efectivos del
//     alfabeto de 30 ≈ 79 bits de entropía, sobrada para un admin local.
//   - HASH de la contraseña en el formato EXACTO de Better Auth del pin
//     (ver abajo): es lo que viaja a la base, jamás la contraseña.
//   - IDs del usuario y de su cuenta credential (hex aleatorio, la misma
//     forma de los fixtures del e2e del original).
//   - El archivo `semilla-<base>.json` en la configuración local del
//     usuario: correo + contraseña + el flag `mostrada` que la cáscara
//     usa para entregar las credenciales POR PANTALLA una sola vez (la
//     página de credenciales de PC-F-D.2). Escritura atómica (tmp+rename)
//     y permisos de solo-lectura del usuario (0600 en POSIX) — el MISMO
//     patrón de secretos.json (PC-F-B.4) y perfiles.json (PC-F-C.3).
//
// SALIDA DEL MODO --generar: UNA línea JSON por stdout con SOLO lo que el
// motor (semilla.rs) necesita para los INSERT:
//
//   {"correo":"…","hash":"…","id_usuario":"…","id_cuenta":"…"}
//
// La CONTRASEÑA NO VIAJA por stdout: vive únicamente en el archivo de la
// configuración local (directriz 2 — igual que los secretos de sesión, que
// tampoco se registran). El motor captura stdout sin pasarlo al registro.
//
// POR QUÉ un generador Node y no Rust directo (la decisión de la sección):
// el crate del motor es std puro a propósito (PC-F-C.2: cero dependencias),
// y tanto la ALEATORIEDAD criptográfica (crypto.randomBytes) como el SCRYPT
// de Better Auth (crypto.scryptSync) viven de serie en Node — el mismo
// motor que arranca el sidecar (ADR-0002). Reimplementar scrypt a mano en
// Rust sería 300 líneas de criptografía propia sin necesidad alguna.
//
// POR QUÉ replicar el formato de hash y no importar better-auth: el hash lo
// verifica el SERVIDOR DEL PROPIO ORIGINAL contra su propio better-auth
// pineado (1.7.30 → @better-auth/utils 0.5.2, rama node):
//
//     salt   = randomBytes(16).toString("hex")            // 32 hex
//     clave  = scrypt(password.normalize("NFKC"), salt, 64, { N:16384, r:16, p:1 })
//     hash   = `${salt}:${clave.toString("hex")}`          // 32hex:128hex
//
// (ojo: r=16 — NO el 8 por defecto de scrypt; y el salt viaja como CADENA
// hex, no como bytes). Importar el módulo desde el vendor ataría la semilla
// al layout de dist de una versión concreta; el FORMATO del hash es el
// contrato estable (lo que la base guarda desde F-D.1 del original) y la
// prueba de aceptación de la sección (tests/semilla.rs) lo demuestra de
// punta a punta en cada corrida: INGRESAR con las credenciales sembradas
// contra el artefacto real del pin. Si una ventana futura del pin cambia el
// formato, esa prueba falla ruidosamente y el formato se actualiza AQUÍ, en
// un solo lugar documentado (PC-F-G.4).
//
// CONVENCIONES DE LA SUITE que respeta:
//   - Directriz 2 (AGENTS.md): ningún secreto en el registro — este script
//     no imprime la contraseña jamás; los errores van a stderr sin valores.
//   - ADR-0004: replica el formato DEL PIN, no una idea propia de hash; el
//     usuario y su cuenta nacen con la MISMA forma que siembra el e2e del
//     original (e2e/seed.ts: user con rol ADMIN + account credential).
//   - Misma forma de escritura atómica de configuracion.mjs (B.4).
//
// MODO DE USO (lo llama el motor, no el usuario):
//   node sidecar/semilla.mjs --generar --config-dir <dir> --base <nombre>
// =============================================================================
import { randomBytes, scryptSync } from 'node:crypto'
import { chmodSync, mkdirSync, renameSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

// ---------- constantes --------------------------------------------------------

/** Alfabeto SIN caracteres ambiguos: nada de i/l/o (parecidos entre letras),
 *  nada de 0/1 (parecidos con O/l) — lo que se escribe a mano no se adivina. */
const ALFABETO = 'abcdefghjkmnpqrstuvwxyz23456789'

/** Grupos y largo de la contraseña: 4 grupos de 4 → 16 caracteres efectivos. */
const GRUPOS = 4
const LARGO_GRUPO = 4

/** Parámetros del scrypt de Better Auth del pin (@better-auth/utils 0.5.2):
 *  N=16384, r=16, p=1, dkLen=64 — y el maxmem que esos parámetros exigen
 *  (128·N·r·2, la misma fórmula del original para que node no lo rechace). */
const SCRYPT = { N: 16384, r: 16, p: 1, dkLen: 64, maxmem: 128 * 16384 * 16 * 2 }

/** Correo del administrador inicial: fijo y obviamente local — el usuario lo
 *  escribe en /ingresar; no colisiona con dominio real alguno. */
const CORREO_ADMIN = 'admin@construchub.local'

/** Nombre visible del administrador (lo saluda el panel de la suite). */
const NOMBRE_ADMIN = 'Administrador'

// ---------- utilidades --------------------------------------------------------

/** Un carácter del alfabeto, uniforme: muestreo por rechazo (byte ≥ múltiplo
 *  del alfabeto se descarta) — sin el sesgo del módulo simple. */
function caracterUniforme(bytes, posicion) {
  // El tope del rechazo: el mayor múltiplo del alfabeto que cabe en un byte.
  const tope = Math.floor(256 / ALFABETO.length) * ALFABETO.length
  // Esta función recibe bytes ya pre-filtrados (ver contrasenaLegible), por
  // eso el rechazo real vive allí; aquí solo la proyección uniforme.
  return ALFABETO[bytes[posicion] % ALFABETO.length]
}

/** Contraseña legible: GRUPOS×LARGO_GRUPO caracteres uniformes (rechazo del
 *  sesgo del módulo) separados por guiones — cómoda de copiar a mano. */
function contrasenaLegible() {
  const necesarios = GRUPOS * LARGO_GRUPO
  const tope = Math.floor(256 / ALFABETO.length) * ALFABETO.length
  // Recolectar bytes que NO cargan el sesgo (byte < tope): randomBytes trae
  // de sobra (el doble de lo necesario) y se descarta lo ambiguo.
  const crudo = randomBytes(necesarios * 2)
  const aceptados = []
  for (const byte of crudo) {
    if (byte < tope) aceptados.push(byte)
    if (aceptados.length === necesarios) break
  }
  // (randomBytes es uniforme: 2× de margen deja la probabilidad de quedarse
  // corto en ~1e-12; si ocurriera, una segunda tanda la completa.)
  while (aceptados.length < necesarios) {
    const byte = randomBytes(1)[0]
    if (byte < tope) aceptados.push(byte)
  }
  const grupos = []
  for (let grupo = 0; grupo < GRUPOS; grupo++) {
    let texto = ''
    for (let posicion = 0; posicion < LARGO_GRUPO; posicion++) {
      texto += caracterUniforme(aceptados, grupo * LARGO_GRUPO + posicion)
    }
    grupos.push(texto)
  }
  return grupos.join('-')
}

/** El hash de Better Auth del pin, byte a byte con su implementación:
 *  salt hex de 16 bytes, scrypt NFKC(N=16384, r=16, p=1) a 64 bytes y el
 *  par «salt:clave» en hex — la forma que verifyPassword del original parsea. */
function hashBetterAuth(contrasena) {
  const salt = randomBytes(16).toString('hex')
  const clave = scryptSync(contrasena.normalize('NFKC'), salt, SCRYPT.dkLen, SCRYPT)
  return `${salt}:${clave.toString('hex')}`
}

/** Escritura atómica con permisos de usuario (tmp + rename + 0600 en POSIX):
 *  el MISMO patrón de secretos.json (configuracion.mjs, B.4) — un corte a
 *  mitad de escritura jamás deja el archivo a medio hacer. */
function escribirAtomico(ruta, contenido) {
  const tmp = `${ruta}.tmp-${process.pid}`
  writeFileSync(tmp, contenido, { mode: 0o600 })
  if (process.platform !== 'win32') chmodSync(tmp, 0o600) // el umask no decide
  renameSync(tmp, ruta)
}

// ---------- análisis de argumentos ---------------------------------------------

/** Modos y opciones del CLI (misma forma de analizar que sidecar.mjs). */
function analizarArgumentos(argv) {
  const opciones = {}
  const errores = []
  const banderas = new Set(['--generar', '--ayuda'])
  const conValor = new Set(['--config-dir', '--base'])
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i]
    if (banderas.has(arg)) {
      opciones[arg.slice(2)] = true
    } else if (conValor.has(arg)) {
      const valor = argv[i + 1]
      if (!valor || valor.startsWith('--')) {
        errores.push(`la opción ${arg} exige un valor`)
      } else {
        opciones[arg.slice(2)] = valor
        i++
      }
    } else {
      errores.push(`opción desconocida: ${arg}`)
    }
  }
  return { opciones, errores }
}

/** Texto de ayuda (en pantalla con --ayuda o ante uso incorrecto). */
function textoAyuda() {
  return [
    'Uso: node sidecar/semilla.mjs --generar --config-dir <dir> --base <nombre>',
    '',
    'Genera las credenciales del administrador inicial del territorio (PC-F-D.2,',
    'arranque vacío) y deja en <dir>/semilla-<base>.json el registro local del',
    'usuario (correo + contraseña + flag mostrada). Por stdout sale UNA línea',
    'JSON con {correo, hash, id_usuario, id_cuenta} para los INSERT del motor.',
    '',
    'Opciones:',
    '  --config-dir <dir>   directorio de configuración del usuario (%APPDATA%)',
    '  --base <nombre>      nombre de la base del territorio (isla_juventud…)',
    '  --generar            el único modo: generar credenciales + archivo',
    '  --ayuda              esta ayuda',
    '',
    'Salida: 0 generado · 1 fallo (diagnóstico a stderr, sin secretos) · 2 uso incorrecto.',
  ].join('\n')
}

// ---------- programa -----------------------------------------------------------

const { opciones, errores } = analizarArgumentos(process.argv.slice(2))

if (opciones.ayuda) {
  console.log(textoAyuda())
  process.exit(0)
}
if (errores.length > 0 || !opciones.generar) {
  console.error(`✗ uso incorrecto:\n  ${[...errores, opciones.generar ? null : 'falta el modo --generar'].filter(Boolean).join('\n  ')}\n\n${textoAyuda()}`)
  process.exit(2)
}

// La base del territorio nombra el archivo de la semilla (semilla-<base>.json):
// la MISMA regla que aplica el motor (semilla.rs) al leerlo. Se exige la forma
// segura para nombres de archivo — minúsculas/dígitos/guiones, sin espacios ni
// separadores de ruta — con el diagnóstico en español de siempre.
const base = opciones.base ?? ''
if (!/^[a-z0-9_-]{1,63}$/.test(base)) {
  console.error(
    '✗ el nombre de la base «' + base + '» no sirve para la semilla: use solo ' +
      'minúsculas, dígitos, guiones y guiones bajos (hasta 63 caracteres) — la ' +
      'misma regla con que el motor nombra semilla-<base>.json',
  )
  process.exit(2)
}
const dirConfig = opciones['config-dir'] ?? ''
if (!dirConfig) {
  console.error('✗ falta --config-dir (el directorio de configuración del usuario)')
  process.exit(2)
}

try {
  mkdirSync(dirConfig, { recursive: true })

  // Las piezas de la siembra: credenciales frescas cada vez que el motor lo
  // llama (que es SOLO cuando la base está vacía — si el archivo previo
  // existía, su contraseña ya murió con la base que la pedía: se sobreescribe).
  const contrasena = contrasenaLegible()
  const hash = hashBetterAuth(contrasena)
  const idUsuario = randomBytes(16).toString('hex')
  const idCuenta = randomBytes(16).toString('hex')

  // El registro local del usuario: la contraseña vive SOLO aquí (0600) —
  // la cáscara la muestra por pantalla una vez (flag mostrada, PC-F-D.2).
  const ruta = join(dirConfig, `semilla-${base}.json`)
  escribirAtomico(
    ruta,
    `${JSON.stringify(
      {
        version: 1,
        generado_en: new Date().toISOString(),
        base,
        correo: CORREO_ADMIN,
        nombre: NOMBRE_ADMIN,
        contrasena,
        mostrada: false,
      },
      null,
      2,
    )}\n`,
  )

  // La línea del contrato con el motor: SOLO lo que los INSERT necesitan.
  // (nombre también viaja: el INSERT del usuario lo fija — un solo contrato
  // con todo lo de la base, y nada de lo que no le importa.)
  process.stdout.write(
    `${JSON.stringify({ correo: CORREO_ADMIN, nombre: NOMBRE_ADMIN, hash, id_usuario: idUsuario, id_cuenta: idCuenta })}\n`,
  )
} catch (fallo) {
  // Diagnóstico sin valores (directriz 2): el mensaje del SO basta.
  console.error(`✗ la semilla no pudo generarse: ${fallo.message}`)
  process.exit(1)
}
