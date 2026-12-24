// =============================================================================
// CONFIGURACIÓN LOCAL DEL USUARIO — secretos de sesión al primer arranque (PC-F-B.4)
// =============================================================================
// QUÉ HACE: resuelve el directorio de configuración local del usuario y gestiona
// los secretos de sesión de la suite (JWT_SECRET y BETTER_AUTH_SECRET):
//
//   - Al PRIMER arranque se generan aleatorios (crypto.randomBytes(48) en hex,
//     96 caracteres — muy por encima de la regla del original de ≥32).
//   - Se persisten en <config>/secretos.json con permisos de solo-lectura del
//     usuario (0600 en POSIX) — JAMÁS en el repo, JAMÁS en los logs
//     (directriz 2 de AGENTS.md).
//   - Los arranques siguientes REUTILIZAN los mismos secretos: la sesión del
//     usuario no se invalida cada vez que abre la app.
//
// POR QUÉ: el plan maestro (sección PC-F-B.4) fija «secretos de sesión generados
// al primer arranque y guardados en %APPDATA% (jamás en repo)». El humo de B.2
// ensayó el patrón con secretos efímeros EN MEMORIA (una sola corrida); este
// módulo lo convierte en producto: persistencia con permisos de usuario,
// escritura atómica (nunca un archivo a medio escribir) y validación al leer.
//
// DIRECTORIO SEGÚN SO (equivalente de %APPDATA% para pruebas fuera de Windows):
//   - Windows: %APPDATA%\construchub-suite-pc   (variable APPDATA del sistema)
//   - macOS:   ~/Library/Application Support/construchub-suite-pc
//   - Linux:   $XDG_CONFIG_HOME/construchub-suite-pc o ~/.config/construchub-suite-pc
//   - Override explícito (pruebas automatizadas): parámetro o variable
//     CONSTRUHUB_CONFIG_DIR — lo usa la prueba de aceptación para no tocar la
//     configuración real de quien corre.
//
// CONVENCIONES DE LA SUITE que respeta:
//   - Directriz 2 (AGENTS.md): ningún secreto en repo/logs/bitácora. Este
//     módulo no imprime jamás los valores; quien depura ve rutas, no secretos.
//   - Regla del original (src/gestion/infraestructura/auth): los secretos de
//     ≥32 caracteres son obligatorios, sin fallback — la validación al leer
//     reproduce exactamente esa regla para fallar igual de temprano.
//   - PC-F-C.3 heredará este directorio para los perfiles territoriales
//     (perfiles.json vivirá junto a secretos.json).
// =============================================================================
import { chmodSync, existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { homedir } from 'node:os'
import { randomBytes } from 'node:crypto'

/** Nombre del directorio de la app dentro de la configuración del usuario. */
export const NOMBRE_APP = 'construchub-suite-pc'

/** Regla del original: los secretos de autenticación exigen ≥32 caracteres. */
export const LONGITUD_MINIMA = 32

/** Nombre del archivo de secretos dentro del directorio de configuración. */
const ARCHIVO_SECRETOS = 'secretos.json'

/**
 * Resuelve el directorio de configuración del usuario y lo crea si no existe.
 *
 * Orden de precedencia: override explícito (parámetro de la API o del CLI) >
 * variable CONSTRUHUB_CONFIG_DIR > directorio canónico del SO. En POSIX se
 * fuerza modo 0700 (solo el usuario entra); en Windows los ACL de %APPDATA%
 * ya garantizan el acceso por usuario y chmod es un no-op documentado.
 *
 * @param {string|null} override Ruta explícita (pruebas/CLI) o null.
 * @returns {string} Ruta absoluta del directorio de configuración.
 */
export function directorioConfig(override = null) {
  const pedido = override ?? process.env.CONSTRUHUB_CONFIG_DIR ?? null
  if (pedido) {
    mkdirSync(pedido, { recursive: true })
    if (process.platform !== 'win32') chmodSync(pedido, 0o700)
    return pedido
  }
  // Directorio canónico por plataforma (el equivalente de %APPDATA%).
  let base
  if (process.platform === 'win32') {
    // Windows: %APPDATA% (Roaming). Si faltara la variable, el fallo es del
    // entorno y se reporta tal cual — no se inventa una ruta silenciosa.
    if (!process.env.APPDATA) {
      throw new Error('falta la variable APPDATA: no se puede resolver la configuración del usuario en Windows')
    }
    base = process.env.APPDATA
  } else if (process.platform === 'darwin') {
    base = join(homedir(), 'Library', 'Application Support')
  } else {
    // Linux/BSD: convención XDG (XDG_CONFIG_HOME o ~/.config).
    base = process.env.XDG_CONFIG_HOME ?? join(homedir(), '.config')
  }
  const dir = join(base, NOMBRE_APP)
  mkdirSync(dir, { recursive: true })
  if (process.platform !== 'win32') chmodSync(dir, 0o700)
  return dir
}

/**
 * Carga los secretos de sesión; si no existen (PRIMER arranque), los genera y
 * los persiste con permisos de usuario. Arranques siguientes reutilizan.
 *
 * @param {string} dirConfig Directorio de configuración (de directorioConfig).
 * @returns {{jwt_secret: string, better_auth_secret: string, generado_en: string}}
 */
export function cargarSecretos(dirConfig) {
  const ruta = join(dirConfig, ARCHIVO_SECRETOS)

  if (existsSync(ruta)) {
    // Arranque siguiente: validar la forma antes de usar (regla del original).
    let leido
    try {
      leido = JSON.parse(readFileSync(ruta, 'utf8'))
    } catch {
      throw new Error(
        `${ruta} no es JSON legible — el archivo de secretos está dañado. ` +
          'Bórralo para regenerarlo al próximo arranque (las sesiones activas se pierden).',
      )
    }
    for (const campo of ['jwt_secret', 'better_auth_secret']) {
      const valor = leido?.[campo]
      if (typeof valor !== 'string' || valor.length < LONGITUD_MINIMA) {
        throw new Error(
          `${ruta}: el campo ${campo} falta o no llega a ${LONGITUD_MINIMA} caracteres ` +
            '(regla de la suite: secretos de ≥32, sin fallback). ' +
            'Bórralo para regenerarlo al próximo arranque.',
        )
      }
    }
    return leido
  }

  // PRIMER arranque: generar y persistir. La escritura es atómica (tmp +
  // rename): un corte de luz a mitad de escritura jamás deja un archivo a
  // medio escribir que brisque el arranque siguiente.
  const secretos = {
    version: 1,
    generado_en: new Date().toISOString(),
    jwt_secret: randomBytes(48).toString('hex'),
    better_auth_secret: randomBytes(48).toString('hex'),
  }
  const tmp = `${ruta}.tmp-${process.pid}`
  writeFileSync(tmp, `${JSON.stringify(secretos, null, 2)}\n`, { mode: 0o600 })
  if (process.platform !== 'win32') chmodSync(tmp, 0o600) // el modo de creación pasa por el umask: se fuerza
  renameSync(tmp, ruta)
  return secretos
}
