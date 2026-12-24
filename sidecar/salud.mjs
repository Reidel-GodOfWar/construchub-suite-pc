// =============================================================================
// GUARDA DE SALUD — reintentos sobre /gestion/api/health (PC-F-B.4)
// =============================================================================
// QUÉ HACE: espera a que el servidor del artefacto responda 200 {ok:true} en
// /gestion/api/health, sondeando cada intervalo hasta un tope de segundos.
//
//   - fetch revienta (conexión rechazada) → el servidor todavía no escucha:
//     reintento normal (el Next.js standalone tarda unos segundos en levantar).
//   - 200 → la ruta pública de salud del shell respondió (hallazgo sesión 33
//     del original: no toca la base — es el indicador de «proceso vivo»).
//   - Otro estado → el proceso responde pero aún no está sano (estados
//     transitorios del arranque): se reintenta igual hasta el tope.
//
// POR QUÉ: la sección PC-F-B.4 pide «guardas de salud (reintentos sobre
// /gestion/api/health) — base de lo que PC-F-C.2 orquestará desde Rust». Este
// módulo ES esa base: el contrato (intervalo, tope, abortar si el proceso
// hijo murió) queda definido aquí una sola vez; la cáscara Tauri solo tendrá
// que replicar la espera o consumir este proceso padre.
//
// CONVENCIONES DE LA SUITE que respeta:
//   - Ruta de salud del shell: /gestion/api/health → {ok:true} (el mismo
//     sondeo del humo de B.2 — determinista, sin estado previo).
//   - Directriz 1: mensajes en español, explícitos, con diagnóstico útil.
// =============================================================================
import { setTimeout as dormir } from 'node:timers/promises'

/** Ruta pública de salud del shell (montada en /gestion — no toca la base). */
export const RUTA_SALUD = '/gestion/api/health'

/**
 * Sondea la ruta de salud hasta que responda 200 o se agote el tope.
 *
 * @param {string} base URL base, p. ej. http://127.0.0.1:41234 (sin barra final).
 * @param {object} opciones
 * @param {number} [opciones.intervaloMs]   Ms entre sondeos (default 500).
 * @param {number} [opciones.topeMs]        Presupuesto total en ms (default 60000).
 * @param {() => boolean} [opciones.estaVivo] ¿Vive aún el proceso hijo? Si
 *   devuelve false, se aborta DE INMEDIATO con el diagnóstico del hijo (no
 *   tiene sentido esperar 60 s a un proceso que ya murió).
 * @returns {Promise<{milisegundos: number, estado: number}>} Tiempo hasta la
 *   primera respuesta sana y el código de estado observado.
 * @throws {Error} En español si se agota el tope o el hijo murió esperando.
 */
export async function esperarSalud(base, { intervaloMs = 500, topeMs = 60_000, estaVivo = () => true } = {}) {
  const inicio = Date.now()
  let ultimoEstado = null
  while (Date.now() - inicio < topeMs) {
    // Abortar temprano si el proceso hijo ya murió: esperar al tope completo
    // solo aplastaría el diagnóstico real (la salida del servidor).
    if (!estaVivo()) {
      throw new Error('el servidor murió mientras se esperaba la ruta de salud — revisar el registro de arriba')
    }
    try {
      const respuesta = await fetch(`${base}${RUTA_SALUD}`, { redirect: 'manual' })
      ultimoEstado = respuesta.status
      if (respuesta.status === 200) {
        await respuesta.text() // drenar el cuerpo: la conexión se reusa limpio
        return { milisegundos: Date.now() - inicio, estado: respuesta.status }
      }
    } catch {
      // Conexión rechazada: el servidor aún no escucha en el puerto — el
      // reintento del siguiente ciclo es exactamente el caso previsto.
    }
    await dormir(intervaloMs)
  }
  throw new Error(
    `la ruta de salud ${RUTA_SALUD} no respondió 200 en ${Math.round(topeMs / 1000)}s` +
      (ultimoEstado !== null ? ` (último estado observado: ${ultimoEstado})` : ' (el puerto nunca respondió)'),
  )
}
