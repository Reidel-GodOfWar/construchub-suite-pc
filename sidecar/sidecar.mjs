#!/usr/bin/env node
// =============================================================================
// SIDECAR NODE — orquestador del runtime local fiel (PC-F-B.4)
// =============================================================================
// QUÉ HACE: convierte el humo de B.2 en producto. Arranca el servidor
// standalone del shell (artefacto de build.mjs) contra una base PostgreSQL
// LOCAL, con:
//
//   - DATABASE_URL local obligatoria (opción --pg-url o variable DATABASE_URL).
//     La URL SIN «neon.tech» es exactamente la condición que hace que el
//     src/lib/db.ts del original seleccione el adaptador PrismaPg por TCP
//     (rama ya existente — ni una línea del original se toca, ADR-0004).
//   - Secretos de sesión generados al PRIMER arranque y persistidos en la
//     configuración local del usuario (%APPDATA% en Windows y equivalentes;
//     jamás en el repo — directriz 2). Arranques siguientes los reutilizan.
//   - Puerto dinámico (libre al vuelo) y guarda de salud con reintentos
//     sobre /gestion/api/health — la base que PC-F-C.2 orquestará desde Rust.
//
// CONTRATO DE SALIDA (lo que PC-F-C.2 consumirá desde Rust):
//   - Progreso humano: líneas «· …» y «servidor> …» (registro del hijo).
//   - UNA línea máquina al quedar listo:  SIDECAR_LISTO http://127.0.0.1:<puerto>
//     (grep-able: la cáscara Tauri espera esa línea y con esa URL abre la
//     WebView — nada más tiene que saber de Next.js).
//   - Apagado limpio (código 0) por TRES disparadores equivalentes:
//     SIGINT/SIGTERM (POSIX) · cierre de la tubería de stdin cuando stdin
//     viene PIPEADO (la señal de la cáscara Tauri en Windows, donde las
//     señales POSIX no existen — PC-F-C.2; y la red de seguridad contra un
//     padre muerto: el SO cierra la tubería y el sidecar se apaga solo).
//   - Códigos de salida: 0 apagado limpio · 1 fallo de arranque (con
//     diagnóstico en el registro) · 2 uso incorrecto del CLI.
//
// POR QUÉ un sidecar Node y no meterlo en Rust directo: el original corre
// sobre Node 26 (mismo motor del build); mantener el arranque en Node evita
// reimplementar en Rust el entorno que Next.js espera (ADR-0002: el runtime
// local es FIEL — mismo servidor, mismo proceso, mismo entorno). Rust solo
// orquesta este proceso (C.2): levantarlo, leer SIDECAR_LISTO y tumbarlo.
//
// CONVENCIONES DE LA SUITE que respeta:
//   - Directriz 2: secretos por entorno del proceso (nunca en argv), nada de
//     secretos en los logs (la URL de la base se imprime SIN contraseña).
//   - ADR-0002/0003: runtime local — una URL con «neon.tech» se RECHAZA: esa
//     URL seleccionaría el adaptador HTTP serverless (PrismaNeonHttp) y el
//     escritorio perdería su propiedad de funcionar sin red. La sincronización
//     con Neon llega por su propio camino (PC-F-E), no por el runtime.
//
// MODO DE USO:
//   node sidecar/sidecar.mjs --pg-url postgresql://usuario@127.0.0.1:5432/base
//   node sidecar/sidecar.mjs --pg-url … --puerto 43210 --config-dir /tmp/prueba
//   (la URL también puede venir en la variable DATABASE_URL)
// =============================================================================
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { directorioConfig, cargarSecretos } from './configuracion.mjs'
import { localizarArtefacto } from './artefacto.mjs'
import { arrancarServidor, puertoLibre } from './servidor.mjs'
import { esperarSalud } from './salud.mjs'

// ---------- utilidades --------------------------------------------------------

/** Raíz del repo (donde viven suite.pin.json, dist/ y sidecar/). */
const RAIZ = join(import.meta.dirname, '..')

/**
 * URL de la base PARA LOGS: idéntica a la original salvo que la contraseña,
 * de existir, se sustituye por «***» (directriz 2: los registros no guardan
 * secretos; el resto de la URL sí es útil para diagnosticar host/puerto/base).
 */
function urlParaLog(url) {
  try {
    const parsed = new URL(url)
    if (parsed.password) parsed.password = '***'
    return parsed.toString()
  } catch {
    return '(URL malformada)'
  }
}

/**
 * El nombre del TERRITORIO de una URL de base (PC-F-D.4): la pieza del
 * camino, saneada a la forma de archivo del almacén de adjuntos
 * (minúsculas/dígitos/guiones — la MISMA regla que semilla.mjs aplica a
 * semilla-<base>.json). Null si la URL no trae una base con esa forma:
 * el almacén de adjuntos no se activa y el artefacto corre en el modo
 * del pin (Cloudinary) — la decisión es del runtime, no del servidor.
 */
function territorioDeUrl(pgUrl) {
  try {
    const base = decodeURIComponent(new URL(pgUrl).pathname.replace(/^\//, ''))
    return /^[a-z0-9_-]{1,63}$/.test(base) ? base : null
  } catch {
    return null
  }
}

/** Analiza los argumentos del CLI. Devuelve {opciones, errores}. */
function analizarArgumentos(argv) {
  const opciones = {}
  const errores = []
  const banderas = new Set(['--ayuda'])
  const conValor = new Set(['--pg-url', '--artefacto', '--config-dir', '--puerto', '--intervalo-salud', '--tope-salud'])
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i]
    if (banderas.has(arg)) {
      opciones.ayuda = true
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

/** Texto de ayuda del CLI (en pantalla con --ayuda o ante uso incorrecto). */
function textoAyuda() {
  return [
    'Uso: node sidecar/sidecar.mjs --pg-url <URL-postgres-local> [opciones]',
    '',
    'Arranca el servidor standalone del shell (artefacto del pin) contra una',
    'base PostgreSQL LOCAL. Espera la línea SIDECAR_LISTO <url> para saber',
    'que la suite está sirviendo; SIGINT/SIGTERM la apagan limpio.',
    '',
    'Opciones:',
    '  --pg-url <url>          URL del PostgreSQL local (o variable DATABASE_URL)',
    '  --artefacto <ruta>      artefacto standalone (default: dist/…-<sha12> del pin)',
    '  --config-dir <ruta>     dir. de configuración (default: %APPDATA% y equivalentes)',
    '  --puerto <n>            puerto fijo (default: dinámico libre)',
    '  --intervalo-salud <ms>  intervalo del sondeo de salud (default 500)',
    '  --tope-salud <seg>      tope de espera de salud en segundos (default 60)',
    '  --ayuda                 esta ayuda',
    '',
    'Entorno reconocido: DATABASE_URL, CONSTRUHUB_ARTEFACTO, CONSTRUHUB_CONFIG_DIR.',
    'Apagado limpio: SIGINT/SIGTERM, o cierre de stdin cuando viene por tubería',
    '  (la señal de la cáscara Tauri en Windows — PC-F-C.2).',
    'Salida: 0 apagado limpio · 1 fallo de arranque · 2 uso incorrecto.',
  ].join('\n')
}

// ---------- API programática ---------------------------------------------------

/**
 * Arranca el runtime local completo y devuelve su manejable. Es la misma
 * función que usa el CLI — la usan la prueba de aceptación y, mañana, el
 * orquestador que PC-F-C.2 monte (el proceso del sidecar es el contrato
 * estable; esta función evita reimplementar la secuencia).
 *
 * @param {object} opciones
 * @param {string} opciones.pgUrl          URL del PostgreSQL local (obligatoria).
 * @param {string|null} [opciones.artefacto] Ruta explícita del artefacto o null.
 * @param {string|null} [opciones.configDir]  Dir. de configuración explícito o null.
 * @param {number|null} [opciones.puerto]     Puerto fijo o null (dinámico).
 * @param {(linea: string) => void} [opciones.alLog] Receptor del registro.
 * @param {(hijo: object) => void} [opciones.alArrancarHijo] Se invoca apenas el
 *   proceso hijo nace — el CLI lo usa para poder tumbarlo AUN SI la señal
 *   llega a mitad del arranque (sin huérfanos escuchando en un puerto).
 * @returns {Promise<{url: string, puerto: number, artefacto: string, manifest: object,
 *   configDir: string, detener: () => Promise<void>}>}
 */
export async function arrancarSidecar({
  pgUrl,
  artefacto = null,
  configDir = null,
  puerto = null,
  intervaloSaludMs = 500,
  topeSaludMs = 60_000,
  alLog = () => {},
  alArrancarHijo = () => {},
}) {
  if (!pgUrl || typeof pgUrl !== 'string') {
    throw new Error('falta la URL del PostgreSQL local (opción --pg-url o variable DATABASE_URL)')
  }
  // Guarda de runtime local (ADR-0002/0003): una URL de Neon seleccionaría el
  // adaptador HTTP serverless del original y el escritorio dejaría de ser
  // offline. Se rechaza AQUÍ, con mensaje claro, antes de arrancar nada.
  if (pgUrl.includes('neon.tech')) {
    throw new Error(
      'la URL apunta a Neon (neon.tech): el runtime del escritorio es LOCAL (ADR-0002) — ' +
        'usa la URL del PostgreSQL local; la sincronización con Neon llega por su propio camino (PC-F-E)',
    )
  }

  // 1. Artefacto del pin: forma validada antes de tocar procesos.
  const hallado = localizarArtefacto({ raiz: RAIZ, explicito: artefacto })
  alLog(`· artefacto: ${hallado.ruta} (shell ${hallado.manifest.plataforma_version ?? '?'} · pin ${hallado.manifest.pin?.sha?.slice(0, 12) ?? '?'})`)

  // 2. Secretos de sesión: primer arranque genera y persiste; siguientes reutilizan.
  const dirConfig = directorioConfig(configDir)
  const secretos = cargarSecretos(dirConfig)
  alLog(`· secretos de sesión: ${join(dirConfig, 'secretos.json')} (listos, jamás en el registro)`)

  // 3. Puerto dinámico (o fijo) y entorno completo del hijo. Los secretos van
  //    por el entorno del proceso — nunca por la línea de comandos.
  const puertoElegido = puerto ?? (await puertoLibre())
  const url = `http://127.0.0.1:${puertoElegido}`
  // El almacén local de adjuntos del TERRITORIO (PC-F-D.4): la carpeta de la
  // configuración del usuario, aislada por perfil como la base de datos
  // (ADR-0003 — el nombre del territorio sale de la MISMA URL que la base).
  // Sin esta variable, el overlay «adjuntos-locales» del artefacto delega en
  // Cloudinary tal cual el pin (el modo de la web de producción).
  const territorioAdjuntos = territorioDeUrl(pgUrl)
  const entorno = {
    ...process.env,
    PORT: String(puertoElegido),
    HOSTNAME: '127.0.0.1', // sin exposición de red: solo la WebView local habla con el servidor
    DATABASE_URL: pgUrl, // sin «neon.tech» → el original selecciona PrismaPg por TCP
    JWT_SECRET: secretos.jwt_secret,
    BETTER_AUTH_SECRET: secretos.better_auth_secret,
    BETTER_AUTH_URL: url, // coherente con el puerto de esta corrida
    CONSTRUHUB_ADJUNTOS_DIR: territorioAdjuntos
      ? join(dirConfig, 'adjuntos', territorioAdjuntos)
      : undefined, // URL sin base legible: sin almacén (el modo del pin)
  }
  // undefined JAMÁS viaja al hijo (spawn con undefined lo omite, pero la
  // forma explícita es la que no depende del runtime): se retira.
  if (!territorioAdjuntos) delete entorno.CONSTRUHUB_ADJUNTOS_DIR
  alLog(`· base local: ${urlParaLog(pgUrl)}`)
  alLog(`· arrancando el servidor del artefacto en ${url} …`)

  // 4. Proceso hijo + guarda de salud con reintentos (contrato de PC-F-C.2).
  const hijo = arrancarServidor({ servidorJs: hallado.servidor, puerto: puertoElegido, entorno, alLog })
  alArrancarHijo(hijo) // el CLI ya puede tumbarlo si la señal llega a mitad del arranque
  try {
    const { milisegundos } = await esperarSalud(url, {
      intervaloMs: intervaloSaludMs,
      topeMs: topeSaludMs,
      estaVivo: hijo.estaVivo,
    })
    alLog(`· salud: ok — 200 en ${(milisegundos / 1000).toFixed(1)} s`)
  } catch (fallo) {
    // Arranque fallido: tumbar al hijo (si aún vive) y reportar con su código.
    await hijo.detener()
    const codigo = hijo.codigoSalida()
    throw new Error(`${fallo.message}${codigo !== null ? ` (el servidor salió con código ${codigo})` : ''}`)
  }

  return {
    url,
    puerto: puertoElegido,
    artefacto: hallado.ruta,
    manifest: hallado.manifest,
    configDir: dirConfig,
    detener: hijo.detener,
  }
}

// ---------- CLI ----------------------------------------------------------------

// Al importarse como módulo (prueba de aceptación, orquestador futuro) el CLI
// no corre: solo cuando el proceso se lanza directo (entrada directa).
const esEntradaDirecta =
  process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)

if (esEntradaDirecta) {
  const { opciones, errores } = analizarArgumentos(process.argv.slice(2))

  if (opciones.ayuda) {
    console.log(textoAyuda())
    process.exit(0)
  }
  if (errores.length > 0) {
    console.error(`✗ uso incorrecto:\n  ${errores.join('\n  ')}\n\n${textoAyuda()}`)
    process.exit(2)
  }

  // Resolución de la URL de la base: opción > variable de entorno.
  const pgUrl = opciones['pg-url'] ?? process.env.DATABASE_URL ?? null

  let hijoActual = null // proceso vivo, AUN a mitad del arranque (sin huérfanos)
  let apagando = false

  /** Apagado limpio: una sola vez; SIGINT dos veces = fuerza bruta del usuario. */
  async function apagar(senal) {
    if (apagando) process.exit(0)
    apagando = true
    console.log(`— señal ${senal} recibida: apagando el runtime local —`)
    await hijoActual?.detener()
    console.log('✓ servidor detenido — sidecar fuera')
    process.exit(0)
  }
  process.on('SIGINT', () => void apagar('SIGINT'))
  process.on('SIGTERM', () => void apagar('SIGTERM'))

  // APAGADO POR CIERRE DE STDIN (extensión del contrato para PC-F-C.2):
  // QUÉ: si stdin llega por TUBERÍA (no TTY), se vigila su cierre — el EOF
  // dispara el MISMO apagado limpio que SIGINT/SIGTERM (código 0).
  // POR QUÉ: la cáscara Tauri (Rust) mantiene la punta de escritura de esta
  // tubería y las señales POSIX NO existen en Windows, el SO del producto:
  // cerrar la tubería ES la señal de apagado del escritorio. Es además la
  // red de seguridad contra padres muertos: si la cáscara revienta, el SO
  // cierra la tubería y este proceso se apaga solo — jamás queda un sidecar
  // huérfano escuchando en un puerto de la máquina del usuario.
  // CONVENCIÓN: el contrato sellado en B.4 (línea SIDECAR_LISTO + códigos
  // 0/1/2) no cambia — esta puerta solo añade un disparador de apagado. En
  // terminal (TTY) no se registra: el Ctrl+C del SIGINT sigue siendo la vía.
  if (!process.stdin.isTTY) {
    process.stdin.resume() // deja fluir la tubería: sin consumidor de datos, el único evento que importa es el EOF
    process.stdin.on('end', () => void apagar('cierre de stdin'))
    process.stdin.on('close', () => void apagar('cierre de stdin'))
  }

  try {
    const arranque = await arrancarSidecar({
      pgUrl,
      artefacto: opciones.artefacto ?? null,
      configDir: opciones['config-dir'] ?? null,
      puerto: opciones.puerto ? Number(opciones.puerto) : null,
      intervaloSaludMs: opciones['intervalo-salud'] ? Number(opciones['intervalo-salud']) : 500,
      topeSaludMs: opciones['tope-salud'] ? Number(opciones['tope-salud']) * 1000 : 60_000,
      alLog: (linea) => console.log(linea),
      alArrancarHijo: (hijo) => {
        hijoActual = hijo
      },
    })
    // La línea máquina del contrato (PC-F-C.2): una sola, grep-able, con la
    // URL definitiva. Todo lo demás del registro es humano.
    console.log(`SIDECAR_LISTO ${arranque.url}`)
  } catch (fallo) {
    console.error(`✗ el sidecar no pudo arrancar: ${fallo.message}`)
    process.exit(1)
  }
}
