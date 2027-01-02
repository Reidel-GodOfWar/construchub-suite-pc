#!/usr/bin/env node
// =============================================================================
// PG EMBEBIDO — Materialización del pin + ciclo de vida del clúster (PC-F-B.3)
// =============================================================================
// QUÉ HACE: trae a la máquina los binarios portables de PostgreSQL para
// Windows pineados en `scripts/pg.pin.json` (línea embedded-postgres de zonky
// por Maven Central: URL reproducible + SHA-256 — ADR-0004 aplicado a los
// binarios de la base: JAMÁS viven en el repo, el pin vive en el JSON) y
// gobierna el clúster local del escritorio:
//
//   1. MATERIALIZAR (modo por omisión, idempotente como scripts/vendor.mjs):
//      descarga el jar pineado, verifica SHA-256 y tamaño, lo desempaca
//      (jar → txz → árbol bin/ lib/ share/) en la carpeta local de la app y
//      deja la marca `pg-embebido.json` que atestigua el pin materializado.
//   2. ARRANCAR (`--arrancar`): initdb del clúster si no existe (confianza
//      local, solo 127.0.0.1) y `pg_ctl start` con PUERTO DINÁMICO — jamás un
//      servicio de Windows, jamás permisos elevados: postgres.exe corre como
//      proceso hijo ordinario del usuario.
//   3. PARAR (`--parar`): `pg_ctl stop -m fast` con checkpoint limpio.
//   4. PRUEBA DE ACEPTACIÓN (`--prueba`, la que corre la CI en windows-latest):
//      el criterio de la sección — «PG local acepta conexiones TCP; medición
//      de tamaño y arranque en frío documentada» — con TODAS las mediciones:
//      initdb en frío, primera levantada, arranque en caliente, parada limpia
//      y tamaño real en disco.
//
// LA MISMA PUERTA DEL MOTOR (PC-F-C.2): el arranque imprime la URL
// `postgresql://suite@127.0.0.1:<puerto>/postgres` — la forma EXACTA que la
// guarda de PG del motor espera (sin «neon.tech», TCP a 127.0.0.1). El día
// que la app arranque el clúster embebido, esa URL entra por la puerta que
// hoy usan los perfiles: NADA del motor cambia (informe del espique B.3).
//
// CONVENCIONES DE LA SUITE que respeta:
//   - Directriz 2 (AGENTS.md): la carpeta del clúster y los binarios viven en
//     la configuración LOCAL del usuario (%APPDATA%/%LOCALAPPDATA% en Windows,
//     `.pg-embebido/` gitignored en desarrollo), jamás en el repo; la URL no
//     lleva contraseña (confianza local, igual que el clúster efímero de las
//     pruebas — tests/comun/mod.rs) y nada sensible se imprime.
//   - ADR-0002 (runtime local fiel): PostgreSQL 17 — la misma major de los PG
//     efímeros de las pruebas y del entorno del agente.
//   - Directriz 1: comentarios en español explicando QUÉ, POR QUÉ y con qué
//     convención se alinea cada pieza.
//   - Sin dependencias externas: Node pelado (fetch global incluido), igual
//     que scripts/vendor.mjs y los humos de la fase B.
//
// TRAMPA DEL DEMONIO (lección de C.2 aplicada): `pg_ctl start` daemoniza a
// postgres.exe, que HEREDA los descriptores de pg_ctl — con tuberías la
// lectura esperaría un EOF que el demonio jamás cierra. Por eso TODO pg_ctl
// corre con stdio nulo y el registro del servidor va al archivo `-l` (el
// diagnóstico de un arranque fallido se lee del archivo, no de la tubería).
//
// MODO DE USO:
//   node scripts/pg-embebido.mjs                 materializa (idempotente)
//   node scripts/pg-embebido.mjs --verificar     solo veredicto, no repara
//   node scripts/pg-embebido.mjs --arrancar       clúster arriba → URL por stdout
//   node scripts/pg-embebido.mjs --parar         parada limpia (pg_ctl stop)
//   node scripts/pg-embebido.mjs --prueba        criterio con mediciones (CI)
//   Flags: --binarios <dir> --datos <dir>  ·  Entorno: CONSTRUHUB_PG_BINARIOS,
//   CONSTRUHUB_PG_DATOS (overrides de las rutas, las pruebas los usan).
//
// DESARROLLO FUERA DE WINDOWS: los binarios pineados son PE de Windows y no
// corren en Linux; la materialización sí es verificable (archivos son
// archivos — mismo argumento del espique), y el ciclo de vida se puede probar
// apuntando `--binarios` al PG de Linux del entorno (p. ej.
// /tmp/my-project/herramientas/pg/bin): el script resuelve `pg_ctl` con o sin
// `.exe` para que el MISMO código sirva en ambos. El veredicto del criterio
// lo da la CI en `windows-latest` (job pg-windows) con los binarios de verdad.
// =============================================================================
import { spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { connect, createServer } from 'node:net'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'

// ---------- constantes --------------------------------------------------------

/** Raíz del repo (donde viven suite.pin.json y scripts/pg.pin.json). */
const RAIZ = join(import.meta.dirname, '..')

/** El pin del artefacto PG: única referencia de los binarios consumidos. */
const PIN = JSON.parse(readFileSync(join(RAIZ, 'scripts', 'pg.pin.json'), 'utf8'))

/** Nombre de la marca de materialización (en la raíz del árbol zonky). */
const MARCA_BINARIOS = 'pg-embebido.json'

/** Nombre de la marca de propiedad del clúster (dentro de la carpeta de datos). */
const MARCA_DATOS = 'construchub-pg.json'

/** Usuario del clúster local (sin contraseña: confianza local en 127.0.0.1). */
const USUARIO = 'suite'

// ---------- argumentos --------------------------------------------------------

/** Valor del flag `--<nombre> <valor>` (null si no viene). */
function bandera(nombre) {
  const posicion = process.argv.indexOf(nombre)
  return posicion > -1 ? process.argv[posicion + 1] ?? null : null
}

const SOLO_VERIFICAR = process.argv.includes('--verificar')
const ARRANCAR = process.argv.includes('--arrancar')
const PARAR = process.argv.includes('--parar')
const PRUEBA = process.argv.includes('--prueba')

// ---------- rutas del usuario (directriz 2: nada en el repo) ------------------

/** Carpeta RAÍZ de la materialización: flag > entorno > carpeta local de la
 *  app. En Windows %LOCALAPPDATA%\construchub-suite-pc\pg (los binarios son
 *  programa, no configuración que deba viajar en perfiles de red); en
 *  desarrollo, `.pg-embebido/binarios` (gitignored). */
function rutaBinarios() {
  const porFlag = bandera('--binarios') ?? process.env.CONSTRUHUB_PG_BINARIOS
  if (porFlag) return porFlag
  if (process.platform === 'win32') {
    if (!process.env.LOCALAPPDATA) {
      console.error('✗ falta la variable LOCALAPPDATA — no se puede resolver la carpeta local de la app')
      process.exit(1)
    }
    return join(process.env.LOCALAPPDATA, 'construchub-suite-pc', 'pg')
  }
  return join(RAIZ, '.pg-embebido', 'binarios')
}

/** Carpeta de datos del clúster: flag > entorno > %APPDATA% en Windows (la
 *  ubicación que el Plan Maestro fija para el init del clúster embebido, la
 *  misma raíz de configuración que perfiles.json y secretos.json — directriz
 *  2); en desarrollo, `.pg-embebido/datos` (gitignored). */
function rutaDatos() {
  const porFlag = bandera('--datos') ?? process.env.CONSTRUHUB_PG_DATOS
  if (porFlag) return porFlag
  if (process.platform === 'win32') {
    if (!process.env.APPDATA) {
      console.error('✗ falta la variable APPDATA — no se puede resolver la configuración del usuario')
      process.exit(1)
    }
    return join(process.env.APPDATA, 'construchub-suite-pc', 'pg-datos')
  }
  return join(RAIZ, '.pg-embebido', 'datos')
}

// ---------- utilidades --------------------------------------------------------

/** Sale con código 1 imprimiendo el diagnóstico en español. */
function fallar(mensaje) {
  console.error(`✗ ${mensaje}`)
  process.exit(1)
}

/** Corre un proceso y devuelve el resultado (stdio nulo por defecto: ver la
 *  «trampa del demonio» en la cabecera; solo initdb y pg_isready capturan
 *  salida, porque ninguno es demonio). */
function correr(programa, argumentos, capturar = false) {
  return spawnSync(programa, argumentos, {
    encoding: 'utf8',
    stdio: capturar ? 'pipe' : 'ignore',
  })
}

/** Ruta de un binario de PG en una carpeta: con `.exe` (línea zonky de
 *  Windows) o sin él (PG de Linux del entorno de desarrollo) — el MISMO
 *  código sirve en ambos mundos. null si no está. */
function bin(directorio, nombre) {
  for (const candidata of [join(directorio, `${nombre}.exe`), join(directorio, nombre)]) {
    if (existsSync(candidata)) return candidata
  }
  return null
}

/** ¿Es el árbol de la línea zonky (ejecutables en `<raíz>/bin` con `lib/` y
 *  `share/` a su lado — postgres.exe los necesita en runtime)? La distingue
 *  de un PG plano del entorno (ejecutables sueltos, sin share/). */
function esArbolZonky(raiz) {
  return bin(join(raiz, 'bin'), 'pg_ctl') !== null && existsSync(join(raiz, 'share'))
}

/** Carpeta donde viven los EJECUTABLES de una materialización: `<raíz>/bin`
 *  (árbol zonky) o la raíz misma (PG plano del entorno de desarrollo). */
function carpetaEjecutables(raiz) {
  return esArbolZonky(raiz) ? join(raiz, 'bin') : raiz
}

/** Tamaño total en bytes de un árbol (la medición de disco de la prueba). */
function tamanoRecursivo(ruta) {
  let total = 0
  let entradas
  try {
    entradas = readdirSync(ruta, { withFileTypes: true })
  } catch {
    return 0
  }
  for (const entrada of entradas) {
    const completa = join(ruta, entrada.name)
    total += entrada.isDirectory() ? tamanoRecursivo(completa) : statSync(completa).size
  }
  return total
}

/** Milisegundos como texto legible (una decimal: los tiempos de PG son de
 *  segundos, la precisión extra es ruido). */
function mili(milis) {
  return `${(milis / 1000).toFixed(1)} s`
}

/** Puerto TCP libre en 127.0.0.1 (mismo mecanismo del sidecar y los humos:
 *  enlaza al 0, anota el puerto y suelta — carrera mínima aceptada). */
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

/** ¿Acepta 127.0.0.1:puerto conexiones TCP? (una conexión, abandonada al
 *  conectarse: el handshake aceptado es EL criterio literal de la sección). */
function aceptaTcp(puerto) {
  return new Promise((resolver) => {
    const flujo = connect({ host: '127.0.0.1', port: puerto, timeout: 3000 })
    flujo.on('connect', () => { flujo.destroy(); resolver(true) })
    flujo.on('error', () => { flujo.destroy(); resolver(false) })
    flujo.on('timeout', () => { flujo.destroy(); resolver(false) })
  })
}

// ---------- materialización del pin (idempotente, patrón vendor) --------------

/** Lee la marca de materialización si existe (null si no). */
function leerMarca(dir) {
  try {
    return JSON.parse(readFileSync(join(dir, MARCA_BINARIOS), 'utf8'))
  } catch {
    return null
  }
}

/** Descarga el jar pineado a un temporal con verificación de tamaño y SHA-256.
 *  Maven Central es público: sin credencial alguna (directriz 2).
 *
 *  PC-F-F.1: la variable CONSTRUHUB_PG_JAR_URL permite servir el MISMO jar
 *  desde un espejo (p. ej. el de Aliyun, cuando repo1 limita por IP — la
 *  trampa conocida del entorno del agente). La verificación NO cede: el
 *  contenido tiene que ser el del pin byte a byte, venga de donde venga. */
async function descargarPin() {
  const url = process.env.CONSTRUHUB_PG_JAR_URL || PIN.url
  const temporal = join(tmpdir(), `pg-embebido-${process.pid}-${Date.now()}.jar`)
  console.log(`— descargando el artefacto pineado (${PIN.version}, ${PIN.tamano_bytes.toLocaleString('es')} bytes) —`)
  const respuesta = await fetch(url, { signal: AbortSignal.timeout(180_000) })
  if (!respuesta.ok) fallar(`la descarga falló: HTTP ${respuesta.status}`)
  const bytes = Buffer.from(await respuesta.arrayBuffer())
  writeFileSync(temporal, bytes)
  // Las DOS identidades del artefacto, verificadas contra el pin: el tamaño
  // exacto (detección temprana de una CDN que sirva otra cosa) y el SHA-256
  // completo (la garantía «byte a byte» — el mismo criterio del vendor).
  if (bytes.length !== PIN.tamano_bytes) {
    rmSync(temporal, { force: true })
    fallar(`el tamaño descargado (${bytes.length}) ≠ el del pin (${PIN.tamano_bytes})`)
  }
  const digest = createHash('sha256').update(bytes).digest('hex')
  if (digest !== PIN.sha256) {
    rmSync(temporal, { force: true })
    fallar(`el SHA-256 descargado (${digest.slice(0, 16)}…) ≠ el del pin`)
  }
  console.log('  · SHA-256 del artefacto == el del pin')
  return { temporal, bytes: bytes.length }
}

/** Desempaca el jar (que es un ZIP) en una carpeta usando las herramientas
 *  del sistema, con repliegue: `tar` (bsdtar nativo de Windows 10+ lee ZIP),
 *  7-Zip (presente en los runners) y `unzip` (Linux del agente). */
function desempacarJar(jar, destino) {
  const intentos = [
    ['tar', ['-xf', jar, '-C', destino]],
    [join('C:', 'Program Files', '7-Zip', '7z.exe'), ['x', '-y', `-o${destino}`, jar]],
    ['7z', ['x', '-y', `-o${destino}`, jar]],
    ['unzip', ['-o', jar, '-d', destino]],
  ]
  for (const [programa, argumentos] of intentos) {
    if (correr(programa, argumentos).status === 0) return
  }
  fallar('no se pudo desempacar el jar (se probó tar, 7z y unzip) — ¿está alguna de las herramientas en PATH?')
}

/** Desempaca el txz (tar+xz) en la raíz de binarios, mismo repliegue:
 *  `tar -xJf` (GNU tar con xz en Linux, bsdtar en Windows) o 7-Zip en dos
 *  pasos (xz → .tar → árbol). */
function desempacarTxz(txz, destino) {
  if (correr('tar', ['-xJf', txz, '-C', destino]).status === 0) return
  // Repliegue 7-Zip (dos pasos: el .txz es xz de un .tar): descomprimir junto
  // al txz y desempacar ese .tar en el destino.
  const siete = existsSync(join('C:', 'Program Files', '7-Zip', '7z.exe'))
    ? join('C:', 'Program Files', '7-Zip', '7z.exe') : '7z'
  const tarIntermedio = join(dirname(txz), 'postgres-windows-x86_64.tar')
  if (correr(siete, ['x', '-y', `-o${dirname(txz)}`, txz]).status === 0
    && correr(siete, ['x', '-y', `-o${destino}`, tarIntermedio]).status === 0) {
    return
  }
  fallar('no se pudo desempacar el txz (se probó tar -xJf y 7z) — falta soporte xz en las herramientas del sistema')
}

/**
 * Materializa los binarios del pin en la carpeta de binarios (la RAÍZ del
 * árbol zonky). Devuelve { descargado, externo, dir }: `descargado` dice si
 * hubo red de por medio (la idempotencia de la CI lo exige false en la
 * segunda corrida); `externo` marca el modo desarrollo (PG de Linux del
 * entorno en la carpeta, sin marca del pin — no se toca ni se descarga
 * nada); `dir` es la raíz materializada.
 */
async function materializar({ soloVerificar = false } = {}) {
  const dir = rutaBinarios()
  const zona = esArbolZonky(dir)
  const pgCtlPlano = bin(dir, 'pg_ctl')
  const marca = leerMarca(dir)

  // Caso A: árbol zonky ya materializado EN el pin actual — nada que hacer
  // (idempotencia, igual que vendor.mjs con su clon en el SHA).
  if (zona && marca && marca.sha256 === PIN.sha256 && marca.version === PIN.version) {
    console.log('— binarios del PG embebido ya materializados en el pin —')
    return { descargado: false, externo: false, dir }
  }
  // Caso B: PG plano sin marca (modo desarrollo: p. ej. --binarios al PG de
  // Linux del entorno). Se respeta tal cual: ni descarga encima ni borras
  // nada ajeno — el mismo proteccionismo del vendor con el original.
  if (!zona && pgCtlPlano) {
    console.log(`— binarios de PostgreSQL externos en ${dir}: no se materializa nada (modo desarrollo) —`)
    return { descargado: false, externo: true, dir }
  }
  // Caso C: árbol zonky con marca de OTRO pin (ventana deliberada, PC-F-G.4) o
  // a medio materializar sin marca (una corrida muerta entre desempaque y
  // marca): la carpeta es regenerable por diseño → re-materializar, igual
  // que el vendor re-sincroniza su clon.
  if (zona && soloVerificar) {
    fallar('los binarios materializados NO están en el pin actual (se pidió solo veredicto)')
  }
  if (zona) {
    console.log('— árbol zonky fuera del pin (o incompleto): re-materializando al pin actual —')
    rmSync(dir, { recursive: true, force: true })
  }
  if (soloVerificar) fallar('los binarios del PG embebido no están materializados (se pidió solo veredicto)')

  // Caso D: descargar, verificar y desempacar el pin completo.
  mkdirSync(dir, { recursive: true })
  const { temporal, bytes } = await descargarPin()
  const desempaque = join(tmpdir(), `pg-embebido-jar-${process.pid}-${Date.now()}`)
  mkdirSync(desempaque, { recursive: true })
  desempacarJar(temporal, desempaque)
  rmSync(temporal, { force: true })
  const txz = join(desempaque, 'postgres-windows-x86_64.txz')
  if (!existsSync(txz)) fallar('el jar pineado no trae postgres-windows-x86_64.txz — ¿cambió el paquete?')
  desempacarTxz(txz, dir)
  rmSync(desempaque, { recursive: true, force: true })

  // El trío del flujo de la sección, verificado en el árbol real: si el
  // paquete no trae initdb/pg_ctl/postgres, la materialización no sirve.
  const ejecutables = carpetaEjecutables(dir)
  for (const nombre of ['initdb', 'pg_ctl', 'postgres']) {
    if (!bin(ejecutables, nombre)) fallar(`el artefacto pineado no trae ${nombre}(.exe) en ${ejecutables}`)
  }
  // La marca que atestigua QUÉ pin vive materializado (la lee la próxima
  // corrida para la idempotencia y la CI para el veredicto).
  writeFileSync(join(dir, MARCA_BINARIOS), JSON.stringify({
    artefacto: PIN.artefacto,
    version: PIN.version,
    sha256: PIN.sha256,
    tamano_descarga: bytes,
    fecha: new Date().toISOString().slice(0, 10),
  }, null, 2))
  console.log(`— binarios materializados: initdb · pg_ctl · postgres (${PIN.version}) —`)
  return { descargado: true, externo: false, dir, bytes }
}

// ---------- ciclo de vida del clúster ------------------------------------------

/** ¿Qué hay en la carpeta de datos? falta | vacio | nuestro | ajeno. */
function estadoDatos(datos) {
  if (!existsSync(datos)) return 'falta'
  let entradas
  try { entradas = readdirSync(datos) } catch { return 'falta' }
  if (entradas.length === 0) return 'vacio'
  // La marca construchub-pg.json la escribe este script tras el initdb: su
  // presencia dice que el clúster es NUESTRO (se puede re-arrancar o borrar en
  // frío). Sin ella y con contenido, la carpeta es de un clúster ajeno y no se
  // toca — igual de protector que el vendor con el original (ADR-0004 §2).
  return entradas.includes(MARCA_DATOS) ? 'nuestro' : 'ajeno'
}

/** initdb del clúster local: confianza en 127.0.0.1 (sin contraseña — la URL
 *  de la puerta del motor va sin credencial), UTF8 y el usuario de la suite.
 *  Devuelve los milisegundos del init en frío. */
function inicializar(ejecutables, datos) {
  const t0 = performance.now()
  const resultado = correr(bin(ejecutables, 'initdb'), [
    '-D', datos, '-U', USUARIO, '--auth=trust', '-E', 'UTF8',
  ], true)
  const milis = performance.now() - t0
  if (resultado.status !== 0) {
    fallar(`initdb falló:\n${resultado.stderr || resultado.stdout || '(sin salida)'}`)
  }
  // Marca de propiedad: dice que ESTE clúster lo creó el pegamento del repo.
  writeFileSync(join(datos, MARCA_DATOS), JSON.stringify({
    creado: new Date().toISOString().slice(0, 10),
    pin_pg: PIN.version,
    usuario: USUARIO,
  }, null, 2))
  return milis
}

/** Levanta el servidor con pg_ctl: puerto dinámico, escucha SOLO en
 *  127.0.0.1, registro del servidor al archivo `-l` y espera activa (-w).
 *  Devuelve { puerto, milis }: los milis de la levantada (el «arranque en
 *  frío» de la medición). */
async function levantar(ejecutables, datos) {
  const puerto = await puertoLibre()
  // En Windows no existen los sockets unix (PG los ignora); en Linux van
  // DENTRO de la carpeta del clúster — el patrón del efímero de las pruebas.
  const opciones = process.platform === 'win32'
    ? `-p ${puerto} -c listen_addresses=127.0.0.1`
    : `-p ${puerto} -c listen_addresses=127.0.0.1 -c unix_socket_directories=${datos}`
  const registro = join(datos, 'registros.log')
  const t0 = performance.now()
  const resultado = correr(bin(ejecutables, 'pg_ctl'), [
    '-D', datos, '-l', registro, '-o', opciones, '-w', '-t', '60', 'start',
  ])
  const milis = performance.now() - t0
  if (resultado.status !== 0) {
    // El registro del servidor (-l) es el diagnóstico del fallo de arranque
    // — trampa del demonio: no hay tubería que leer, hay archivo.
    let bitacora = ''
    try { bitacora = readFileSync(registro, 'utf8') } catch { /* sin registro aún */ }
    fallar(`pg_ctl start falló (${resultado.status}): ${bitacora || '(sin registro)'}`)
  }
  return { puerto, milis }
}

/** Para el servidor con pg_ctl (modo fast: sessions abajo + checkpoint limpio;
 *  el residente del escritorio NO se mata en immediate como el efímero de
 *  pruebas — los datos del usuario viven aquí). Devuelve los milis. */
function detener(ejecutables, datos) {
  const t0 = performance.now()
  const resultado = correr(bin(ejecutables, 'pg_ctl'), ['-D', datos, '-m', 'fast', '-w', '-t', '60', 'stop'])
  const milis = performance.now() - t0
  if (resultado.status !== 0) {
    fallar(`pg_ctl stop falló (${resultado.status}) — revisar ${join(datos, 'registros.log')}`)
  }
  return milis
}

/** Veredicto de PG sobre el puerto: pg_isready si el paquete lo trae (el
 *  sondeo canónico de «acepta conexiones»), sonda TCP propia como respaldo
 *  universal. La sonda TCP ES el criterio literal; pg_isready lo corrobora
 *  desde el protocolo del servidor. */
async function acepta(ejecutables, puerto) {
  const isready = bin(ejecutables, 'pg_isready')
  if (isready) {
    const sonda = correr(isready, ['-h', '127.0.0.1', '-p', String(puerto), '-t', '5'], true)
    return { tcp: await aceptaTcp(puerto), isready: sonda.status === 0 }
  }
  return { tcp: await aceptaTcp(puerto), isready: null }
}

// ---------- modos --------------------------------------------------------------

/** Modo arranque: materializa (idempotente), inicializa si falta y levanta.
 *  Imprime la URL por stdout — LA MISMA PUERTA de la guarda de PG del motor. */
async function modoArrancar() {
  const { dir: raiz } = await materializar()
  const ejecutables = carpetaEjecutables(raiz)
  const datos = rutaDatos()
  const estado = estadoDatos(datos)
  if (estado === 'ajeno') {
    fallar(`la carpeta de datos ${datos} ya tiene contenido ajeno al pegamento — no se toca (mueve la carpeta o apunta --datos a otra ruta)`)
  }
  if (estado === 'falta' || estado === 'vacio') {
    mkdirSync(datos, { recursive: true })
    const milis = inicializar(ejecutables, datos)
    console.log(`· initdb en frío: ${mili(milis)}`)
  }
  // PC-F-F.1 — idempotencia del RESIDENTE: el clúster de un arranque
  // anterior puede seguir vivo (postgres.exe no muere con la app). El
  // postmaster.pid trae su puerto en la cuarta línea; si ese puerto acepta
  // TCP, EL clúster vive y se reporta tal cual — levantar otro encima
  // reventaría con «another server might be running» y la app no arranca.
  const residente = puertoDePostmaster(datos)
  if (residente !== null && (await aceptaTcp(residente))) {
    console.log(`— clúster ya corriendo (residente de un arranque anterior, puerto ${residente}) —`)
    console.log(`· URL de la puerta del motor: postgresql://${USUARIO}@127.0.0.1:${residente}/postgres`)
    return
  }
  const { puerto, milis } = await levantar(ejecutables, datos)
  const veredicto = await acepta(ejecutables, puerto)
  if (!veredicto.tcp) fallar(`el clúster no acepta conexiones en 127.0.0.1:${puerto} — ver ${join(datos, 'registros.log')}`)
  console.log(`— clúster arriba en ${mili(milis)} (sin servicios, sin permisos elevados) —`)
  console.log(`· URL de la puerta del motor: postgresql://${USUARIO}@127.0.0.1:${puerto}/postgres`)
}

/** El puerto que el postmaster vivo anotó en su pid (la 4ª línea del
 *  postmaster.pid), o null si no hay archivo legible — un pid de un clúster
 *  muerto no es error: aceptaTcp decidirá si vive de verdad. */
function puertoDePostmaster(datos) {
  try {
    const lineas = readFileSync(join(datos, 'postmaster.pid'), 'utf8').split('\n')
    const puerto = Number.parseInt(lineas[3], 10)
    return Number.isInteger(puerto) && puerto > 0 ? puerto : null
  } catch {
    return null
  }
}

/** Modo parada: pg_ctl stop limpio; si no hay servidor corriendo, se dice y
 *  termina bien (la meta «sin procesos vivos» ya se cumple). */
function modoParar() {
  const raiz = rutaBinarios()
  const ejecutables = carpetaEjecutables(raiz)
  const pgCtl = bin(ejecutables, 'pg_ctl')
  const datos = rutaDatos()
  if (estadoDatos(datos) === 'falta') {
    console.log('— no hay carpeta de datos: sin clúster que parar —')
    return
  }
  if (!pgCtl) fallar(`no hay binarios de pg_ctl en ${raiz} — correr primero: node scripts/pg-embebido.mjs`)
  const vigente = correr(pgCtl, ['-D', datos, 'status'])
  if (vigente.status !== 0) {
    console.log('— no hay servidor corriendo (pg_ctl status): nada que parar —')
    return
  }
  const milis = detener(ejecutables, datos)
  console.log(`— servidor abajo en ${mili(milis)} (pg_ctl stop -m fast, sin servicios) —`)
}

/** Modo prueba de aceptación — EL CRITERIO de PC-F-B.3, el que corre la CI en
 *  windows-latest: materialización reproducible + idempotencia, initdb en frío
 *  medido, PG aceptando conexiones TCP, parada limpia sin huérfanos, arranque
 *  en caliente medido y tamaños publicados (descarga + disco). */
async function modoPrueba() {
  const mediciones = []

  // 1-2. MATERIALIZACIÓN + idempotencia: la segunda corrida no toca la red.
  console.log('— materialización del pin —')
  const primera = await materializar()
  const segunda = await materializar()
  if (primera.descargado && segunda.descargado) {
    fallar('la segunda materialización volvió a descargar: la idempotencia está rota')
  }
  if (segunda.externo) {
    console.log('· binarios externos (desarrollo): la idempotencia de descarga se omite')
  } else {
    console.log('✓ idempotencia: la segunda corrida no descarga nada')
  }
  const ejecutables = carpetaEjecutables(primera.dir)

  // 3. FRÍO: initdb en una carpeta limpia y primera levantada.
  console.log('— arranque en frío (initdb + primera levantada) —')
  const datos = rutaDatos()
  const estado = estadoDatos(datos)
  if (estado === 'ajeno') {
    fallar(`la carpeta de datos ${datos} tiene contenido ajeno — apunta --datos a una ruta desechable para la prueba`)
  }
  if (estado === 'nuestro') {
    // Clúster propio de una corrida anterior: la prueba es EN FRÍO, se
    // re-crea (solo se borra lo marcado como nuestro — jamás lo ajeno).
    rmSync(datos, { recursive: true, force: true })
    console.log('· clúster propio anterior removido para el arranque en frío')
  }
  mkdirSync(datos, { recursive: true })
  const tInitdb = inicializar(ejecutables, datos)
  mediciones.push(['initdb en frío', mili(tInitdb)])
  console.log(`✓ initdb en frío: ${mili(tInitdb)}`)
  const fria = await levantar(ejecutables, datos)
  mediciones.push(['primera levantada (frío)', mili(fria.milis)])
  console.log(`✓ servidor arriba en ${mili(fria.milis)}`)

  // 4. EL CRITERIO: «PG local acepta conexiones TCP» — cinco conexiones
  //    consecutivas (la guarda del motor reintenta igual) + pg_isready.
  const puerto = fria.puerto
  let aceptadas = 0
  for (let i = 0; i < 5; i++) {
    if (await aceptaTcp(puerto)) aceptadas++
  }
  const veredicto = await acepta(ejecutables, puerto)
  if (aceptadas < 5 || !veredicto.tcp) {
    fallar(`PG no aceptó las 5 conexiones TCP (${aceptadas}/5) — ver ${join(datos, 'registros.log')}`)
  }
  console.log(`✓ PG local acepta conexiones TCP: 5/5 conexiones a 127.0.0.1:${puerto}`)
  if (veredicto.isready === true) console.log('✓ pg_isready corrobora: aceptando conexiones')
  else if (veredicto.isready === false) fallar('pg_isready no ve el servidor aceptando conexiones')
  else console.log('· pg_isready no viene en la línea de binarios: la sonda TCP basta')
  console.log(`· URL de la puerta del motor: postgresql://${USUARIO}@127.0.0.1:${puerto}/postgres`)

  // 5. PARADA LIMPIA: pg_ctl stop -m fast, puerto muerto, sin huérfanos.
  console.log('— parada limpia (pg_ctl stop -m fast) —')
  const tParada = detener(ejecutables, datos)
  mediciones.push(['parada limpia', mili(tParada)])
  if (await aceptaTcp(puerto)) fallar('el puerto sigue aceptando conexiones tras la parada — servidor huérfano')
  console.log(`✓ servidor abajo en ${mili(tParada)}: el puerto ya no acepta (sin huérfanos)`)
  const estatus = correr(bin(ejecutables, 'pg_ctl'), ['-D', datos, 'status'])
  if (estatus.status === 0) fallar('pg_ctl status sigue reportando el servidor arriba tras la parada')
  console.log('✓ pg_ctl status: ningún servidor corriendo')

  // 6. ARRANQUE EN CALIENTE: el ciclo del día a día del escritorio (el clúster
  //    ya existe: sin initdb) — la medición de contraste con el frío.
  console.log('— arranque en caliente (el ciclo del día a día) —')
  const caliente = await levantar(ejecutables, datos)
  mediciones.push(['arranque en caliente', mili(caliente.milis)])
  if (!(await acepta(ejecutables, caliente.puerto)).tcp) {
    fallar('el arranque en caliente no acepta conexiones TCP')
  }
  console.log(`✓ servidor arriba en ${mili(caliente.milis)} y aceptando TCP`)
  const tParada2 = detener(ejecutables, datos)
  mediciones.push(['parada (caliente, cierre)', mili(tParada2)])

  // 7. MEDICIÓN DE TAMAÑO: en disco real (re-constatación de la del espique).
  const enDisco = tamanoRecursivo(primera.dir)
  mediciones.push(['tamaño en disco', `${(enDisco / 1048576).toFixed(1)} MiB`])
  if (primera.bytes) mediciones.push(['descarga del pin', `${(primera.bytes / 1048576).toFixed(1)} MiB`])

  // 8. RESUMEN: la «medición de tamaño y arranque en frío documentada».
  console.log('\n— medición de PC-F-B.3 (la bitácora copia esta tabla) —')
  for (const [que, valor] of mediciones) console.log(`  · ${que}: ${valor}`)
  console.log(`  · línea de binarios: ${PIN.artefacto} ${PIN.version} (Maven Central, SHA-256 verificado)`)
  console.log('— criterio PC-F-B.3: PG local acepta conexiones TCP; tamaño y arranque en frío medidos —')
}

// ---------- despacho ----------------------------------------------------------

// La prueba es el modo más completo y manda sobre los demás; el modo por
// omisión materializa (como vendor.mjs), con --verificar de solo-veredicto.
if (PRUEBA) {
  await modoPrueba()
} else if (ARRANCAR) {
  await modoArrancar()
} else if (PARAR) {
  modoParar()
} else {
  const { externo } = await materializar({ soloVerificar: SOLO_VERIFICAR })
  if (!SOLO_VERIFICAR && !externo) console.log('— materialización lista: la marca atestigua el pin —')
}
