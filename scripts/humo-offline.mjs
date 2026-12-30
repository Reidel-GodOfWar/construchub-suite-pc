#!/usr/bin/env node
// =============================================================================
// HUMO OFFLINE END-TO-END — criterio de aceptación de PC-F-B.5
// =============================================================================
// QUÉ HACE: la prueba de la propiedad central del proyecto (ADR-0002: la
// suite funciona 100% offline). Monta el runtime local COMPLETO — PostgreSQL
// efímero + migraciones del original + usuario de plataforma sembrado +
// sidecar de B.4 — y recorre el flujo del usuario de punta a punta por HTTP,
// igual que lo haría la WebView de la cáscara (PC-F-C):
//
//   ingresar → panel → /gestion, /precons, /obra
//
// VERIFICACIONES (qué demuestra cada una):
//   R1  (--red-cortada) los sondeos externos (DNS y TCP) FALLAN: la red
//       está cortada DE VERDAD y toda la corrida que sigue es offline.
//       Sin la bandera no se sondea el exterior: la corrida demuestra el
//       FLUJO (el caso de la CI, que corre con red intacta); la evidencia
//       offline plena es la corrida local con la bandera, documentada en
//       la bitácora de la sesión.
//   B1  PostgreSQL efímero local + migraciones del original (patrón B.2/B.4:
//       hasta PC-F-D.1 las migraciones viven en el vendor).
//   B2  el usuario de plataforma se CREA sin internet: el seed e2e del
//       ORIGINAL (e2e/seed.ts — mismo archivo que usa el e2e de Playwright
//       del shell) corre con bun contra la base local.
//   B3  el sidecar (producto de B.4) arranca la suite real y su salud
//       responde 200 — el mismo contrato que orquestará Rust en PC-F-C.2.
//   B4  GET /ingresar → 200 HTML: la pantalla de acceso se sirve local.
//   B5  POST /api/auth/sign-in/email → 200 + cookie de sesión: EL INGRESO.
//       Better Auth autentica contra la base local (Prisma → PG por TCP):
//       la sesión de usuario nace y vive sin ninguna salida a internet.
//   B6  GET /api/auth/get-session con la cookie → 200 con el usuario
//       sembrado: el servidor resuelve la sesión consultando la base local.
//   B7  GET /panel con la cookie → 200 HTML con el nombre del usuario:
//       EL PANEL (el conmutador de módulos de la suite).
//   B8  GET /gestion con la cookie → 200 HTML: el módulo ConstrucHub
//       montado bajo sesión (el guard del layout pasa).
//   B9  GET /precons → 200 HTML: el módulo público PreconsNav montado.
//   B10 GET /obra con la cookie → 200 HTML: el módulo Control de Obra
//       montado bajo sesión.
//   B11 GET /panel SIN cookie → 3xx a /ingresar: el guard sigue intacto
//       (control negativo — la sesión no se «cuela»).
//   B12 POST /api/auth/sign-out → 200 y /panel con la cookie MUERTA
//       redirige: la revocación de sesión también vive offline (la fila
//       de sesión se borra en la base local; el token queda inservible).
//   B13 directriz 2: NINGÚN secreto (secretos de sesión del sidecar,
//       contraseña de prueba, token de cookie) aparece en el registro.
//
// POR QUÉ así:
//   - El humo de B.2 demostró el ARTEFACTO (server.js + secretos efímeros);
//     la prueba de B.4 demostró el SIDECAR (secretos persistentes + salud);
//     este humo demuestra al USUARIO: sesión creada, usada y revocada
//     contra el runtime local, con los tres módulos de la suite sirviendo.
//     Es la última prueba de la fase PC-F-B antes de la cáscara Tauri.
//   - La siembra consume el seed e2e DEL ORIGINAL (e2e/seed.ts) tal cual:
//     cero lógica de siembra nueva en este repo (ADR-0004) y las mismas
//     credenciales públicas que el e2e de Playwright del shell usa
//     («panel@construchub.cu» / «ClaveE2E-2026-panel», fixtures de prueba
//     visibles en el repo original — no son secretos, solo valen contra
//     la base efímera de la corrida). La semilla de PRODUCCIÓN quedó
//     decidida en PC-F-D.2 (arranque vacío con administrador inicial
//     sembrado por el pegamento — semilla.rs/semilla.mjs): este humo
//     conserva el seed e2e como FIXTURE de prueba, que es su papel desde
//     B.5.
//   - La localización de binarios de PostgreSQL se duplica de nuevo
//     (PG_BINARIOS > PATH > /usr/lib/postgresql/* > ~/herramientas/pg*/bin):
//     cada prueba de aceptación es un artefacto autosuficiente de su
//     sección (misma decisión documentada en la sesión 4).
//   - Sin dependencias externas: Node 26 pelado (fetch global incluido).
//     El seed sí corre con bun — la herramienta que el propio original
//     documenta para ese archivo («Corre con bun», e2e/seed.ts).
//
// MODO DE USO:
//   node scripts/humo-offline.mjs                (corrida con red intacta — el flujo;
//                                                 es la que corre la CI en su job build)
//   node scripts/humo-offline.mjs --red-cortada  (verifica ADEMÁS que el exterior
//       está inalcanzable y aborta si no: la corrida vale como evidencia offline)
//
//   La corrida offline plena (la evidencia de la bitácora) se hace dentro de
//   un namespace de red SOLO LOOPBACK — sin rutas y sin DNS, con el 127.0.0.1
//   vivo para el runtime (Linux, sin privilegios de administrador):
//
//     unshare --keep-caps --map-user=1000 --map-group=1000 --net sh \
//       -c 'ip link set lo up && node scripts/humo-offline.mjs --red-cortada'
//
//   (por qué así: --map-root-user haría a initdb negarse a correr como root,
//    pero sin --keep-caps el exec a un UID no-root pierde CAP_NET_ADMIN y el
//    loopback no subiría; la combinación da UID ordinario + loopback arriba)
// =============================================================================
import { execFileSync } from 'node:child_process'
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { createServer } from 'node:net'
import { arrancarSidecar } from '../sidecar/sidecar.mjs'

/** Raíz del repo (donde viven dist/, .vendor/ y sidecar/). */
const RAIZ = join(import.meta.dirname, '..')

/** Clon vendor del original: migraciones + seed e2e (hasta PC-F-D.1). */
const APP_VENDOR = join(RAIZ, '.vendor', 'construchub-suite', 'apps', 'plataforma')

/**
 * Credenciales del seed e2e del original (e2e/seed.ts): fixtures PÚBLICOS
 * del repo original (el e2e de Playwright del shell inicia con ellas).
 * Solo tienen valor contra la base efímera de esta corrida — no son
 * secretos (directriz 2) y jamás funcionan contra producción.
 */
const CORREO_E2E = 'panel@construchub.cu'
const CONTRASENA_E2E = 'ClaveE2E-2026-panel'
/** Nombre que siembra el seed: el panel lo saluda y el humo lo busca. */
const NOMBRE_E2E = 'Jefa de Plataforma'

const RED_CORTADA = process.argv.includes('--red-cortada')

/** Resultados acumulados para el veredicto final. */
const resultados = []
let procesoHijoGlobal = null // limpieza de emergencia si la prueba revienta

/** Registra una verificación (id, ok, detalle) y la imprime. */
function verificar(id, ok, detalle) {
  resultados.push({ id, ok, detalle })
  console.log(`  ${ok ? '✓' : '✗'} ${id} — ${detalle}`)
}

// ---------- utilidades --------------------------------------------------------

/** Localiza binarios de PostgreSQL — mismo orden de búsqueda que B.2/B.4. */
function localizarPostgres() {
  if (process.env.PG_BINARIOS && existsSync(join(process.env.PG_BINARIOS, 'initdb'))) {
    return process.env.PG_BINARIOS
  }
  try {
    execFileSync('initdb', ['--version'], { encoding: 'utf8' })
    return null // usar el PATH tal cual
  } catch {
    /* seguir con los candidatos */
  }
  const candidatos = []
  for (const base of ['/usr/lib/postgresql', join(process.env.HOME ?? '', 'herramientas')]) {
    if (!existsSync(base)) continue
    for (const entrada of readdirSync(base)) {
      const bin = join(base, entrada, 'bin')
      if (existsSync(join(bin, 'initdb'))) candidatos.push(bin)
    }
  }
  if (candidatos.length === 0) {
    throw new Error('no se hallaron binarios de PostgreSQL — exportar PG_BINARIOS o instalar PostgreSQL')
  }
  return candidatos.sort().at(-1)
}

/** Puerto TCP libre en 127.0.0.1 (mismo mecanismo del sidecar). */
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

/**
 * Sondea el exterior con tope corto: resuelve si HAY red de salida.
 * Devuelve {hay: false, causa} cuando el sondeo falla (red cortada) o
 * {hay: true} cuando llega. Con --red-cortada, que llegue es FALLO de la
 * evidencia (abortar): la corrida que sigue debe ser offline de verdad.
 */
async function sondearExterior(url) {
  try {
    await fetch(url, { signal: AbortSignal.timeout(4000) })
    return { hay: true }
  } catch (fallo) {
    return { hay: false, causa: fallo.cause?.code ?? fallo.message }
  }
}

/** Mata lo que quede vivo (hijo del sidecar y clúster efímero) y borra temporales. */
async function limpiar(cluster, directorios) {
  await procesoHijoGlobal?.detener?.()
  if (cluster) {
    try {
      execFileSync(pgBin('pg_ctl'), ['-D', cluster, '-m', 'immediate', 'stop'], { stdio: 'ignore' })
    } catch {
      /* el clúster efímero se borra igual debajo */
    }
    rmSync(cluster, { recursive: true, force: true })
  }
  for (const dir of directorios) rmSync(dir, { recursive: true, force: true })
}

let PG = null
const pgBin = (nombre) => (PG ? join(PG, nombre) : nombre)

// ---------- R1: verificación de red cortada (solo con --red-cortada) ----------

console.log('— humo PC-F-B.5: flujo completo offline con el sidecar de B.4 —')

if (RED_CORTADA) {
  console.log('— parte R: verificación de que la red está cortada de verdad —')
  // Dos sondeos independientes: uno por DNS (nombre) y uno por TCP directo
  // (IP, sin DNS). Ambos deben FALLAR para declarar la corrida offline.
  const porDns = await sondearExterior('http://example.com')
  const porTcp = await sondearExterior('http://1.1.1.1')
  const ambosCortados = !porDns.hay && !porTcp.hay
  verificar('R1', ambosCortados,
    ambosCortados
      ? `exterior inalcanzable (DNS: ${porDns.causa} · TCP: ${porTcp.causa}) — corrida 100% offline`
      : `el exterior RESPONDE (DNS hay=${porDns.hay} · TCP hay=${porTcp.hay}): la red NO está cortada — esta corrida no vale como evidencia offline`)
  if (!ambosCortados) {
    console.error('✗ abortando: --red-cortada exige el exterior inalcanzable')
    process.exit(1)
  }
} else {
  console.log('  · sin --red-cortada: corrida del flujo (la evidencia offline plena lleva la bandera — ver bitácora sesión 5)')
}

// ---------- preparación: artefacto y bun --------------------------------------

if (!existsSync(join(RAIZ, 'dist'))) {
  console.error('✗ no hay artefactos en dist/ — correr primero: node scripts/build.mjs')
  process.exit(1)
}
if (!existsSync(join(APP_VENDOR, 'node_modules'))) {
  console.error('✗ el vendor no tiene node_modules (migraciones y seed usan su CLI) — correr antes: node scripts/build.mjs')
  process.exit(1)
}
try {
  execFileSync('bun', ['--version'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] })
} catch {
  console.error('✗ no se halló bun — el seed e2e del original corre con bun (e2e/seed.ts)')
  process.exit(1)
}

// ---------- parte B: el flujo completo -----------------------------------------

const dirConfigPrueba = mkdtempSync(join(tmpdir(), 'humo-offline-config-'))
let cluster = null
const temporales = [dirConfigPrueba]
/** Registro del servidor (reemitido por el sidecar) — para el barrido de secretos. */
const registroServidor = []

try {
  // B1 — PostgreSQL efímero local + migraciones del original.
  PG = localizarPostgres()
  const PUERTO_PG = await puertoLibre()
  cluster = mkdtempSync(join(tmpdir(), 'humo-offline-pg-'))
  console.log(`  · clúster efímero: puerto ${PUERTO_PG} (solo 127.0.0.1, confianza local)`)
  execFileSync(pgBin('initdb'), ['-D', cluster, '-U', 'suite', '--auth=trust', '-E', 'UTF8'], { stdio: 'ignore' })
  execFileSync(
    pgBin('pg_ctl'),
    [
      '-D', cluster,
      '-o', `-p ${PUERTO_PG} -c listen_addresses=127.0.0.1 -c unix_socket_directories=${cluster}`,
      '-w', '-t', '30',
      'start',
    ],
    { stdio: 'ignore' },
  )
  // Base «postgres» del clúster nuevo + URL SIN «neon.tech»: la condición
  // exacta que selecciona la rama PrismaPg (TCP) de src/lib/db.ts.
  const DATABASE_URL = `postgresql://suite@127.0.0.1:${PUERTO_PG}/postgres`
  console.log('  · migraciones del original (prisma migrate deploy, dueño único)')
  execFileSync('pnpm', ['exec', 'prisma', 'migrate', 'deploy'], {
    cwd: APP_VENDOR,
    env: { ...process.env, DATABASE_URL },
    stdio: 'ignore',
  })
  verificar('B1', true, `PostgreSQL efímero arriba (puerto ${PUERTO_PG}) + migraciones del original aplicadas`)

  // B2 — el usuario de plataforma se CREA sin internet: el seed e2e del
  // ORIGINAL (e2e/seed.ts) con bun, contra la base local. Es el mismo
  // archivo que siembra el e2e de Playwright del shell: cero lógica de
  // siembra nueva aquí (ADR-0004); la semilla de producción es PC-F-D.2.
  const salidaSeed = execFileSync('bun', ['run', 'e2e/seed.ts'], {
    cwd: APP_VENDOR,
    env: { ...process.env, DATABASE_URL },
    encoding: 'utf8',
  })
  verificar('B2', salidaSeed.includes(CORREO_E2E),
    `usuario de plataforma sembrado con el seed e2e del original (bun): ${CORREO_E2E}`)

  // B3 — el sidecar de B.4 arranca la suite real (salud = contrato C.2).
  const arranque = await arrancarSidecar({
    pgUrl: DATABASE_URL,
    configDir: dirConfigPrueba,
    alLog: (linea) => {
      registroServidor.push(linea)
      console.log(`  ${linea}`)
    },
    alArrancarHijo: (hijo) => {
      procesoHijoGlobal = hijo
    },
  })
  const BASE = arranque.url
  const salud = await fetch(`${BASE}/gestion/api/health`)
  verificar('B3', salud.status === 200,
    `sidecar arriba: ${BASE} · /gestion/api/health → ${salud.status}`)

  /**
   * Frasco de cookies mínimo: captura las cookies que fija una respuesta
   * (set-cookie) y las devuelve como cabecera Cookie. La WebView real
   * hace esto el navegador; el humo lo hace a mano para sondear por HTTP.
   */
  const frasco = { cookies: [] }
  function capturarCookies(respuesta) {
    frasco.cookies.push(...respuesta.headers.getSetCookie().map((c) => c.split(';')[0]))
  }
  function cabeceraCookie() {
    return frasco.cookies.length > 0 ? { Cookie: frasco.cookies.join('; ') } : {}
  }

  // B4 — la pantalla de acceso se sirve desde el runtime local.
  const ingresar = await fetch(`${BASE}/ingresar`)
  const cuerpoIngresar = await ingresar.text()
  verificar('B4', ingresar.status === 200 && cuerpoIngresar.includes('<html'),
    `/ingresar → ${ingresar.status} HTML (pantalla de acceso local)`)

  // B5 — EL INGRESO: la misma petición que hace el formulario del shell
  // (fetch /api/auth/sign-in/email con Origin del propio origen). Better
  // Auth autentica contra la base local y fija la cookie de sesión.
  const sesionRespuesta = await fetch(`${BASE}/api/auth/sign-in/email`, {
    method: 'POST',
    headers: {
      'Content-Type': 'application/json',
      Origin: BASE, // igual que window.location.origin del formulario real
    },
    body: JSON.stringify({ email: CORREO_E2E, password: CONTRASENA_E2E }),
  })
  const cuerpoSesion = await sesionRespuesta.text()
  const tokenSesion = sesionRespuesta.headers.getSetCookie().map((c) => c.split(';')[0]).join('; ')
  capturarCookies(sesionRespuesta)
  verificar('B5',
    sesionRespuesta.status === 200 && tokenSesion.length > 0 && cuerpoSesion.includes(CORREO_E2E),
    `POST /api/auth/sign-in/email → ${sesionRespuesta.status} + cookie de sesión fijada (usuario ${CORREO_E2E})`)

  // B6 — el servidor resuelve la sesión consultando la base local.
  const getSesion = await fetch(`${BASE}/api/auth/get-session`, { headers: cabeceraCookie() })
  const cuerpoGetSesion = await getSesion.text()
  verificar('B6', getSesion.status === 200 && cuerpoGetSesion.includes(CORREO_E2E),
    '/api/auth/get-session con la cookie → 200 con el usuario (sesión viva en la base local)')

  // B7 — EL PANEL: el conmutador de módulos saluda al usuario (SSR).
  const panel = await fetch(`${BASE}/panel`, { headers: cabeceraCookie() })
  const cuerpoPanel = await panel.text()
  verificar('B7', panel.status === 200 && cuerpoPanel.includes(NOMBRE_E2E),
    `/panel → ${panel.status} HTML con «${NOMBRE_E2E}» (el conmutador de la suite)`)

  // B8/B9/B10 — los módulos montados: gestión y obra bajo sesión, precons público.
  const gestion = await fetch(`${BASE}/gestion`, { headers: cabeceraCookie(), redirect: 'manual' })
  const cuerpoGestion = await gestion.text()
  verificar('B8', gestion.status === 200 && cuerpoGestion.includes('<html'),
    `/gestion → ${gestion.status} HTML (ConstrucHub montado, guard de sesión pasado)`)

  const precons = await fetch(`${BASE}/precons`)
  const cuerpoPrecons = await precons.text()
  verificar('B9', precons.status === 200 && cuerpoPrecons.includes('<html'),
    `/precons → ${precons.status} HTML (PreconsNav público montado)`)

  const obra = await fetch(`${BASE}/obra`, { headers: cabeceraCookie(), redirect: 'manual' })
  const cuerpoObra = await obra.text()
  verificar('B10', obra.status === 200 && cuerpoObra.includes('<html'),
    `/obra → ${obra.status} HTML (Control de Obra montado, guard de sesión pasado)`)

  // B11 — control negativo: sin cookie, el panel manda al ingreso.
  const panelAnonimo = await fetch(`${BASE}/panel`, { redirect: 'manual' })
  const ubicacionAnonima = panelAnonimo.headers.get('location') ?? ''
  verificar('B11',
    panelAnonimo.status >= 300 && panelAnonimo.status < 400 && ubicacionAnonima.includes('/ingresar'),
    `/panel SIN cookie → ${panelAnonimo.status} → ${ubicacionAnonima || '(sin ubicación)'} (el guard sigue intacto)`)

  // B12 — cierre de sesión: la revocación vive en la base local (la fila
  // se borra; el token queda muerto AUNQUE el cliente lo siga enviando).
  const salir = await fetch(`${BASE}/api/auth/sign-out`, {
    method: 'POST',
    headers: { ...cabeceraCookie(), Origin: BASE },
  })
  const panelTrasSalir = await fetch(`${BASE}/panel`, {
    headers: { Cookie: tokenSesion }, // la cookie MUERTA, a propósito
    redirect: 'manual',
  })
  const ubicacionSalir = panelTrasSalir.headers.get('location') ?? ''
  verificar('B12',
    salir.status === 200 &&
      panelTrasSalir.status >= 300 && panelTrasSalir.status < 400 && ubicacionSalir.includes('/ingresar'),
    `sign-out → ${salir.status} y /panel con la cookie muerta → ${panelTrasSalir.status} → ${ubicacionSalir || '(sin ubicación)'} (revocación real offline)`)

  // B13 — directriz 2: ningún secreto en el registro del servidor. Se
  // comparan los VALORES reales (secretos del sidecar, contraseña, token)
  // contra el registro reemitido — jamás se imprimen.
  const secretos = JSON.parse(readFileSync(join(dirConfigPrueba, 'secretos.json'), 'utf8'))
  const textoRegistro = registroServidor.join('\n')
  const prohibidos = [
    ['JWT_SECRET', secretos.jwt_secret],
    ['BETTER_AUTH_SECRET', secretos.better_auth_secret],
    ['contraseña de prueba', CONTRASENA_E2E],
    ['token de cookie', tokenSesion.split('=').at(-1) ?? tokenSesion],
  ]
  const filtrados = prohibidos.filter(([, valor]) => valor && textoRegistro.includes(valor))
  verificar('B13', filtrados.length === 0,
    filtrados.length === 0
      ? 'el registro del servidor no contiene ningún secreto (directriz 2)'
      : `el registro filtra: ${filtrados.map(([nombre]) => nombre).join(', ')}`)

  await arranque.detener()
  procesoHijoGlobal = null
} catch (fallo) {
  console.error(`✗ el humo falló: ${fallo.message}`)
  await limpiar(cluster, temporales)
  process.exit(1)
}

// ---------- veredicto ----------------------------------------------------------

await limpiar(cluster, temporales)
const fallos = resultados.filter((r) => !r.ok)
console.log('\n— veredicto del humo PC-F-B.5 —')
if (fallos.length > 0) {
  console.error(`  ✗ ${fallos.length}/${resultados.length} verificaciones fallaron`)
  process.exit(1)
}
console.log(`  ✓ ${resultados.length}/${resultados.length} verificaciones verdes`)
console.log('  ✓ ingresar → panel → /gestion, /precons, /obra: flujo completo')
console.log(RED_CORTADA
  ? '  ✓ con la red cortada de verdad — la propiedad central del proyecto (ADR-0002)'
  : '  ✓ flujo completo contra el runtime local (la corrida offline plena lleva --red-cortada — bitácora sesión 5)')
