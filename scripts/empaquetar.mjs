#!/usr/bin/env node
// =============================================================================
// EMPAQUETAR — el staging del paquete de la app (PC-F-F.1)
// =============================================================================
// QUÉ HACE: tiende, junto al exe de la cáscara, TODO lo que el producto
// necesita para vivir SOLO en la máquina del usuario (ADR-0002: runtime
// local fiel — nada se descarga a tiempo de ejecución). El destino es
// `src-tauri/paquete/` (gitignored): `tauri build` lo copia al lado del
// instalador por el mapa `bundle.resources` de tauri.conf.json, con la
// FORMA EXACTA que `resolver_raiz` de la cáscara espera — el instalador
// pone el «repo del producto» junto al exe:
//
//   suite.pin.json            la marca de la raíz (resolver_raiz la halla)
//   sidecar/*.mjs             el runtime Node del escritorio (B.4, tal cual)
//   dist/<artefacto>/         el standalone del pin (84 MiB — el build de B.2)
//   scripts/pg-embebido.mjs   el gobierno del clúster (B.3, tal cual)
//   migraciones/              EL KIT: el prisma CLI de la versión del pin +
//                             prisma.config.ts + prisma/{schema,migrations}
//                             copiados VERBATIM del vendor (ADR-0004) —
//                             `prisma migrate deploy` corre con el Node del
//                             paquete, sin pnpm ni vendor en la máquina
//   pg/                       los binarios Windows de scripts/pg.pin.json,
//                             materializados + RECORTE fino de share/locale
//                             (la decisión pendiente de B.3, ejecutada aquí)
//   runtime/node.exe          el Node de scripts/node.pin.json (26, la major
//                             del pin) — el sidecar, el kit y el gobierno
//                             corren con ÉL: la máquina no necesita Node
//
// MEDICIÓN DE PESO (criterio de F.1): la tabla por componente + el total
// del paquete queda en la salida del job (la bitácora la copia) — el peso
// del instalador lo mide la prueba de instalación sobre el .exe/.msi que
// `tauri build` produce.
//
// MODO DE USO (la CI de Windows, tras vendor + build):
//   node scripts/empaquetar.mjs            tiende todo + mide + verifica
//   node scripts/empaquetar.mjs --verificar  solo el contrato del paquete
//
// CONVENCIONES DE LA SUITE que respeta:
//   - ADR-0004: TODO lo que viene del original (migraciones, schema,
//     prisma.config.ts, sidecar, artefacto) se COPIA del vendor pineado,
//     jamás se re-escribe; los binarios (PG, Node) viven por PIN con
//     SHA-256 verificado (pg.pin.json, node.pin.json) — reproducible.
//   - Directriz 2: sin secretos — el staging no toca credencial alguna.
//   - Sin dependencias externas: Node pelado (fetch, tar/xz del sistema),
//     igual que pg-embebido.mjs; el `npm install` del kit usa el npm que
//     trae el propio Node del runner.
// =============================================================================
import { spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import {
  copyFileSync,
  cpSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { basename, join } from 'node:path'

// ---------- constantes --------------------------------------------------------

/** Raíz del repo (donde viven AGENTS.md, suite.pin.json y scripts/). */
const RAIZ = join(import.meta.dirname, '..')

/** El staging: lo copia `tauri build` por bundle.resources (gitignored). */
const PAQUETE = join(RAIZ, 'src-tauri', 'paquete')

/** El clon vendor del pin (materializado por scripts/vendor.mjs). */
const VENDOR = join(RAIZ, '.vendor', 'construchub-suite')

/** La app del shell dentro del vendor: dueña del prisma y sus migraciones. */
const APP = join(VENDOR, 'apps', 'plataforma')

/** El artefacto standalone que produce scripts/build.mjs (B.2). */
const DIST = join(RAIZ, 'dist')

/** El pin del PG embebido (B.3) y el del Node del paquete (F.1). */
const PIN_PG = JSON.parse(readFileSync(join(RAIZ, 'scripts', 'pg.pin.json'), 'utf8'))
const PIN_NODE = JSON.parse(readFileSync(join(RAIZ, 'scripts', 'node.pin.json'), 'utf8'))

const SOLO_VERIFICAR = process.argv.includes('--verificar')

// ---------- utilidades --------------------------------------------------------

/** Ejecuta y muere con el paso que reventó (patrón del bootstrap de E.2).
 *  En Windows los shims .cmd (npm) van por cmd /c — Node no spawnea lotes
 *  sin consola (la misma lección de build.mjs, PC-F-F.1). */
function ejecutar(titulo, programa, argumentos, opciones = {}) {
  console.log(`— ${titulo} —`)
  const esLote = /\.(cmd|bat)$/i.test(programa)
  const salida = esLote
    ? spawnSync('cmd', ['/c', programa, ...argumentos], { encoding: 'utf8', ...opciones })
    : spawnSync(programa, argumentos, { encoding: 'utf8', ...opciones })
  if (salida.status !== 0) {
    console.error(String(salida.stdout || '').slice(-2000))
    console.error(String(salida.stderr || '').slice(-2000))
    console.error(`✗ el paso falló: ${titulo}`)
    process.exit(1)
  }
  // DEPURACIÓN temporal del staging (F.1): el stdout de cada paso, recortado
  if (process.env.EMPAQUETAR_RUIDO) {
    console.log(String(salida.stdout || '').slice(-500))
    console.log(String(salida.stderr || '').slice(-500))
  }
  return salida
}

/** El peso de una carpeta en bytes (recorrido completo). */
function peso(ruta) {
  if (!existsSync(ruta)) return 0
  const meta = statSync(ruta)
  if (meta.isFile()) return meta.size
  let total = 0
  for (const entrada of readdirSync(ruta, { withFileTypes: true })) {
    total += peso(join(ruta, entrada.name))
  }
  return total
}

/** MiB legibles (la misma cifra que publica la bitácora). */
function mib(bytes) {
  return (bytes / 1024 / 1024).toFixed(1)
}

/** Copia un árbol completo (sin follow de symlinks del vendor: los
 *  archivos que importan son archivos). */
function copiarArbol(origen, destino) {
  mkdirSync(destino, { recursive: true })
  for (const entrada of readdirSync(origen, { withFileTypes: true })) {
    const de = join(origen, entrada.name)
    const a = join(destino, entrada.name)
    if (entrada.isDirectory()) copiarArbol(de, a)
    else if (entrada.isFile()) copyFileSync(de, a)
  }
}

// ---------- 1. la base: pin + sidecar + dist + gobierno ------------------------

function tenderLaBase() {
  console.log('— la base del paquete: pin + sidecar + artefacto + gobierno —')
  const pin = JSON.parse(readFileSync(join(RAIZ, 'suite.pin.json'), 'utf8'))
  const nombreArtefacto = readdirSync(DIST).find((n) => n.startsWith('plataforma-standalone-'))
  if (!nombreArtefacto) {
    console.error('✗ falta el artefacto standalone en dist/ — correr antes: node scripts/build.mjs')
    process.exit(1)
  }
  const artefacto = join(DIST, nombreArtefacto)
  if (!existsSync(join(artefacto, 'MANIFEST.json'))) {
    console.error(`✗ el artefacto ${nombreArtefacto} no trae MANIFEST.json — build a medias`)
    process.exit(1)
  }
  copyFileSync(join(RAIZ, 'suite.pin.json'), join(PAQUETE, 'suite.pin.json'))
  copiarArbol(join(RAIZ, 'sidecar'), join(PAQUETE, 'sidecar'))
  mkdirSync(join(PAQUETE, 'scripts'), { recursive: true })
  copyFileSync(join(RAIZ, 'scripts', 'pg-embebido.mjs'), join(PAQUETE, 'scripts', 'pg-embebido.mjs'))
  // EL APLANADO (lección de la CI, pagada en vivo): el artefacto trae el
  // almacén de pnpm con sus hashes de pares (.pnpm/@prisma+client@7.10.1_
  // prism_… — 100+ caracteres) y Windows limita las rutas a 260: makensis
  // no puede ABRIR el archivo más profundo (294 caracteres RELATIVOS) y la
  // máquina del usuario instalaría contra el mismo límite. El staging
  // DES-ENLAZA los symlinks de pnpm (dereference) y retira el .pnpm del
  // paquete: cada paquete queda real y autosuficiente (Node resuelve por
  // node_modules reales, y la suite CORRIÓ verificada desde el árbol
  // aplanado: salud 200 + SIDECAR_LISTO contra un PG efímero) — la ruta
  // más larga baja de 294 a ~191 y sobra margen para el %LOCALAPPDATA% del
  // usuario.
  rmSync(join(PAQUETE, 'dist'), { recursive: true, force: true })
  const destinoArtefacto = join(PAQUETE, 'dist', nombreArtefacto)
  cpSync(artefacto, destinoArtefacto, { recursive: true, dereference: true })
  const retiradas = retirarPnpm(join(PAQUETE, 'dist'))
  // El contrato del aplanado: la forma del artefacto INTACTA (MANIFEST +
  // server.js) y la ruta más larga con margen para la instalación.
  if (!existsSync(join(destinoArtefacto, 'MANIFEST.json'))) {
    console.error('✗ el aplanado perdió el MANIFEST.json del artefacto')
    process.exit(1)
  }
  const rutaServidor = join(destinoArtefacto, 'standalone', 'apps', 'plataforma', 'server.js')
  if (!existsSync(rutaServidor)) {
    console.error('✗ el aplanado perdió el server.js del artefacto')
    process.exit(1)
  }
  const masLarga = rutaMasLarga(join(PAQUETE, 'dist'))
  if (masLarga.largo >= 240) {
    console.error(`✗ tras el aplanado sigue habiendo una ruta de ${masLarga.largo} (tope 240):
  ${masLarga.ruta}`)
    process.exit(1)
  }
  console.log(`  · suite.pin.json (pin ${pin.sha.slice(0, 12)}…), sidecar/, gobierno del clúster`)
  console.log(`  · dist/${nombreArtefacto} APLANADO (${retiradas} .pnpm retirados; ruta más larga ${masLarga.largo}, era 294) — ${mib(peso(destinoArtefacto))} MiB`)
}

/** Retira TODAS las carpetas .pnpm de un árbol ya des-enlazado: cada paquete
 *  top-level quedó real y autosuficiente; .pnpm es la contabilidad de pnpm
 *  (los originales de los symlinks) — sin los symlinks no hay quien la
 *  lea. Devuelve cuántas retiró. */
function retirarPnpm(raiz) {
  let retiradas = 0
  const visitar = (base) => {
    for (const entrada of readdirSync(base, { withFileTypes: true })) {
      if (!entrada.isDirectory()) continue
      if (entrada.name === '.pnpm') {
        rmSync(join(base, entrada.name), { recursive: true, force: true })
        retiradas++
      } else {
        visitar(join(base, entrada.name))
      }
    }
  }
  visitar(raiz)
  return retiradas
}

/** La ruta más larga de un árbol (la métrica del límite de 260 de Windows):
 *  el paquete se instala bajo el %LOCALAPPDATA% del usuario (~60+20 chars),
 *  así que el interior del paquete tiene que dejar MARGEN — el tope del
 *  contrato es 240 RELATIVOS al paquete. */
function rutaMasLarga(raiz) {
  let largo = 0
  let ruta = ''
  const visitar = (base, prefijo) => {
    for (const entrada of readdirSync(base, { withFileTypes: true })) {
      const relativo = `${prefijo}${entrada.name}`
      if (relativo.length > largo) {
        largo = relativo.length
        ruta = relativo
      }
      if (entrada.isDirectory()) visitar(join(base, entrada.name), `${relativo}/`)
    }
  }
  visitar(raiz, '')
  return { largo, ruta }
}

// ---------- 2. el kit de migraciones -------------------------------------------

function tenderElKit() {
  console.log('— el kit de migraciones (el prisma del pin, SIN vendor) —')
  if (!existsSync(join(APP, 'prisma', 'schema.prisma'))) {
    console.error('✗ falta el vendor (apps/plataforma/prisma) — correr antes: node scripts/vendor.mjs')
    process.exit(1)
  }
  const pkgApp = JSON.parse(readFileSync(join(APP, 'package.json'), 'utf8'))
  const versionPrisma = pkgApp.devDependencies?.prisma ?? pkgApp.dependencies?.prisma
  if (!versionPrisma) {
    console.error('✗ el vendor no declara la versión de prisma — pin movido, revisar')
    process.exit(1)
  }
  const kit = join(PAQUETE, 'migraciones')
  rmSync(kit, { recursive: true, force: true })
  mkdirSync(kit, { recursive: true })
  // LECCIÓN del staging (pagada en vivo): npm camina HACIA ARRIBA buscando
  // el package.json más cercano — sin el suyo, el kit «pertenece» al
  // package.json del REPO y npm instala ahí. El kit declara el suyo:
  // la raíz del proyecto ES el kit, y el prisma del pin aterriza en él.
  writeFileSync(
    join(kit, 'package.json'),
    JSON.stringify(
      {
        name: 'construchub-kit-migraciones',
        version: '0.0.0',
        private: true,
        description:
          'Kit de migraciones del paquete (PC-F-F.1): el prisma CLI de la versión del pin + ' +
          'las migraciones del original, copiadas verbatim del vendor (ADR-0004). Staging ' +
          'reproducible — no es un proyecto, no se publica.',
      },
      null,
      2,
    ),
  )
  // VERBATIM del vendor (ADR-0004): el prisma.config.ts fija schema y
  // carpeta de migraciones por rutas relativas al cwd del kit.
  copyFileSync(join(APP, 'prisma.config.ts'), join(kit, 'prisma.config.ts'))
  copiarArbol(join(APP, 'prisma'), join(kit, 'prisma'))
  // El CLI: la MISMA versión que el pin declara, por npm (plano, sin pnpm).
  // --omit=dev no aplica (prisma ES el paquete); --no-audit/--no-fund para
  // ruido cero, y --no-package-lock porque el kit no es un proyecto: es un
  // stagio reproducible desde el pin.
  const NPM_CMD = process.platform === 'win32' ? 'npm.cmd' : 'npm'
  ejecutar(
    `npm install prisma@${versionPrisma} (la versión exacta del pin)`,
    NPM_CMD,
    ['install', `prisma@${versionPrisma}`, '--no-audit', '--no-fund', '--no-package-lock'],
    { cwd: kit },
  )
  // LA PODA DEL KIT (la otra cara de la «medición de peso» de F.1): el CLI
  // de prisma 7 arrastra Prisma Studio COMPLETO (pglite, react, gráficos…)
  // y los paquetes «dev» — ~150 MiB que `migrate deploy` JAMÁS toca. Se
  // poda la familia Studio tras instalar y ANTES de verificar; la
  // verificación de abajo corre el CLI de verdad: si la poda rompiera el
  // camino de migrar, el staging muere aquí (y la prueba de instalación de
  // la CI lo ejercita de punta a punta contra el PG de Windows del paquete).
  const studio = [
    // la UI local de Prisma Studio (pglite + react + gráficos + layout).
    // OJO con lo que parece Studio y es NÚCLEO: «fast-check» y «remeda» los
    // requiere effect (el runtime de prisma 7) AL CARGAR — se quedan.
    '@electric-sql', '@radix-ui', '@visx', 'react', 'react-dom', 'elkjs',
    '@types', '@standard-schema',
    // LECCIÓN de la poda en vivo: el CLI de prisma 7 carga AL ARRANCAR toda
    // la familia @prisma/* (Studio, dev, query-plan-executor) — podar
    // cualquier @prisma/* rompe hasta «--version». La poda viable son las
    // HOJAS de la UI (react, gráficos, pglite): los requiridores las
    // cargan perezoso y «migrate deploy» jamás las toca.
    '@types', '@standard-schema',
  ]
  let podado = 0
  for (const nombre of new Set(studio)) {
    const ruta = join(kit, 'node_modules', nombre)
    if (existsSync(ruta)) {
      podado += peso(ruta)
      rmSync(ruta, { recursive: true, force: true })
    }
  }
  console.log(`  · hojas de la UI de Studio podadas: −${mib(podado)} MiB (pglite, react, gráficos — cargadas perezoso, jamás por migrate)`)
  // Calentamiento + verificación de forma: el CLI carga y reporta su
  // versión (el schema engine WASM viene DENTRO del paquete — sin descargas
  // a tiempo de migrar).
  const cli = join(kit, 'node_modules', 'prisma', 'build', 'index.js')
  const caliento = spawnSync('node', [cli, '--version'], { encoding: 'utf8' })
  if (caliento.status !== 0 || !String(caliento.stdout).includes('prisma')) {
    console.error(String(caliento.stderr || '').slice(-1500))
    console.error('✗ el CLI de prisma del kit no corrió tras la poda — la poda cortó de más')
    process.exit(1)
  }
  const migraciones = readdirSync(join(kit, 'prisma', 'migrations')).filter((n) => !n.includes('.'))
  console.log(`  · prisma@${versionPrisma} + prisma.config.ts + ${migraciones.length} migraciones (verbatim del vendor)` + '')
}

// ---------- 3. el PG embebido: materializar + RECORTE fino ----------------------

function tenderElPg() {
  console.log('— el PG embebido del paquete (pin + recorte fino de share/) —')
  const destino = join(PAQUETE, 'pg')
  rmSync(destino, { recursive: true, force: true })
  // La MISMA materialización de B.3 (descarga del pin + SHA-256 + desempaque
  // + la marca que atestigua el pin): el guion la corre contra el destino
  // del paquete con --binarios; en el runner la red es la de la CI.
  ejecutar(
    'materializar los binarios Windows del pin (pg-embebido.mjs)',
    'node',
    [join(RAIZ, 'scripts', 'pg-embebido.mjs'), '--binarios', destino],
    { env: { ...process.env, CONSTRUHUB_PG_DATOS: join(tmpdir(), `pg-staging-${process.pid}`) } },
  )
  // EL RECORTE (la decisión que B.3 dejó para esta sección): share/locale
  // solo trae las TRADUCCIONES de los mensajes del servidor — el clúster del
  // producto corre en C/inherit y los mensajes son los incorporados del
  // binario. initdb NO los toca; postgres NO los lee. Todo lo demás de
  // share/ QUEDA (postgres.bki, timezoneset…): recortar de más rompe el
  // initdb y no se hace.
  const locales = join(destino, 'share', 'locale')
  let recortado = 0
  if (existsSync(locales)) {
    recortado = peso(locales)
    rmSync(locales, { recursive: true, force: true })
  }
  const antes = 105_189_600 // la medición publicada de B.3 (bytes en disco)
  const despues = peso(destino)
  console.log(`  · share/locale recortado: −${mib(recortado)} MiB (traducciones que el clúster local jamás lee)`)
  console.log(`  · pg/ en disco: ${mib(despues)} MiB (B.3 midió ${mib(antes)} sin recorte)`)
}

// ---------- 4. el Node del paquete ----------------------------------------------

async function tenderElNode() {
  console.log('— el Node del paquete (scripts/node.pin.json) —')
  const destino = join(PAQUETE, 'runtime')
  rmSync(destino, { recursive: true, force: true })
  mkdirSync(destino, { recursive: true })
  const zip = join(tmpdir(), `node-${PIN_NODE.version}-${process.pid}.zip`)
  if (!existsSync(zip)) {
    console.log(`  · descargando ${basename(PIN_NODE.url)} (${PIN_NODE.tamano_bytes.toLocaleString('es')} bytes)…`)
    const respuesta = await fetch(PIN_NODE.url, { signal: AbortSignal.timeout(180_000) })
    if (!respuesta.ok) {
      console.error(`✗ la descarga de Node falló: HTTP ${respuesta.status}`)
      process.exit(1)
    }
    const bytes = Buffer.from(await respuesta.arrayBuffer())
    if (bytes.length !== PIN_NODE.tamano_bytes) {
      console.error(`✗ el tamaño descargado (${bytes.length}) ≠ el del pin (${PIN_NODE.tamano_bytes})`)
      process.exit(1)
    }
    const digest = createHash('sha256').update(bytes).digest('hex')
    if (digest !== PIN_NODE.sha256) {
      console.error(`✗ el SHA-256 descargado (${digest.slice(0, 16)}…) ≠ el del pin`)
      process.exit(1)
    }
    writeFileSync(zip, bytes)
    console.log('  · SHA-256 del artefacto == el del pin')
  }
  // Desempacar solo node.exe: el zip trae además npm/corepack/docs que el
  // runtime no usa (el sidecar y el kit son JS puro — sin gestor de
  // paquetes en la máquina del usuario).
  const desempaque = join(tmpdir(), `node-zip-${process.pid}`)
  rmSync(desempaque, { recursive: true, force: true })
  mkdirSync(desempaque, { recursive: true })
  // El repliegue de herramientas de la casa (patrón desempacarJar de
  // pg-embebido): bsdtar/tar lee ZIP en Windows y macOS; el GNU tar de
  // Linux no — 7-Zip y unzip cubren el resto (el runner de Windows trae
  // bsdtar como tar; el entorno del agente usa unzip).
  const intentos = [
    ['tar', ['-xf', zip, '-C', desempaque]],
    [join('C:', 'Program Files', '7-Zip', '7z.exe'), ['x', '-y', `-o${desempaque}`, zip]],
    ['7z', ['x', '-y', `-o${desempaque}`, zip]],
    ['unzip', ['-o', zip, '-d', desempaque]],
  ]
  if (!intentos.some(([programa, argumentos]) => spawnSync(programa, argumentos).status === 0)) {
    console.error('✗ no se pudo desempacar el zip de Node (se probó tar, 7z y unzip)')
    process.exit(1)
  }
  const carpetaVersion = readdirSync(desempaque).find((n) => n.startsWith('node-v'))
  if (!carpetaVersion || !existsSync(join(desempaque, carpetaVersion, 'node.exe'))) {
    console.error('✗ el zip de Node no trae node.exe — ¿cambió el paquete oficial?')
    process.exit(1)
  }
  copyFileSync(join(desempaque, carpetaVersion, 'node.exe'), join(destino, 'node.exe'))
  rmSync(desempaque, { recursive: true, force: true })
  console.log(`  · runtime/node.exe: Node ${PIN_NODE.version} (${mib(peso(destino))} MiB) — la major del pin (ADR-0002)`)
}

// ---------- 5. la medición de peso ----------------------------------------------

function medir() {
  console.log('\n— MEDICIÓN DE PESO DEL PAQUETE (criterio PC-F-F.1) —')
  const filas = [
    ['suite.pin.json + sidecar/', peso(join(PAQUETE, 'sidecar')) + peso(join(PAQUETE, 'suite.pin.json'))],
    ['dist/ (artefacto standalone)', peso(join(PAQUETE, 'dist'))],
    ['migraciones/ (kit de prisma)', peso(join(PAQUETE, 'migraciones'))],
    ['pg/ (PostgreSQL embebido, recortado)', peso(join(PAQUETE, 'pg'))],
    ['runtime/ (node.exe)', peso(join(PAQUETE, 'runtime'))],
  ]
  let total = 0
  for (const [nombre, bytes] of filas) {
    total += bytes
    console.log(`  · ${nombre}: ${bytes.toLocaleString('es')} bytes ≈ ${mib(bytes)} MiB`)
  }
  console.log(`  · TOTAL del paquete: ${total.toLocaleString('es')} bytes ≈ ${mib(total)} MiB`)
  console.log('  · el peso de los INSTALADORES (.exe/.msi) lo mide la prueba de instalación tras tauri build')
}

// ---------- 6. el contrato del paquete (--verificar) ------------------------------

function verificar() {
  console.log('— verificación del contrato del paquete —')
  const artefacto = readdirSync(join(PAQUETE, 'dist')).find((n) => n.startsWith('plataforma-standalone-'))
  const esperado = [
    ['suite.pin.json', join(PAQUETE, 'suite.pin.json')],
    ['sidecar del contrato', join(PAQUETE, 'sidecar', 'sidecar.mjs')],
    ['artefacto standalone (MANIFEST.json)', artefacto && join(PAQUETE, 'dist', artefacto, 'MANIFEST.json')],
    ['gobierno del clúster', join(PAQUETE, 'scripts', 'pg-embebido.mjs')],
    ['kit: prisma.config.ts', join(PAQUETE, 'migraciones', 'prisma.config.ts')],
    ['kit: schema.prisma', join(PAQUETE, 'migraciones', 'prisma', 'schema.prisma')],
    ['kit: migraciones del pin', join(PAQUETE, 'migraciones', 'prisma', 'migrations')],
    ['kit: CLI de prisma', join(PAQUETE, 'migraciones', 'node_modules', 'prisma', 'build', 'index.js')],
    ['pg: binarios (bin/)', join(PAQUETE, 'pg', 'bin')],
    ['pg: share/ (recortado)', join(PAQUETE, 'pg', 'share')],
    ['pg: marca del pin', join(PAQUETE, 'pg', 'pg-embebido.json')],
    ['runtime: node.exe', join(PAQUETE, 'runtime', 'node.exe')],
  ]
  const problemas = []
  for (const [nombre, ruta] of esperado) {
    if (!ruta || !existsSync(ruta)) problemas.push(`falta ${nombre}: ${ruta}`)
  }
  // El recorte y el pin del PG, verificados por contenido:
  if (existsSync(join(PAQUETE, 'pg', 'share', 'locale'))) {
    problemas.push('pg/share/locale sigue presente — el recorte no corrió')
  }
  const marca = JSON.parse(readFileSync(join(PAQUETE, 'pg', 'pg-embebido.json'), 'utf8'))
  if (marca.sha256 !== PIN_PG.sha256) {
    problemas.push(`la marca del PG (${String(marca.sha256).slice(0, 12)}…) ≠ el pin (${PIN_PG.sha256.slice(0, 12)}…)`)
  }
  // La forma de la raíz que resolver_raiz exige (la MISMA del repo):
  if (!existsSync(join(PAQUETE, 'suite.pin.json')) || !existsSync(join(PAQUETE, 'sidecar', 'sidecar.mjs'))) {
    problemas.push('el paquete no tiene la forma de raíz que resolver_raiz espera')
  }
  if (problemas.length) {
    console.error(`✗ el paquete NO cumple el contrato (${problemas.length}):\n- ${problemas.join('\n- ')}`)
    process.exit(1)
  }
  console.log(`✓ el paquete cumple el contrato (${esperado.length} piezas + recorte + pin)`)
}

// ---------- cierre ----------------------------------------------------------------

async function main() {
  if (SOLO_VERIFICAR) {
    verificar()
    return
  }
  mkdirSync(PAQUETE, { recursive: true })
  tenderLaBase()
  tenderElKit()
  tenderElPg()
  await tenderElNode()
  medir()
  verificar()
  console.log('\n— paquete tendido en src-tauri/paquete/ — listo para `tauri build` —')
}

main().catch((fallo) => {
  console.error(`✗ el staging falló: ${fallo.message}`)
  process.exit(1)
})
