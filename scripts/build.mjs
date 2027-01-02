#!/usr/bin/env node
// =============================================================================
// BUILD — Standalone de apps/plataforma desde el vendor pineado (PC-F-B.2)
// =============================================================================
// QUÉ HACE: produce el artefacto `dist/plataforma-standalone-<sha12>/` — el
// servidor Next.js del shell en modo standalone, versionado con el SHA del
// pin de `suite.pin.json` (trazabilidad ADR-0004: un artefacto siempre
// remite al punto exacto del original que lo produjo). La secuencia:
//
//   1. vendor    — materializa/verifica el clon del pin (scripts/vendor.mjs,
//                  idempotente);
//   2. overlays  — aplica cada overlay de `overlays/` sobre el vendor
//                  (hoy: plataforma-standalone → `output: "standalone"`);
//   3. install   — `pnpm install --frozen-lockfile` en el vendor (su
//                  postinstall compila los paquetes @suite/* del workspace);
//   4. build     — el build del original de apps/plataforma tal cual
//                  (`prisma generate` ×2 + `next build` + su verificación de
//                  rutas dinámicas — el overlay no toca esos pasos);
//   5. artefacto — copia standalone + static + public y escribe MANIFEST.json
//                  con el SHA completo del pin y los overlays aplicados;
//   6. reversión — `git checkout -- .` en el vendor: el árbol vuelve
//                  prístino al SHA del pin (los productos del build son
//                  gitignored del original: node_modules, .next, generated).
//
// POR QUÉ: ADR-0002 (runtime local fiel) — el escritorio ejecuta EL MISMO
// servidor de la suite en local; este script es el que lo produce sin
// bifurcar la lógica (ADR-0004): el original se consume en su punto pineado,
// se adapta solo por overlays documentados y el vendor queda intacto después.
//
// CONVENCIONES DE LA SUITE que respeta:
//   - Directriz 2 (AGENTS.md): NINGÚN secreto aquí. Las variables que el
//     build del original exige evaluar al importar módulos (JWT_SECRET, ≥32
//     caracteres, regla de src/gestion/infraestructura/auth) reciben
//     MARCADORES de solo-build, deliberadamente visibles y sin valor
//     secreto: lo que corre en producción local genera sus secretos al
//     primer arranque en %APPDATA% (PC-F-B.4/C) y jamás pasa por este
//     script. El servidor lee el entorno EN TIEMPO DE EJECUCIÓN; el
//     marcador jamás llega al runtime.
//   - ADR-0004 §2: el original es solo-lectura — este script no contiene
//     operación de red hacia el original fuera del clone/fetch de vendor.mjs.
//   - Sin dependencias externas: corre con Node 26 pelado en local y CI
//     (misma convención que vendor.mjs e higiene.mjs).
//
// MODO DE USO:
//   node scripts/build.mjs                 build completo (vendor → artefacto)
//   node scripts/build.mjs --sin-instalar  salta `pnpm install` (iteración
//                                          local con el vendor ya instalado)
// =============================================================================
import { execFileSync } from 'node:child_process'
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

// ---------- constantes --------------------------------------------------------

/** Raíz del repo (donde viven AGENTS.md, suite.pin.json y overlays/). */
const RAIZ = join(import.meta.dirname, '..')

/** El pin del monorepo original: única referencia del código consumido. */
const PIN = JSON.parse(readFileSync(join(RAIZ, 'suite.pin.json'), 'utf8'))

/** SHA corto del pin: versiona el nombre del artefacto (criterio de B.2). */
const SHA12 = PIN.sha.slice(0, 12)

/** Clon vendor del original (materializado por scripts/vendor.mjs). */
const VENDOR = join(RAIZ, '.vendor', 'construchub-suite')

/** La app del shell dentro del vendor. */
const APP = join(VENDOR, 'apps', 'plataforma')

/** Carpeta de overlays: cada subcarpeta con `aplicar.mjs` es un overlay. */
const OVERLAYS = join(RAIZ, 'overlays')

/** Destino del artefacto versionado (dist/ está gitignored). */
const DESTINO = join(RAIZ, 'dist', `plataforma-standalone-${SHA12}`)

/** Saltar `pnpm install` (iteración local: el vendor ya está instalado). */
const SIN_INSTALAR = process.argv.includes('--sin-instalar')

// ---------- higiene del entorno de los hijos -----------------------------------

// El arnés del agente marca su entorno con variables CLAUDE* y el
// postinstall de prisma (generate) instala «habilidades» en .claude/
// del proyecto al verlas — un resto IGNORADO por el original que
// sobrevive a la reversión (clean respeta los gitignored) y enloda la
// verificación de pristinidad SOLO en el entorno del agente (la CI no
// ve estas variables). El build del vendor no tiene negocio viendo la
// marca del arnés: se retira del entorno que heredan TODOS los hijos.
for (const clave of Object.keys(process.env)) {
  if (clave.startsWith('CLAUDE')) delete process.env[clave]
}

// ---------- utilidades --------------------------------------------------------

/**
 * Ejecuta un comando de forma síncrona mostrando su salida en vivo. Si falla,
 * termina con 1 y un encabezado que dice qué paso reventó (los mensajes de
 * error de pnpm/next llegan íntegros por el stdio heredado).
 */
function ejecutar(titulo, comando, argumentos, opciones = {}) {
  console.log(`\n— ${titulo} —`)
  try {
    // PC-F-F.1: en Windows los shims de npm/pnpm son .cmd y Node NO spawnea
    // archivos por lotes sin consola (EINVAL desde el arreglo de CVE-2024-
    // 27980) — van por cmd /c. La detección es por EXTENSIÓN del programa,
    // no por plataforma: `node`/`git` (exe reales) pasan igual en Windows.
    if (/\.(cmd|bat)$/i.test(comando)) {
      execFileSync('cmd', ['/c', comando, ...argumentos], { stdio: 'inherit', ...opciones })
    } else {
      execFileSync(comando, argumentos, { stdio: 'inherit', ...opciones })
    }
  } catch {
    console.error(`\n✗ el paso falló: ${titulo}`)
    process.exit(1)
  }
}

/** Tamaño recursivo en bytes de una ruta (du casero, sin depender del SO). */
function tamanoBytes(ruta) {
  let total = 0
  const ver = (actual) => {
    const stat = statSync(actual, { throwIfNoEntry: false })
    if (!stat) return
    if (stat.isDirectory()) for (const e of readdirSync(actual)) ver(join(actual, e))
    else total += stat.size
  }
  ver(ruta)
  return total
}

/** Bytes legibles (MiB con un decimal — el artefacto se mide en cientos). */
function legible(bytes) {
  return `${(bytes / 1024 / 1024).toFixed(1)} MiB`
}

// ---------- 1. vendor del pin -------------------------------------------------

ejecutar('vendor: materializando el clon del pin', process.execPath, ['scripts/vendor.mjs'], { cwd: RAIZ })

// ---------- 2. overlays sobre el vendor ---------------------------------------

/** Overlays existentes: subcarpetas de overlays/ con aplicar.mjs (regla del índice). */
const overlays = existsSync(OVERLAYS)
  ? readdirSync(OVERLAYS, { withFileTypes: true })
      .filter((e) => e.isDirectory() && existsSync(join(OVERLAYS, e.name, 'aplicar.mjs')))
      .map((e) => e.name)
  : []

console.log('\n— overlays: aplicando sobre el vendor —')
if (overlays.length === 0) {
  console.error('  ✗ no hay overlays que aplicar (build.mjs exige al menos plataforma-standalone)')
  process.exit(1)
}
for (const nombre of overlays) {
  // Contrato del overlay: node aplicar.mjs <vendor>; él verifica su propio
  // resultado y falla solo si la forma del archivo cambió (pin movido).
  ejecutar(`overlay ${nombre}`, process.execPath, [join(OVERLAYS, nombre, 'aplicar.mjs'), VENDOR], { cwd: RAIZ })
}

// ---------- 3. pnpm garantizado ----------------------------------------------

/** La versión exacta que el original declara en su packageManager. */
const VENDOR_PKG = JSON.parse(readFileSync(join(VENDOR, 'package.json'), 'utf8'))
const PNPM_EXIGIDO = VENDOR_PKG.packageManager // «pnpm@12.28.0»
const VERSION_PNPM = PNPM_EXIGIDO.split('@')[1]

// El nombre del shim en ESTA plataforma (en Windows son .cmd — ver el
// comentario de ejecutar; la prueba de versión sí puede leer su stdout).
const SHIM_PNPM = process.platform === 'win32' ? 'cmd' : 'pnpm'
const PREFIJO_PNPM = process.platform === 'win32' ? ['/c', 'pnpm'] : []
let pnpmDisponible = ''
try {
  pnpmDisponible = execFileSync(SHIM_PNPM, [...PREFIJO_PNPM, '--version'], { encoding: 'utf8' }).trim()
} catch {
  pnpmDisponible = ''
}
// Los shims por su nombre de ESTA plataforma (en Windows son .cmd — el
// comentario de ejecutar explica el porqué del cmd /c).
const NPM_CMD = process.platform === 'win32' ? 'npm.cmd' : 'npm'
const PNPM_CMD = process.platform === 'win32' ? 'pnpm.cmd' : 'pnpm'
if (pnpmDisponible !== VERSION_PNPM) {
  // Sin corepack de serie en Node 26: se instala la versión EXACTA del
  // packageManager del original — misma determinación que corepack, sin él.
  ejecutar(
    `pnpm: instalando la versión exacta del original (${PNPM_EXIGIDO})`,
    NPM_CMD,
    ['install', '--global', PNPM_EXIGIDO],
    { cwd: RAIZ },
  )
}

// ---------- 4. install del vendor --------------------------------------------

if (!SIN_INSTALAR) {
  // --frozen-lockfile: el lockfile del pin es la receta exacta; cualquier
  // deriva es error (reproducibilidad del criterio de aceptación en CI).
  // El postinstall del original compila los paquetes @suite/* que el shell
  // importa — es parte del build del original, no de este repo.
  ejecutar(
    'install: dependencias del original (con su postinstall de paquetes @suite/*)',
    PNPM_CMD,
    ['install', '--frozen-lockfile'],
    { cwd: VENDOR },
  )
}

// ---------- 5. build de apps/plataforma --------------------------------------

/**
 * Marcadores de SOLO-BUILD (directriz 2 — ver cabecera): el build del
 * original importa módulos que validan su entorno al cargarse (JWT_SECRET,
 * COMPILAR basta un valor presente; para CORRER, el runtime recibe sus
 * secretos por entorno (humo con valores efímeros aleatorios; PC-F-B.4 los
 * generará al primer arranque en %APPDATA%). Estos marcadores NO son
 * secretos: son texto público y sin función fuera de la evaluación de build.
 * Solo se aplican cuando el entorno NO trae ya un valor (en producción de
 * escritorio nunca llegan a usarse: el runtime inyecta los reales).
 */
const MARCADORES_BUILD = {
  JWT_SECRET: 'marcador-de-build-publico-sin-valor-secreto-0000000000',
  BETTER_AUTH_SECRET: 'marcador-de-build-publico-sin-valor-secreto-0000000000',
}

/** Entorno del build: el del proceso + marcadores donde falten valor real. */
const entornoBuild = { ...process.env }
for (const [clave, marcador] of Object.entries(MARCADORES_BUILD)) {
  if (!entornoBuild[clave]) entornoBuild[clave] = marcador
}

// El build del original, tal cual lo define su package.json: prisma generate
// (identidad) + prisma generate (gestión, por PRISMA_SCHEMA_FILE) + next
// build (con el overlay standalone ya aplicado) + verificar-build-dinamico.
// Se usa --filter desde la raíz del workspace para que pnpm resuelva las
// dependencias @suite/* montadas.
ejecutar(
  'build: apps/plataforma del original (prisma generate ×2 + next build + verificación dinámica)',
  PNPM_CMD,
  ['--filter', 'plataforma-construchub', 'run', 'build'],
  { cwd: VENDOR, env: entornoBuild },
)

// ---------- 6. artefacto versionado -------------------------------------------

console.log('\n— artefacto: empaquetando el standalone versionado por el pin —')

/** Raíz de la salida standalone del build del shell. */
const STANDALONE = join(APP, '.next', 'standalone')

/**
 * Punto de entrada en monorepo pnpm: Next materializa el standalone
 * preservando la ruta del workspace → server.js vive en apps/plataforma/
 * dentro de la salida. Si el layout cambia (versión de Next del pin), este
 * error lo delata en vez de empaquetar a ciegas.
 */
const SERVIDOR = join(STANDALONE, 'apps', 'plataforma', 'server.js')
if (!existsSync(SERVIDOR)) {
  console.error(`  ✗ no existe el punto de entrada esperado: ${SERVIDOR}`)
  console.error('    (¿cambió el layout standalone de Next en el pin? — revisar overlays/README)')
  process.exit(1)
}

// El standalone trae el servidor y su node_modules trazado, pero NO los
// assets estáticos ni el público: van junto al server.js (patrón standalone
// de Next). Se empaquetan en la MISMA posición relativa para que
// `node standalone/apps/plataforma/server.js` sirva la suite completa.
const ESTATICOS = join(APP, '.next', 'static')
const PUBLICO = join(APP, 'public')
if (!existsSync(ESTATICOS) || !existsSync(PUBLICO)) {
  console.error('  ✗ faltan .next/static o public del shell en el vendor')
  process.exit(1)
}

// Reemplazo atómico del artefacto de ESTE pin (los de otros SHAs coexisten
// para comparar durante una ventana de actualización del pin, PC-F-G.4).
rmSync(DESTINO, { recursive: true, force: true })
mkdirSync(DESTINO, { recursive: true })
cpSync(STANDALONE, join(DESTINO, 'standalone'), { recursive: true })
mkdirSync(join(DESTINO, 'standalone', 'apps', 'plataforma', '.next'), { recursive: true })
cpSync(ESTATICOS, join(DESTINO, 'standalone', 'apps', 'plataforma', '.next', 'static'), { recursive: true })
cpSync(PUBLICO, join(DESTINO, 'standalone', 'apps', 'plataforma', 'public'), { recursive: true })

/** Versión del shell empacado (0.6.3 en el pin): la muestra la vista Ajustes. */
const VERSION_PLATAFORMA = JSON.parse(readFileSync(join(APP, 'package.json'), 'utf8')).version

/** MANIFEST: la trazabilidad del criterio — artefacto ↔ pin ↔ overlays. */
const manifiesto = {
  artefacto: `plataforma-standalone-${SHA12}`,
  generado: new Date().toISOString(),
  pin: { repo: PIN.repo, sha: PIN.sha, fecha: PIN.fecha_pin, descripcion: PIN.descripcion },
  plataforma_version: VERSION_PLATAFORMA,
  overlays_aplicados: overlays,
  comando_arranque: 'node standalone/apps/plataforma/server.js',
  entorno_arranque: {
    nota: 'El runtime recibe TODO por entorno (directriz 2): PORT, HOSTNAME=127.0.0.1, DATABASE_URL local, JWT_SECRET y BETTER_AUTH_SECRET generados al primer arranque (PC-F-B.4). Ningún secreto vive en el artefacto.',
  },
  migraciones: {
    nota: 'Las migraciones viven en el vendor (apps/plataforma/prisma/migrations) hasta PC-F-D.1, que las empaqueta para el primer arranque del escritorio.',
  },
}
const MANIFEST = JSON.stringify(manifiesto, null, 2)
writeFileSync(join(DESTINO, 'MANIFEST.json'), MANIFEST)

console.log(`  · artefacto: ${DESTINO}`)
console.log(`  · pin: ${PIN.sha} (${SHA12})`)
console.log(`  · overlays: ${overlays.join(', ')}`)
console.log(`  · tamaño: ${legible(tamanoBytes(DESTINO))}`)
console.log('  · MANIFEST.json escrito (SHA completo del pin + overlays aplicados)')

// ---------- 7. reversión del vendor -------------------------------------------

console.log('\n— reversión: devolviendo el vendor al SHA del pin —')
// git checkout -- . revierte los archivos rastreados (los overlays que
// MODIFICAN archivos del pin); git clean -fdq retira los que los overlays
// AÑADIERON (nuevos módulos y rutas — PC-F-D.4 trajo los primeros) y
// cualquier otro resto no rastreado. Los productos del build (node_modules,
// .next, src/generated) están gitignored del ORIGINAL: clean SIN -x no los
// toca — el árbol vuelve exactamente al pin. Misma forma de revertir que
// usa scripts/vendor.mjs al re-sincronizar (Caso B); solo operaciones
// locales sobre el clon .vendor (ADR-0004 §2: solo-lectura).
try {
  execFileSync('git', ['checkout', '--', '.'], { cwd: VENDOR, stdio: 'inherit' })
  execFileSync('git', ['clean', '-fdq'], { cwd: VENDOR, stdio: 'inherit' })
  // El único resto IGNORADO que puede quedar es el .claude/ del arnés
  // del agente (creado por builds anteriores a la limpieza del entorno
  // de arriba — la CI jamás lo ve): se retira a mano para que la
  // verificación de pristinidad mida el árbol, no el entorno.
  const restoClaude = join(VENDOR, '.claude')
  if (existsSync(restoClaude)) rmSync(restoClaude, { recursive: true, force: true })
  const porcelana = execFileSync('git', ['status', '--porcelain'], { cwd: VENDOR, encoding: 'utf8' }).trim()
  const sha = execFileSync('git', ['rev-parse', 'HEAD'], { cwd: VENDOR, encoding: 'utf8' }).trim()
  if (porcelana !== '' || sha !== PIN.sha) {
    console.error('  ✗ el vendor no quedó prístino en el SHA del pin')
    process.exit(1)
  }
  console.log(`  · árbol rastreado prístino y HEAD == pin: ${sha}`)
} catch {
  console.error('  ✗ falló la reversión del vendor (git checkout/clean/status/rev-parse)')
  process.exit(1)
}

// ---------- cierre -------------------------------------------------------------

console.log('\n— build completo —')
console.log(`  artefacto: ${DESTINO}`)
console.log('  arranque: node standalone/apps/plataforma/server.js (con entorno de runtime)')
console.log('  humo:     node scripts/humo-standalone.mjs (PG efímero + sondeos HTTP)')
