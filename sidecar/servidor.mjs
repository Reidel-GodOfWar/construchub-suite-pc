// =============================================================================
// SERVIDOR DEL ARTEFACTO — proceso hijo con puerto dinámico (PC-F-B.4)
// =============================================================================
// QUÉ HACE: arranca el servidor Next.js standalone del artefacto como proceso
// hijo (node server.js) con el entorno que el runtime local exige:
//
//   - PORT: puerto TCP libre elegido al vuelo (puerto dinámico de la sección)
//     o uno fijo si quien corre lo pide (--puerto, para depurar con calma).
//   - HOSTNAME: SIEMPRE 127.0.0.1 — la app de escritorio no expone nada a la
//     red (ADR-0002: runtime local fiel; la WebView de Tauri hablará con esta
//     interfaz y con ninguna otra).
//   - DATABASE_URL local + secretos de sesión + BETTER_AUTH_URL coherente
//     con el puerto elegido (el entorno lo arma sidecar.mjs, el orquestador).
//
// La salida del hijo se reemite con prefijo «servidor>»: el flujo de consola
// del sidecar queda UNO y legible — el diagnóstico de un arranque fallido es
// el propio registro del servidor, sin buscarlo en otra parte.
//
// POR QUÉ: PC-F-C.2 orquestará el ciclo de vida desde Rust (PG → migraciones
// → servidor → webview). Este módulo define el lado Node de ese contrato:
// arrancar con entorno explícito, observar si el hijo vive, cuánto tardó en
// salir y apagarlo limpio (SIGTERM → espera corta → SIGKILL). Rust no tendrá
// que saber NADA de Next.js: solo levantar y tumbar este proceso.
//
// CONVENCIONES DE LA SUITE que respeta:
//   - ADR-0002: mismo servidor, misma lógica — el spawn es tal cual el
//     comando_arranque del MANIFEST del artefacto (node …/server.js).
//   - Directriz 2: el entorno del hijo se pasa POR OBJETO; los secretos nunca
//     tocan la línea de comandos (donde serían visibles en ps para todo usuario).
// =============================================================================
import { spawn } from 'node:child_process'
import { createServer } from 'node:net'

/**
 * Pide al SO un puerto TCP libre (enlaza al 0, anota el puerto y suelta).
 * Carrera mínima aceptable: el hueco entre soltar y que el hijo escuche es de
 * milisegundos y en 127.0.0.1 de una máquina de escritorio. Es el mismo
 * mecanismo del humo de B.2 — probado en CI y en local.
 *
 * @returns {Promise<number>} Puerto libre en 127.0.0.1.
 */
export function puertoLibre() {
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
 * Arranca el proceso del servidor del artefacto.
 *
 * @param {object} opciones
 * @param {string} opciones.servidorJs   Ruta absoluta del server.js del artefacto.
 * @param {number} opciones.puerto       Puerto donde debe escuchar (dinámico o fijo).
 * @param {Record<string, string>} opciones.entorno Entorno COMPLETO del hijo:
 *   PORT, HOSTNAME, DATABASE_URL, secretos de sesión y BETTER_AUTH_URL.
 * @param {(linea: string) => void} [opciones.alLog] Receptor de las líneas de
 *   salida del hijo (stdout y stderr, ya reemitidas con prefijo).
 * @returns {{proceso: import('node:child_process').ChildProcess, puerto: number,
 *   estaVivo: () => boolean, codigoSalida: () => (number|null),
 *   detener: () => Promise<void>}} Manejable del proceso hijo.
 */
export function arrancarServidor({ servidorJs, puerto, entorno, alLog = () => {} }) {
  const proceso = spawn(process.execPath, [servidorJs], {
    env: entorno,
    // Sin stdio heredado: el flujo del sidecar es UNO — reemitir con prefijo.
    stdio: ['ignore', 'pipe', 'pipe'],
  })

  let salida = null // código de salida observado (null mientras vive)
  proceso.on('exit', (codigo, senal) => {
    salida = codigo ?? (senal ? 128 + 1 : 1) // muerto por señal: convención shell
    alLog(`servidor> proceso terminado (código ${codigo}${senal ? `, señal ${senal}` : ''})`)
  })

  // Reemisión con prefijo: los búferes llegan por trozos, no por líneas — se
  // divide y se emite línea a línea para que el prefijo quede alineado.
  const reemitir = (flujo) => {
    let resto = ''
    flujo.setEncoding('utf8')
    flujo.on('data', (trozo) => {
      resto += trozo
      const lineas = resto.split('\n')
      resto = lineas.pop() ?? ''
      for (const linea of lineas) if (linea.trim() !== '') alLog(`servidor> ${linea}`)
    })
    flujo.on('end', () => {
      if (resto.trim() !== '') alLog(`servidor> ${resto}`)
    })
  }
  reemitir(proceso.stdout)
  reemitir(proceso.stderr)

  const estaVivo = () => proceso.exitCode === null && salida === null
  const codigoSalida = () => salida

  /** Apagado limpio: SIGTERM → esperar hasta 5 s → SIGKILL (el humo de B.2 usa el mismo ritmo). */
  const detener = async () => {
    if (!estaVivo()) return
    proceso.kill('SIGTERM')
    const limite = Date.now() + 5_000
    while (estaVivo() && Date.now() < limite) {
      await new Promise((r) => setTimeout(r, 200))
    }
    if (estaVivo()) proceso.kill('SIGKILL')
  }

  return { proceso, puerto, estaVivo, codigoSalida, detener }
}
