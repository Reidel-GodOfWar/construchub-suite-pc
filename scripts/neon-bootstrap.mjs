#!/usr/bin/env node
// =============================================================================
// NEON BOOTSTRAP — el territorio Neon en el linaje del pin (PC-F-E.2)
// =============================================================================
// QUÉ HACE: prepara la base del territorio Neon (o de CUALQUIER PostgreSQL
// remoto del territorio) para la sincronización de PC-F-E:
//
//   1. MIGRACIONES del pin: `prisma migrate deploy` desde el vendor (la
//      MISMA vía del motor de D.1 — la base queda en el linaje exacto del
//      pin: esquemas construchub/auth/controlobra + vistas puente).
//   2. ESQUEMA SYNC: aplica src-tauri/orquestacion/src/sync_esquema.sql (la
//      FUENTE ÚNICA — el MISMO archivo que instala el motor Rust sobre la
//      base local del perfil; el diseño de PC-F-E.1 §5 en SQL concreto).
//   3. IDENTIDAD: escribe el equipo_id del territorio en sync.estado (ON
//      CONFLICT DO NOTHING: si la base ya tiene identidad, la EXISTENTE
//      gana — re-preparar no re-identifica).
//   4. VERIFICACIÓN: un bloque DO con las cuentas del diseño (migraciones
//      aplicadas, disparadores del conjunto, tablas sync, vistas puente,
//      esquemas, identidad) — si algo no cuadra, RAISE EXCEPTION y el
//      script muere con el detalle (la verificación es un contrato, no un
//      print).
//
// POR QUÉ por prisma y no por el motor Rust: el motor aún no habla TLS
// (rustls llega con PC-F-E.3 — ADR-0005) y Neon no acepta conexiones sin
// él; el prisma del vendor sí lo trae. La base LOCAL del perfil no pasa
// por aquí: el motor la prepara en el arranque (D.1 + el instalador del
// esquema) — este script es solo el extremo del territorio en la nube.
//
// CONVENCIONES DE LA SUITE que respeta:
//   - Directriz 2 (AGENTS.md): la URL llega por argumento y JAMÁS se
//     registra — el registro la muestra SIN credenciales (patrón
//     urlParaLog del sidecar). Ningún secreto vive en este repo.
//   - ADR-0004: el vendor del pin es la fuente de las migraciones (nada
//     de SQL propio duplicado); el esquema sync es pegamento NUESTRO sobre
//     la base, jamás sobre el pin.
//   - Sin dependencias externas: Node pelado (misma convención que
//     vendor.mjs/build.mjs); prisma y pnpm son del vendor instalado.
//
// MODO DE USO:
//   node scripts/neon-bootstrap.mjs --url <url-postgres> [--equipo <id>]
//   node scripts/neon-bootstrap.mjs --prueba   (auto-prueba con PG efímero,
//                                              sin red ni credencial alguna)
// =============================================================================
import { execFileSync } from 'node:child_process'
import {
  existsSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  rmSync,
  writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

// ---------- constantes --------------------------------------------------------

/** Raíz del repo (donde viven AGENTS.md, suite.pin.json y overlays/). */
const RAIZ = join(import.meta.dirname, '..')

/** Clon vendor del pin (materializado por scripts/vendor.mjs). */
const VENDOR = join(RAIZ, '.vendor', 'construchub-suite')

/** La app del shell dentro del vendor (su prisma aplica las migraciones). */
const APP = join(VENDOR, 'apps', 'plataforma')

/** La FUENTE ÚNICA del esquema sync (el mismo include_str! del motor). */
const SQL_SYNC = readFileSync(join(RAIZ, 'src-tauri', 'orquestacion', 'src', 'sync_esquema.sql'), 'utf8')

/** Carpeta de migraciones del pin (la cuenta esperada sale de aquí). */
const MIGRACIONES = join(APP, 'prisma', 'migrations')

// ---------- argumentos --------------------------------------------------------

/** El valor de una bandera: --clave valor o --clave=valor (None si falta). */
function valorDe(clave) {
  const args = process.argv.slice(2)
  const igual = args.find((a) => a.startsWith(`--${clave}=`))
  if (igual) return igual.slice(clave.length + 3)
  const posicion = args.indexOf(`--${clave}`)
  if (posicion !== -1 && args[posicion + 1] && !args[posicion + 1].startsWith('--')) {
    return args[posicion + 1]
  }
  return undefined
}

const args = process.argv.slice(2)
const AYUDA = args.includes('--ayuda') || args.includes('-h')
const PRUEBA = args.includes('--prueba')
const urlArg = valorDe('url')
const equipoArg = valorDe('equipo')

if (AYUDA) {
  console.log(`Uso:
  node scripts/neon-bootstrap.mjs --url <url-postgres> [--equipo <id>]
      Prepara el territorio: migraciones del pin + esquema sync + identidad
      + verificación. La URL jamás se registra (directriz 2).
  node scripts/neon-bootstrap.mjs --prueba
      Auto-prueba completa contra un PostgreSQL efímero local: los mismos
      pasos, sin red ni credencial (la corre la CI en el job build).`)
  process.exit(0)
}
if (!PRUEBA && !urlArg) {
  console.error('✗ falta la URL del territorio: --url <url-postgres>  (--ayuda para más)')
  process.exit(2)
}

// ---------- utilidades --------------------------------------------------------

/** La URL para el registro SIN credenciales (patrón urlParaLog del sidecar):
 *  lo que se ve es el host y la base — jamás usuario ni contraseña. */
function urlParaLog(url) {
  try {
    const u = new URL(url)
    return `${u.protocol}//${u.host}${u.pathname}`
  } catch {
    return '<url ilegible>'
  }
}

/**
 * El endpoint DIRECTO del que trae la URL: Neon sirve cada rama con DOS
 * endpoints — el «-pooler» (PgBouncer en modo transacción, para cargas
 * transaccionales con muchas conexiones) y el directo. Las MIGRACIONES y
 * el DDL exigen el directo: los bloqueos consultivos de prisma y el DDL de
 * una sesión no sobreviven al pooler en modo transacción. Si la URL trae
 * el pooler, se deriva el directo (quitar «-pooler» del primer etiqueta
 * del host) y se anota el cambio — la URL que queda en el perfil la decide
 * el usuario (el motor de E.3 podrá usar cualquiera).
 */
function urlDirecta(url) {
  try {
    const u = new URL(url)
    const etiqueta = u.hostname.split('.')[0]
    if (etiqueta.endsWith('-pooler')) {
      const directo = etiqueta.slice(0, -'-pooler'.length)
      u.hostname = [directo, ...u.hostname.split('.').slice(1)].join('.')
      console.log(`  · URL con pooler: migraciones y DDL van por el endpoint DIRECTO (${u.hostname})`)
      return u.toString()
    }
    return url
  } catch {
    return url
  }
}

/** Ejecuta un paso con salida viva; si falla, muere con el paso que reventó. */
function ejecutar(titulo, comando, argumentos, opciones = {}) {
  console.log(`\n— ${titulo} —`)
  try {
    execFileSync(comando, argumentos, { stdio: 'inherit', ...opciones })
  } catch (fallo) {
    console.error(`\n✗ el paso falló: ${titulo}`)
    if (fallo.stderr) console.error(String(fallo.stderr).slice(0, 2000))
    process.exit(1)
  }
}

/** Ejecuta un SQL por el prisma del vendor («db execute»: sin resultados —
 *  la verificación con resultados vive en el bloque DO, que RAISE-iona). */
function sql(archivo, url, titulo) {
  ejecutar(titulo, 'pnpm', ['exec', 'prisma', 'db', 'execute', '--file', archivo], {
    cwd: APP,
    env: { ...process.env, DATABASE_URL: url },
  })
}

// ---------- la preparación del territorio --------------------------------------

/**
 * Prepara el territorio (los cuatro pasos de la cabecera). Devuelve el
 * resumen para pintar. La URL jamás se registra: los pasos la pasan al
 * prisma por entorno y el registro muestra la forma sin credenciales.
 */
function preparar(urlBruta, equipo) {
  // 0. Prerrequisitos con diagnóstico claro (directriz 1).
  if (!existsSync(join(APP, 'node_modules'))) {
    console.error('✗ el vendor no está instalado. Correr antes: node scripts/build.mjs')
    process.exit(1)
  }

  const url = urlDirecta(urlBruta)
  console.log(`· territorio: ${urlParaLog(url)}`)

  // 1. Migraciones del pin (la misma vía del motor de D.1).
  ejecutar('migraciones: prisma migrate deploy (el linaje del pin)', 'pnpm', [
    'exec',
    'prisma',
    'migrate',
    'deploy',
  ], { cwd: APP, env: { ...process.env, DATABASE_URL: url } })

  // 2. El esquema sync (la fuente única del motor).
  sql(join(RAIZ, 'src-tauri', 'orquestacion', 'src', 'sync_esquema.sql'), url, 'esquema sync: outbox + tombstones + conflictos + corridas + disparadores')

  // 3. La identidad del territorio (la existente gana SIEMPRE).
  const equipoFinal = equipo || crypto.randomUUID()
  const tmpEquipo = mkdtempSync(join(tmpdir(), 'neon-equipo-'))
  try {
    const lit = (v) => `'${String(v).replaceAll("'", "''")}'`
    const rutaEquipo = join(tmpEquipo, 'equipo.sql')
    writeFileSync(
      rutaEquipo,
      `INSERT INTO sync.estado (clave, valor) VALUES ('equipo_id', ${lit(equipoFinal)})\n` +
        `ON CONFLICT (clave) DO NOTHING;\n`,
    )
    sql(rutaEquipo, url, 'identidad: equipo_id del territorio (ON CONFLICT: la existente gana)')
  } finally {
    rmSync(tmpEquipo, { recursive: true, force: true })
  }

  // 4. La verificación — las cuentas del diseño como CONTRATO (RAISE si no).
  const esperadas = readdirSync(MIGRACIONES, { withFileTypes: true })
    .filter((e) => e.isDirectory()).length
  const disparadores = (SQL_SYNC.match(/^CREATE TRIGGER /gm) || []).length
  const tablasSync = (SQL_SYNC.match(/^CREATE TABLE IF NOT EXISTS sync\./gm) || []).length
  const vistasPuente = 13 // las estáticas de vistas_puente_topologia del pin (la otra migración crea más por DO dinámico)
  const tmpVerificar = mkdtempSync(join(tmpdir(), 'neon-verificar-'))
  try {
    const rutaVerificar = join(tmpVerificar, 'verificar.sql')
    writeFileSync(
      rutaVerificar,
      `DO $verificar$\nDECLARE\n` +
        `  n integer;\n` +
        `  v text;\n` +
        `BEGIN\n` +
        `  SELECT count(*) INTO n FROM _prisma_migrations WHERE finished_at IS NOT NULL AND rolled_back_at IS NULL;\n` +
        `  IF n <> ${esperadas} THEN RAISE EXCEPTION 'verificación: migraciones aplicadas = % (esperadas ${esperadas} — ¿linaje del pin?)', n; END IF;\n` +
        `  SELECT count(*) INTO n FROM pg_trigger WHERE tgname = 'sync_captura' AND NOT tgisinternal;\n` +
        `  IF n <> ${disparadores} THEN RAISE EXCEPTION 'verificación: disparadores del conjunto = % (esperados ${disparadores} — PC-F-E.1 §2)', n; END IF;\n` +
        `  SELECT count(*) INTO n FROM pg_tables WHERE schemaname = 'sync';\n` +
        `  IF n <> ${tablasSync} THEN RAISE EXCEPTION 'verificación: tablas del esquema sync = % (esperadas ${tablasSync})', n; END IF;\n` +
        `  SELECT count(*) INTO n FROM pg_views WHERE schemaname = 'public';\n` +
        `  IF n < ${vistasPuente} THEN RAISE EXCEPTION 'verificación: vistas puente = % (mínimo ${vistasPuente})', n; END IF;\n` +
        `  SELECT count(*) INTO n FROM pg_namespace WHERE nspname IN ('construchub', 'auth', 'controlobra', 'sync');\n` +
        `  IF n <> 4 THEN RAISE EXCEPTION 'verificación: esquemas del dominio = % (esperados 4)', n; END IF;\n` +
        `  SELECT valor INTO v FROM sync.estado WHERE clave = 'equipo_id';\n` +
        `  IF v IS NULL OR v = '' THEN RAISE EXCEPTION 'verificación: falta la identidad (sync.estado.equipo_id)'; END IF;\n` +
        `END\n$verificar$;\n`,
    )
    sql(rutaVerificar, url, 'verificación: las cuentas del diseño (cualquier descuadre revienta)')
  } finally {
    rmSync(tmpVerificar, { recursive: true, force: true })
  }

  console.log(`\n— territorio listo —`)
  console.log(`  · migraciones del pin: ${esperadas}/${esperadas} aplicadas`)
  console.log(`  · conjunto de captura: ${disparadores} tablas con disparador`)
  console.log(`  · esquema sync: ${tablasSync} tablas (outbox, tombstones, conflictos, corridas, adjuntos, estado)`)
  console.log(`  · vistas puente: ${vistasPuente}+ en public`)
  console.log(`  · identidad del territorio: ${equipoFinal} (si la base ya tenía una, la EXISTENTE queda — re-preparar no re-identifica)`)
  console.log(`  · la URL y sus credenciales viven SOLO en el perfil local (directriz 2)`)
}

// ---------- auto-prueba (la corre la CI: sin red ni credenciales) --------------

/** Puerto TCP libre en 127.0.0.1 (enlaza al 0, anota y suelta — el mismo
 *  mecanismo del sidecar, aquí inline para no importar su módulo). */
async function puertoLibre() {
  const { createServer } = await import('node:net')
  return new Promise((resolver, rechazar) => {
    const oyente = createServer()
    oyente.once('error', rechazar)
    oyente.listen(0, '127.0.0.1', () => {
      const puerto = oyente.address().port
      oyente.close(() => resolver(puerto))
    })
  })
}

/** Localiza binarios de PostgreSQL (mismo orden que los humos de B.2). */
function localizarPostgres() {
  if (process.env.PG_BINARIOS && existsSync(join(process.env.PG_BINARIOS, 'initdb'))) {
    return process.env.PG_BINARIOS
  }
  try {
    execFileSync('initdb', ['--version'], { encoding: 'utf8' })
    return ''
  } catch {
    /* sigue el orden de búsqueda */
  }
  const candidatos = []
  const bases = ['/usr/lib/postgresql', `${process.env.HOME}/.herramientas`]
  for (const base of bases) {
    let entradas
    try {
      entradas = readdirSync(base)
    } catch {
      continue
    }
    for (const entrada of entradas) {
      const bin = join(base, entrada, 'bin')
      if (existsSync(join(bin, 'initdb'))) candidatos.push(bin)
    }
  }
  candidatos.sort()
  return candidatos.pop() ?? null
}

async function autoPrueba() {
  console.log('— auto-prueba del bootstrap: PostgreSQL efímero, sin red ni credenciales —')
  const pg = localizarPostgres()
  if (!pg) {
    console.error('✗ no se hallaron binarios de PostgreSQL (PG_BINARIOS, PATH, /usr/lib/postgresql/*, ~/.herramientas/pg*/bin)')
    process.exit(1)
  }
  const pgBin = (nombre) => (pg ? join(pg, nombre) : nombre)

  // Clúster efímero (el patrón del humo de B.2: confianza local, 127.0.0.1,
  // socket dentro del propio clúster, se destruye al final).
  const PUERTO = await puertoLibre()
  const clúster = mkdtempSync(join(tmpdir(), 'neon-bootstrap-pg-'))
  try {
    execFileSync(pgBin('initdb'), ['-D', clúster, '-U', 'suite', '--auth=trust', '-E', 'UTF8'], {
      stdio: 'ignore',
    })
    execFileSync(
      pgBin('pg_ctl'),
      [
        '-D', clúster,
        '-o', `-p ${PUERTO} -c listen_addresses=127.0.0.1 -c unix_socket_directories=${clúster}`,
        '-w', '-t', '30',
        'start',
      ],
      { stdio: 'ignore' },
    )
    console.log(`  · clúster efímero arriba (puerto ${PUERTO}) — hace de territorio remoto`)

    // La base «postgres» del clúster efímero hace de territorio: el
    // bootstrap no distingue destinos (misma URL, mismos pasos, mismo
    // contrato) — la auto-prueba ejercita TODO el camino del operador.
    const url = `postgresql://suite@127.0.0.1:${PUERTO}/postgres`
    preparar(url, 'equipo-autoprueba')

    // La identempotencia: re-preparar NO cambia la identidad ni revienta.
    preparar(url, 'equipo-que-no-debe-ganar')
    console.log('\n✓ auto-prueba completa: el bootstrap del territorio funciona y es idempotente')
  } finally {
    try {
      execFileSync(pgBin('pg_ctl'), ['-D', clúster, '-m', 'immediate', 'stop'], { stdio: 'ignore' })
    } catch {
      /* el clúster se borra igual debajo */
    }
    rmSync(clúster, { recursive: true, force: true })
  }
}

// ---------- cierre --------------------------------------------------------------

if (PRUEBA) {
  autoPrueba().catch((fallo) => {
    console.error(`✗ la auto-prueba falló: ${fallo.message}`)
    process.exit(1)
  })
} else {
  preparar(urlArg, equipoArg)
}
