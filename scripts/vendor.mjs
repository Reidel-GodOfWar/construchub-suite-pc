#!/usr/bin/env node
// =============================================================================
// VENDOR — Materializa el monorepo original pineado (PC-F-B.1, ADR-0004)
// =============================================================================
// QUÉ HACE: clona el commit EXACTO que `suite.pin.json` señala dentro de
// `.vendor/` (carpeta gitignored: el pin vive en el JSON, jamás en el repo).
//
// POR QUÉ: ADR-0004 — este repo no bifurca la lógica de negocio, la consume
// en un punto auditable por SHA. El build de dos pasos (vendor → build) es
// la mitigación documentada del ADR, y correrlo en la CI (job `vendor`)
// garantiza que el pin sigue siendo reproducible en cada push.
//
// CONVENCIONES DE LA SUITE que respeta:
//   - Directriz 2 de AGENTS.md: si el usuario exporta `GITHUB_TOKEN`, se usa
//     SOLO como credencial de red (el original es público; el token es
//     opcional). Viaja por cabecera HTTP, no por URL: así no queda persistido
//     en el .git/config del clon; y ante cualquier fallo el mensaje se
//     redacta — ni al repo, ni a los logs, ni a la bitácora (directriz 2).
//   - ADR-0004 §2: el clon es de SOLO LECTURA hacia el original — este script
//     solo ejecuta clone/fetch/checkout/reset, operaciones que jamás
//     empujan nada a origin. No existe aquí rama alguna de `git push`.
//   - Sin dependencias externas: corre con Node pelado (26) en local y CI,
//     igual que scripts/ci/higiene.mjs (misma convención de la fase PC-F-A).
//
// MODO DE USO:
//   node scripts/vendor.mjs              materializa y verifica (idempotente)
//   node scripts/vendor.mjs --verificar  solo da veredicto, no repara nada
// =============================================================================
import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync, rmSync } from 'node:fs'
import { join } from 'node:path'

// ---------- constantes --------------------------------------------------------

/** Raíz del repo (donde viven AGENTS.md y suite.pin.json). */
const RAIZ = join(import.meta.dirname, '..')

/** El pin del monorepo original: única referencia del código consumido. */
const PIN = JSON.parse(readFileSync(join(RAIZ, 'suite.pin.json'), 'utf8'))

/** SHA del pin en 40 hex minúsculas (defensivo: el JSON ya viene minúscula). */
const SHA_PIN = String(PIN.sha).toLowerCase()

/** Destino del clon: gitignored (.gitignore §«Vendor del monorepo original»). */
const DESTINO = join(RAIZ, '.vendor', 'construchub-suite')

/** Solo comprobar el estado sin reparar nada (lo usa la CI para el veredicto). */
const SOLO_VERIFICAR = process.argv.includes('--verificar')

// ---------- autenticación opcional (directriz 2) ------------------------------

/** Token opcional de red: se usa solo si el entorno lo exporta. */
const TOKEN = process.env.GITHUB_TOKEN || ''

/** Opciones de git con la autorización en CABECERA (nunca en la URL): así el
 *  .git/config del clon no persiste ningún secreto en disco. */
const CON_AUTENTICACION = TOKEN
  ? ['-c', `http.extraHeader=Authorization: Basic ${Buffer.from(`x-access-token:${TOKEN}`).toString('base64')}`]
  : []

/** Redacta el token (y su forma base64) de cualquier texto de error. */
function redactar(texto) {
  if (!TOKEN) return String(texto)
  const b64 = Buffer.from(`x-access-token:${TOKEN}`).toString('base64')
  return String(texto).replaceAll(TOKEN, '<redactado>').replaceAll(b64, '<redactado-b64>')
}

// ---------- utilidades --------------------------------------------------------

/**
 * Ejecuta git de forma síncrona y devuelve su salida recortada. Versión
 * ESTRICTA: si git falla, el script termina con 1 (mensaje redactado).
 * TODO git de este script corre sobre rutas LOCALES (el clon .vendor o la
 * raíz de este repo): por construcción no existe operación que escriba en
 * el original — no hay push, no hay remote update, solo lectura de red.
 */
function git(argumentos, cwd = DESTINO) {
  try {
    return execFileSync('git', argumentos, { cwd, encoding: 'utf8' }).trim()
  } catch (fallo) {
    // Fallo controlado con el secreto redactado (directriz 2: jamás al log).
    console.error(redactar(fallo.stderr || fallo.message))
    process.exit(1)
  }
}

/**
 * Ejecuta git SIN terminar el proceso: devuelve null si falla. Se usa en los
 * pasos de repliegue (verificar si el SHA ya está local, probar checkout)
 * donde un fallo no es error sino parte de la lógica.
 */
function intentar(argumentos, cwd = DESTINO) {
  try {
    return execFileSync('git', argumentos, { cwd, encoding: 'utf8' }).trim()
  } catch {
    return null
  }
}

/** HEAD del clon en 40 hex: la identidad exacta del commit materializado. */
function shaActual() {
  return git(['rev-parse', 'HEAD'])
}

/** ¿El árbol de trabajo está prístino (sin overlays de build aplicados)? */
function arbolLimpio() {
  return git(['status', '--porcelain']) === ''
}

/** ¿El destino ya existe y es un clon git usable? (si se corrompió, se rehace). */
function esClonValido() {
  if (!existsSync(DESTINO)) return false
  return intentar(['rev-parse', '--git-dir']) !== null
}

/** ¿El commit ya vive en el clon local (o toca traerlo explícito por red)? */
function existeLocal(sha) {
  return intentar(['cat-file', '-e', sha]) !== null
}

/**
 * Veredicto del pin: SHA del clon contra SHA del pin, carácter a carácter.
 * `git rev-parse HEAD` devuelve la identidad content-addressed del commit:
 * si los 40 hex coinciden, el árbol materializado ES el punto pineado — esa
 * es la garantía «byte a byte» del criterio de aceptación de PC-F-B.1.
 */
function verificar() {
  const actual = shaActual()
  if (actual !== SHA_PIN) {
    console.error(`  ✗ SHA del vendor (${actual}) ≠ SHA del pin (${SHA_PIN})`)
    process.exit(1)
  }
  console.log(`  · SHA del clon == SHA del pin: ${actual}`)
}

/**
 * Deja el clon situado (detach) en el SHA del pin. Repliegue: si el SHA no
 * llegó con el clon/fetch por defecto (pin a un commit fuera de la rama
 * principal), se trae explícito — GitHub permite fetch de un SHA exacto.
 */
function situarEnElPin() {
  if (existeLocal(SHA_PIN)) {
    git(['checkout', '--quiet', '--detach', SHA_PIN])
    return
  }
  git([...CON_AUTENTICACION, 'fetch', '--quiet', PIN.repo, SHA_PIN])
  git(['checkout', '--quiet', '--detach', 'FETCH_HEAD'])
}

// ---------- materialización ----------------------------------------------------

// Caso A: ya existe un clon válido en el SHA exacto del pin.
if (esClonValido() && shaActual() === SHA_PIN) {
  // IDEMPOTENCIA (criterio PC-F-B.1): si ya existe y el SHA coincide, no se
  // hace nada — ni clon, ni fetch, ni checkout. La segunda corrida es barata.
  console.log('— vendor ya materializado en el SHA del pin —')
  verificar()
  if (!arbolLimpio()) {
    // Los overlays de build (PC-F-B.2) se aplican SOBRE el vendor durante el
    // build: ensucian el árbol de trabajo pero no alteran la identidad del
    // commit — por eso el SHA sigue verificando y el aviso no es un error.
    console.log('  · aviso: el árbol de trabajo tiene cambios locales (overlays')
    console.log('    de build); el commit materializado sigue siendo el del pin')
  }
  process.exit(0)
}

// Caso B: hay clon pero está en otro SHA (el pin se movió en una ventana
// deliberada — PC-F-G.4 — y el vendor quedó atrás).
if (esClonValido()) {
  if (SOLO_VERIFICAR) {
    verificar() // reporta la divergencia y termina con 1
  }
  console.log('— vendor desactualizado: re-sincronizando al SHA del pin —')
  // fetch trae del original por red (lectura); situar/clean son locales al
  // clon .vendor — el original jamás recibe una escritura (ADR-0004 §2).
  git([...CON_AUTENTICACION, 'fetch', '--quiet', PIN.repo])
  situarEnElPin()
  git(['clean', '-fdq'])
  verificar()
  process.exit(0)
}

// Caso C: no hay clon (primera corrida, o el anterior se corrompió).
if (SOLO_VERIFICAR) {
  console.error('  ✗ el vendor no está materializado (se pidió solo veredicto)')
  process.exit(1)
}
console.log(`— materializando el vendor desde el pin (${PIN.fecha_pin}) —`)
// Borrar .vendor/ es seguro por diseño: es regenerable y está gitignored.
rmSync(join(RAIZ, '.vendor'), { recursive: true, force: true })
// El clon se hace por HTTPS con la autenticación (si la hay) en cabecera:
// la URL del pin queda limpia y el .git/config del clon no guarda secreto.
git([...CON_AUTENTICACION, 'clone', '--quiet', PIN.repo, DESTINO], RAIZ)
situarEnElPin()
verificar()
console.log('— vendor listo: clon de solo-lectura del original en .vendor/ —')
