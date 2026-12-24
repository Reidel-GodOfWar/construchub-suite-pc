#!/usr/bin/env node
// =============================================================================
// HUMO DEL STANDALONE — criterio de aceptación de PC-F-B.2
// =============================================================================
// QUÉ HACE: demuestra el ADR-0002 de extremo a extremo SIN cáscara todavía:
// levanta un PostgreSQL efímero en local, aplica las migraciones del original,
// arranca el artefacto `node standalone/apps/plataforma/server.js` en
// 127.0.0.1 y sondea las rutas del shell. Es la prueba que la CI reproduce en
// cada push (job `build`) y la evidencia que la bitácora documenta.
//
// SONDEOS (qué demuestra cada uno):
//   GET /ingresar               → 200 HTML: la pantalla de acceso del shell
//                                  se sirve desde el artefacto local.
//   GET /panel                  → 3xx a /ingresar: el guard de sesión responde
//                                  (anónimo → redirección; «sirve el panel»
//                                  es exactamente esto sin sesión).
//   GET /gestion/api/health     → 200 {ok:true}: el API montada vive (ruta
//                                  pública, no toca base — hallazgo sesión 33
//                                  del original).
//   GET /gestion/api/auth/usuarios → 200 {usuarios:[…]}: Prisma (rama PrismaPg,
//                                  TCP por URL sin neon.tech — src/lib/db.ts)
//                                  consulta la base local. LA hipótesis del
//                                  ADR-0002, probada de punta a punta.
//   GET /precons                → 200: el módulo público montado sirve.
//
// POR QUÉ: el criterio de aceptación de PC-F-B.2 exige «node
// .next/standalone/server.js sirve el panel en 127.0.0.1 con un PostgreSQL
// efímero local levantado para la prueba». Este script hace exactamente esa
// prueba — reproducible en local y en la CI (directriz 3), no una captura de
// pantalla de una vez.
//
// CONVENCIONES DE LA SUITE que respeta:
//   - Directriz 2 (AGENTS.md): los secretos de runtime (JWT_SECRET,
//     BETTER_AUTH_SECRET — regla de ≥32 caracteres «sin secreto no arranca»)
//     se generan EFÍMEROS con crypto.randomBytes en cada corrida y viven
//     solo en memoria del proceso; nada se persiste, nada se imprime. Es el
//     ensayo del patrón definitivo de PC-F-B.4 (generados al primer arranque
//     en %APPDATA%, jamás en el repo).
//   - ADR-0004: las migraciones se corren con el CLI del prisma del VENDOR
//     (apps/plataforma); hasta PC-F-D.1 no viajan dentro del artefacto.
//   - Sin dependencias externas: Node 26 pelado (fetch global incluido).
//
// BINARIOS DE POSTGRESQL: se buscan en este orden —
//   1. env PG_BINARIOS (directorio con initdb/pg_ctl/postgres);
//   2. initdb en el PATH;
//   3. /usr/lib/postgresql/*/bin (imagen ubuntu de los runners de GitHub);
//   4. $HOME/herramientas/pg*/bin (convención del entorno del agente).
//   La línea evaluada para PC-F-B.3 (binarios portables «embedded-postgres»)
//   se puede probar en local exportando PG_BINARIOS.
//
// MODO DE USO:
//   node scripts/humo-standalone.mjs
//   node scripts/humo-standalone.mjs --artefacto dist/plataforma-standalone-995a8e4525db
// =============================================================================
import { execFileSync, spawn } from 'node:child_process'
import { existsSync, mkdtempSync, readdirSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { randomBytes } from 'node:crypto'
import { createServer } from 'node:net'

// ---------- argumentos --------------------------------------------------------

/** Raíz del repo. */
const RAIZ = join(import.meta.dirname, '..')

/** Artefacto explícito (--artefacto) o el más reciente de dist/. */
const POSICION = process.argv.indexOf('--artefacto')
let pedido = POSICION > -1 ? process.argv[POSICION + 1] : null
const DIST = join(RAIZ, 'dist')

if (!pedido) {
  const candidatos = existsSync(DIST)
    ? readdirSync(DIST).filter((n) => n.startsWith('plataforma-standalone-')).sort()
    : []
  if (candidatos.length === 0) {
    console.error('✗ no hay artefactos en dist/ — correr primero: node scripts/build.mjs')
    process.exit(1)
  }
  pedido = join(DIST, candidatos.at(-1))
}
const ARTEFACTO = pedido
const SERVIDOR = join(ARTEFACTO, 'standalone', 'apps', 'plataforma', 'server.js')

/** Clon vendor (para las migraciones del original hasta PC-F-D.1). */
const VENDOR = join(RAIZ, '.vendor', 'construchub-suite')
const APP_VENDOR = join(VENDOR, 'apps', 'plataforma')

// ---------- utilidades --------------------------------------------------------

/** Puerto TCP libre (se enlaza al 0 y se suelta; carrera mínima aceptable en humo). */
function puertoLibre() {
  return new Promise((resolver, rechazar) => {
    const servidor = createServer()
    servidor.unref()
    servidor.on('error', rechazar)
    servidor.listen(0, '127.0.0.1', () => {
      const { port } = servidor.address()
      servidor.close(() => resolver(port))
    })
  })
}

/** Espera a que una URL responda, con reintento cada 500 ms y tope de segundos. */
async function esperarRespuesta(url, topeSegundos) {
  const limite = Date.now() + topeSegundos * 1000
  while (Date.now() < limite) {
    try {
      const respuesta = await fetch(url, { redirect: 'manual' })
      return respuesta
    } catch {
      await new Promise((r) => setTimeout(r, 500))
    }
  }
  throw new Error(`la URL no respondió en ${topeSegundos}s: ${url}`)
}

/**
 * Localiza el directorio de binarios de PostgreSQL (initdb/pg_ctl/postgres).
 * Ver cabecera para el orden de búsqueda.
 */
function localizarPostgres() {
  // 1. Variable explícita del entorno.
  if (process.env.PG_BINARIOS && existsSync(join(process.env.PG_BINARIOS, 'initdb'))) {
    return process.env.PG_BINARIOS
  }
  // 2. initdb ya en el PATH.
  try {
    execFileSync('initdb', ['--version'], { encoding: 'utf8' })
    return null // usar el PATH tal cual
  } catch {
    /* seguir con los candidatos */
  }
  // 3 y 4. Directorios canónicos de runners y del entorno del agente.
  const candidatos = []
  for (const base of ['/usr/lib/postgresql', join(process.env.HOME ?? '', 'herramientas')]) {
    if (!existsSync(base)) continue
    for (const entrada of readdirSync(base)) {
      const bin = join(base, entrada, 'bin')
      if (existsSync(join(bin, 'initdb'))) candidatos.push(bin)
    }
  }
  if (candidatos.length === 0) {
    console.error('✗ no se hallaron binarios de PostgreSQL (initdb/pg_ctl)')
    console.error('  exportar PG_BINARIOS=<directorio bin> o instalar PostgreSQL')
    process.exit(1)
  }
  return candidatos.sort().at(-1) // la versión más alta hallada
}

// ---------- preparación -------------------------------------------------------

if (!existsSync(SERVIDOR)) {
  console.error(`✗ no existe el punto de entrada del artefacto: ${SERVIDOR}`)
  process.exit(1)
}
if (!existsSync(join(APP_VENDOR, 'node_modules'))) {
  console.error('✗ el vendor no tiene node_modules (las migraciones usan su prisma CLI)')
  console.error('  correr antes: node scripts/build.mjs')
  process.exit(1)
}

const PG = localizarPostgres()
const pgBin = (nombre) => (PG ? join(PG, nombre) : nombre)

/** Resultados de los sondeos: [{ruta, esperado, obtenido, ok}] para el veredicto. */
const resultados = []
let procesoServidor = null
let clúster = null

/** Mata el servidor y el clúster efímero, y borra el directorio temporal. */
async function limpiar() {
  if (procesoServidor?.exitCode === null) {
    procesoServidor.kill('SIGTERM')
    await new Promise((r) => setTimeout(r, 800))
    if (procesoServidor.exitCode === null) procesoServidor.kill('SIGKILL')
  }
  if (clúster) {
    try {
      execFileSync(pgBin('pg_ctl'), ['-D', clúster, '-m', 'immediate', 'stop'], { stdio: 'ignore' })
    } catch {
      /* el clúster efímero se borra igual debajo */
    }
    rmSync(clúster, { recursive: true, force: true })
  }
}

try {
  // ---------- PostgreSQL efímero ---------------------------------------------

  console.log('— humo PC-F-B.2: servidor standalone + PostgreSQL efímero —')
  const PUERTO_PG = await puertoLibre()
  clúster = mkdtempSync(join(tmpdir(), 'humo-pg-'))

  console.log(`  · clúster efímero: ${clúster} (puerto ${PUERTO_PG})`)
  execFileSync(
    pgBin('initdb'),
    ['-D', clúster, '-U', 'suite', '--auth=trust', '-E', 'UTF8'],
    { stdio: 'ignore' },
  )
  // Escucha SOLO en 127.0.0.1 (sin exposición) y con socket en el propio
  // directorio temporal (los binarios portables pueden no tener /var/run).
  execFileSync(
    pgBin('pg_ctl'),
    [
      '-D', clúster,
      '-o', `-p ${PUERTO_PG} -c listen_addresses=127.0.0.1 -c unix_socket_directories=${clúster}`,
      '-w', '-t', '30',
      'start',
    ],
    { stdio: 'ignore' },
  )
  console.log('  · PostgreSQL arriba (confianza local, solo 127.0.0.1)')

  /**
   * La base de la corrida: initdb crea la base «postgres»; el humo la usa tal
   * cual (clúster de un solo uso que se destruye al final — sin createdb de
   * por medio, que los binarios portables no traen). DATABASE_URL SIN
   * «neon.tech» → db.ts selecciona PrismaPg por TCP: exactamente la rama que
   * el escritorio usará contra su PostgreSQL embebido (ADR-0002).
   */
  const DATABASE_URL = `postgresql://suite@127.0.0.1:${PUERTO_PG}/postgres`

  // ---------- migraciones del original ---------------------------------------

  console.log('  · migraciones del original (prisma migrate deploy, dueño único)')
  execFileSync(
    'pnpm',
    ['exec', 'prisma', 'migrate', 'deploy'],
    { cwd: APP_VENDOR, env: { ...process.env, DATABASE_URL }, stdio: 'ignore' },
  )

  // ---------- secretos efímeros (directriz 2) --------------------------------

  // Regla de la suite: ≥32 caracteres, sin fallback. Aleatorios por corrida,
  // solo en memoria del proceso, jamás impresos ni persistidos.
  const BETTER_AUTH_SECRET = randomBytes(48).toString('hex')
  const JWT_SECRET = randomBytes(48).toString('hex')

  // ---------- arranque del artefacto -----------------------------------------

  const PUERTO_APP = await puertoLibre()
  procesoServidor = spawn(process.execPath, [SERVIDOR], {
    env: {
      ...process.env,
      PORT: String(PUERTO_APP),
      HOSTNAME: '127.0.0.1',
      DATABASE_URL,
      BETTER_AUTH_SECRET,
      JWT_SECRET,
      BETTER_AUTH_URL: `http://127.0.0.1:${PUERTO_APP}`,
    },
    // stdio heredado a propósito: el log del servidor ES parte de la
    // evidencia del humo (la CI lo archiva entero en el run; en local
    // queda en la consola o en la redirección que quien corre le dé).
    stdio: ['ignore', 'inherit', 'inherit'],
  })
  procesoServidor.on('exit', (codigo) => {
    if (codigo !== null && resultados.length === 0) {
      console.error(`✗ el servidor murió antes del primer sondeo (código ${codigo})`)
    }
  })

  const BASE = `http://127.0.0.1:${PUERTO_APP}`
  console.log(`  · artefacto arrancado: node standalone/apps/plataforma/server.js (${BASE})`)
  console.log('  · esperando al servidor Next.js…')
  await esperarRespuesta(`${BASE}/gestion/api/health`, 60)
  console.log('  · servidor respondiendo — sondeando rutas del shell')

  // ---------- sondeos ---------------------------------------------------------

  /** Un sondeo: GET a la ruta, espera familia de estados, registra el resultado. */
  async function sondear(ruta, espera, descripcion) {
    const respuesta = await fetch(`${BASE}${ruta}`, { redirect: 'manual' })
    const ubicacion = respuesta.headers.get('location') ?? ''
    const cuerpo = await respuesta.text()
    const ok =
      espera(respuesta.status, cuerpo, ubicacion)
    resultados.push({ ruta, esperado: descripcion, obtenido: `${respuesta.status}${ubicacion ? ` → ${ubicacion}` : ''}`, ok })
    console.log(`  ${ok ? '✓' : '✗'} ${ruta} — ${ok ? descripcion : `NO cumplió (obtuvo ${respuesta.status}${ubicacion ? ` → ${ubicacion}` : ''})`}`)
  }

  await sondear('/ingresar', (s, cuerpo) => s === 200 && cuerpo.includes('<html'), '200 HTML (pantalla de acceso del shell)')
  await sondear('/panel', (s, _c, u) => s >= 300 && s < 400 && u.includes('/ingresar'), '3xx → /ingresar (guard de sesión anónimo)')
  await sondear('/gestion/api/health', (s, cuerpo) => s === 200 && cuerpo.includes('"ok":true'), '200 {ok:true} (API viva, sin tocar base)')
  await sondear('/gestion/api/auth/usuarios', (s, cuerpo) => s === 200 && cuerpo.includes('"usuarios"'), '200 {usuarios:[]} (Prisma PrismaPg → PostgreSQL local por TCP)')
  await sondear('/precons', (s, cuerpo) => s === 200 && cuerpo.includes('<html'), '200 HTML (módulo público montado)')
} catch (fallo) {
  console.error(`✗ el humo falló: ${fallo.message}`)
  await limpiar()
  process.exit(1)
}

// ---------- veredicto ----------------------------------------------------------

await limpiar()
const fallos = resultados.filter((r) => !r.ok)
console.log('\n— veredicto del humo PC-F-B.2 —')
if (fallos.length > 0) {
  console.error(`  ✗ ${fallos.length}/${resultados.length} sondeos fallaron`)
  process.exit(1)
}
console.log(`  ✓ ${resultados.length}/${resultados.length} sondeos verdes`)
console.log('  ✓ node server.js sirve el shell en 127.0.0.1 contra PostgreSQL local')
console.log('  ✓ artefacto + runtime fiel demostrados (ADR-0002) — criterio PC-F-B.2')
