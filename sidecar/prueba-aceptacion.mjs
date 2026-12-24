#!/usr/bin/env node
// =============================================================================
// PRUEBA DE ACEPTACIÓN PC-F-B.4 — Sidecar Node
// =============================================================================
// QUÉ HACE: verifica el criterio de la sección con la suite real de punta a
// punta: «La suite conecta a la base local; /gestion/api/health responde 200»,
// más los requisitos de la sección que el criterio resume:
//
//   PARTE A — configuración (unitaria, sin procesos):
//     A1  primer arranque genera secretos válidos (≥32 caracteres, aleatorios)
//     A2  el archivo persiste con permisos de solo-lectura del usuario (0600 POSIX)
//     A3  el segundo arranque REUTILIZA los mismos secretos (sesión estable)
//     A4  un archivo de secretos malformado falla con mensaje claro (sin regenerar)
//
//   PARTE B — end-to-end (el criterio de la sección, con la suite de verdad):
//     B1  PostgreSQL efímero local (mismo patrón del humo de B.2) + migraciones
//         del original desde el vendor (dueño único — hasta PC-F-D.1)
//     B2  el sidecar arranca el artefacto standalone con DATABASE_URL local
//     B3  /gestion/api/health → 200 {ok:true}            ← EL CRITERIO
//     B4  /gestion/api/auth/usuarios → 200 (cadena Prisma PrismaPg → PG por TCP:
//         «la suite conecta a la base local», probada contra la base real)
//     B5  la guarda de runtime local: una URL con «neon.tech» se RECHAZA
//     B6  reinicio con el mismo directorio de configuración: mismos secretos
//         (archivo intacto) y salud verde otra vez
//
// POR QUÉ: directriz 3 (AGENTS.md) — la automatización no es opcional. El humo
// de B.2 demostró el artefacto con secretos EFÍMEROS en memoria; esta prueba
// demuestra el PRODUCTO de B.4 (el sidecar) con secretos PERSISTENTES del
// usuario. La CI la corre en cada push (job `build`, después del humo).
//
// CONVENCIONES DE LA SUITE que respeta:
//   - Directriz 2: los secretos generados JAMÁS se imprimen — se verifican por
//     longitud, igualdad de bytes del archivo y permisos; el registro solo
//     dice «válidos/inválidos», nunca valores.
//   - La localización de binarios de PostgreSQL es la MISMA del humo de B.2
//     (PG_BINARIOS > PATH > /usr/lib/postgresql/* > ~/herramientas/pg*/bin):
//     el humo queda como evidencia congelada de su sección y esta prueba es
//     un artefacto independiente con la misma convención.
//   - Sin dependencias externas: Node 26 pelado (fetch global incluido).
//
// MODO DE USO:
//   node sidecar/prueba-aceptacion.mjs
//   (requiere el artefacto construido: node scripts/build.mjs)
// =============================================================================
import { execFileSync } from 'node:child_process'
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { createHash } from 'node:crypto'
import { createServer } from 'node:net'
import { arrancarSidecar } from './sidecar.mjs'
import { cargarSecretos, directorioConfig, LONGITUD_MINIMA } from './configuracion.mjs'

/** Raíz del repo (donde viven dist/, .vendor/ y sidecar/). */
const RAIZ = join(import.meta.dirname, '..')

/** Clon vendor del original: de ahí salen las migraciones (hasta PC-F-D.1). */
const APP_VENDOR = join(RAIZ, '.vendor', 'construchub-suite', 'apps', 'plataforma')

/** Resultados acumulados de todas las verificaciones para el veredicto final. */
const resultados = []
let procesoHijoGlobal = null // limpieza de emergencia si la prueba revienta a mitad

/** Registra una verificación (id, ok, detalle) y la imprime con su veredicto. */
function verificar(id, ok, detalle) {
  resultados.push({ id, ok, detalle })
  console.log(`  ${ok ? '✓' : '✗'} ${id} — ${detalle}`)
}

// ---------- PostgreSQL efímero (mismo patrón del humo de B.2) -------------------

/** Localiza binarios de PostgreSQL — mismo orden de búsqueda que el humo B.2. */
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

// ---------- limpieza -----------------------------------------------------------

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

// ---------- PARTE A: configuración (unitaria) ----------------------------------

console.log('— parte A: configuración local y secretos de sesión —')

/** Directorios de configuración temporales (aislados: la prueba no toca nada real). */
const dirA1 = mkdtempSync(join(tmpdir(), 'sidecar-a1-'))
const dirA2 = mkdtempSync(join(tmpdir(), 'sidecar-a2-'))
try {
  // A1 — primer arranque: genera secretos válidos y aleatorios.
  const primerUso = cargarSecretos(directorioConfig(dirA1))
  const segundoContexto = cargarSecretos(directorioConfig(dirA2)) // otro usuario nuevo
  const largosValidos =
    primerUso.jwt_secret.length >= LONGITUD_MINIMA &&
    primerUso.better_auth_secret.length >= LONGITUD_MINIMA
  const aleatorios = primerUso.jwt_secret !== segundoContexto.jwt_secret
  verificar('A1', largosValidos && aleatorios,
    largosValidos && aleatorios
      ? 'primer arranque genera secretos ≥32 caracteres, aleatorios por instalación'
      : 'los secretos generados no cumplen la regla o no son aleatorios')

  // A2 — persistencia con permisos de usuario: solo-lectura del dueño (POSIX).
  const rutaSecretos = join(dirA1, 'secretos.json')
  const modo = statSync(rutaSecretos).mode & 0o777
  const permisosOk = process.platform === 'win32' ? true : modo === 0o600
  verificar('A2', permisosOk,
    process.platform === 'win32'
      ? 'en Windows protegen los ACL de %APPDATA% (chmod es no-op)'
      : `secretos.json persiste con modo 0${modo.toString(8)} (solo el usuario)`)

  // A3 — segundo arranque: REUTILIZA (el archivo no cambia).
  const antes = readFileSync(rutaSecretos, 'utf8')
  const reutilizados = cargarSecretos(directorioConfig(dirA1))
  const estable = readFileSync(rutaSecretos, 'utf8') === antes &&
    reutilizados.jwt_secret === primerUso.jwt_secret
  verificar('A3', estable, estable ? 'el segundo arranque reutiliza los mismos secretos (sesión estable)' : 'los secretos se regeneraron: la sesión se invalidaría en cada arranque')

  // A4 — archivo malformado: fallo claro, sin regeneración silenciosa.
  writeFileSync(rutaSecretos, '{esto no es json', { flag: 'w' })
  let falloClaro = null
  try {
    cargarSecretos(directorioConfig(dirA1))
  } catch (fallo) {
    falloClaro = fallo
  }
  verificar('A4', falloClaro !== null && /dañado|JSON/.test(falloClaro.message),
    'un archivo de secretos dañado falla con mensaje claro (no se regenera en silencio)')
} finally {
  rmSync(dirA1, { recursive: true, force: true })
  rmSync(dirA2, { recursive: true, force: true })
}

// ---------- PARTE B: end-to-end (el criterio de la sección) --------------------

console.log('— parte B: sidecar + PostgreSQL efímero + suite real —')

const dirConfigPrueba = mkdtempSync(join(tmpdir(), 'sidecar-config-'))
let cluster = null
const temporales = [dirConfigPrueba]

try {
  // B1 — PostgreSQL efímero local + migraciones del original.
  PG = localizarPostgres()
  const PUERTO_PG = await puertoLibre()
  cluster = mkdtempSync(join(tmpdir(), 'sidecar-pg-'))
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
  // La base «postgres» del clúster nuevo + URL SIN «neon.tech»: exactamente la
  // condición que selecciona la rama PrismaPg (TCP) de src/lib/db.ts.
  const DATABASE_URL = `postgresql://suite@127.0.0.1:${PUERTO_PG}/postgres`
  console.log('  · migraciones del original (prisma migrate deploy, dueño único)')
  execFileSync('pnpm', ['exec', 'prisma', 'migrate', 'deploy'], {
    cwd: APP_VENDOR,
    env: { ...process.env, DATABASE_URL },
    stdio: 'ignore',
  })

  // B5 — guarda de runtime local: Neon se rechaza ANTES de arrancar nada.
  let rechazoNeon = null
  try {
    await arrancarSidecar({
      pgUrl: 'postgresql://usuario@ep-prueba.neon.tech/base?sslmode=require',
      configDir: dirConfigPrueba,
      alLog: () => {},
    })
  } catch (fallo) {
    rechazoNeon = fallo
  }
  verificar('B5', rechazoNeon !== null && rechazoNeon.message.includes('neon.tech'),
    'una URL de Neon se rechaza con diagnóstico (runtime local fiel — ADR-0002)')

  // B2/B3/B4 — el sidecar arranca la suite real contra la base local.
  const arranque1 = await arrancarSidecar({
    pgUrl: DATABASE_URL,
    configDir: dirConfigPrueba,
    alLog: (linea) => console.log(`  ${linea}`),
    alArrancarHijo: (hijo) => {
      procesoHijoGlobal = hijo
    },
  })
  verificar('B2', true, `sidecar arriba con la suite real: ${arranque1.url} (puerto dinámico ${arranque1.puerto})`)

  // B3 — EL CRITERIO de la sección: /gestion/api/health responde 200.
  const salud = await fetch(`${arranque1.url}/gestion/api/health`)
  const cuerpoSalud = await salud.text()
  verificar('B3', salud.status === 200 && cuerpoSalud.includes('"ok":true'),
    `/gestion/api/health → ${salud.status} {ok:true} — EL CRITERIO de PC-F-B.4`)

  // B4 — la suite CONECTA a la base local (Prisma PrismaPg → PostgreSQL TCP).
  const usuarios = await fetch(`${arranque1.url}/gestion/api/auth/usuarios`)
  const cuerpoUsuarios = await usuarios.text()
  verificar('B4', usuarios.status === 200 && cuerpoUsuarios.includes('"usuarios"'),
    '/gestion/api/auth/usuarios → 200 (Prisma PrismaPg → PostgreSQL local por TCP)')

  // B6 — reinicio: mismos secretos (archivo intacto) y salud verde otra vez.
  const huellaAntes = createHash('sha256').update(readFileSync(join(dirConfigPrueba, 'secretos.json'))).digest('hex')
  await arranque1.detener()
  procesoHijoGlobal = null
  const arranque2 = await arrancarSidecar({
    pgUrl: DATABASE_URL,
    configDir: dirConfigPrueba,
    alLog: () => {},
    alArrancarHijo: (hijo) => {
      procesoHijoGlobal = hijo
    },
  })
  const huellaDespues = createHash('sha256').update(readFileSync(join(dirConfigPrueba, 'secretos.json'))).digest('hex')
  const salud2 = await fetch(`${arranque2.url}/gestion/api/health`)
  verificar(
    'B6',
    huellaAntes === huellaDespues && salud2.status === 200,
    'reinicia reutilizando los secretos (archivo intacto) y la salud vuelve a 200',
  )
  await arranque2.detener()
  procesoHijoGlobal = null
} catch (fallo) {
  console.error(`✗ la prueba falló: ${fallo.message}`)
  await limpiar(cluster, temporales)
  process.exit(1)
}

// ---------- veredicto ----------------------------------------------------------

await limpiar(cluster, temporales)
const fallos = resultados.filter((r) => !r.ok)
console.log('\n— veredicto de la prueba PC-F-B.4 —')
if (fallos.length > 0) {
  console.error(`  ✗ ${fallos.length}/${resultados.length} verificaciones fallaron`)
  process.exit(1)
}
console.log(`  ✓ ${resultados.length}/${resultados.length} verificaciones verdes`)
console.log('  ✓ la suite conecta a la base local y /gestion/api/health responde 200')
console.log('  ✓ sidecar Node con secretos persistentes y puerto dinámico — criterio PC-F-B.4')
