// =============================================================================
// ARTEFACTO STANDALONE — localización y validación (PC-F-B.4)
// =============================================================================
// QUÉ HACE: encuentra el artefacto standalone del shell que el sidecar debe
// arrancar y valida su forma ANTES de intentar nada:
//
//   1. Ruta explícita (opción --artefacto del CLI o parámetro de la API).
//   2. Variable CONSTRUHUB_ARTEFACTO del entorno.
//   3. Por defecto: dist/plataforma-standalone-<sha12> del pin ACTUAL de
//      suite.pin.json — el artefacto versionado que produce scripts/build.mjs
//      (trazabilidad ADR-0004: el pin manda, el artefacto lo sigue).
//
// Valida que existan el MANIFEST.json del artefacto y el punto de entrada
// server.js en el layout de monorepo pnpm (lección de la bitácora sesión 3:
// standalone/apps/plataforma/server.js, NO standalone/server.js).
//
// POR QUÉ: el sidecar es producto, no un guion de una vez — su entrada debe
// fallar temprano y en español cuando el artefacto no está («corre primero
// build.mjs») o cuando su forma no es la esperada, en vez de reventar a mitad
// del arranque con un error críptico del runtime.
//
// CONVENCIONES DE LA SUITE que respeta:
//   - ADR-0004: el SHA del pin de suite.pin.json es la ÚNICA referencia del
//     original; el nombre del artefacto por defecto se deriva de él.
//   - Directriz 1 (AGENTS.md): comentarios en español, explícitos.
// =============================================================================
import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

/** Ruta relativa del server.js dentro del artefacto (layout de monorepo pnpm). */
const RUTA_SERVIDOR = join('standalone', 'apps', 'plataforma', 'server.js')

/**
 * Localiza y valida el artefacto standalone.
 *
 * @param {object} opciones
 * @param {string} opciones.raiz        Raíz del repo (donde viven suite.pin.json y dist/).
 * @param {string|null} opciones.explicito Ruta explícita del artefacto o null.
 * @returns {{ruta: string, servidor: string, manifest: object}}
 *   ruta: carpeta del artefacto · servidor: server.js absoluto · manifest: el
 *   MANIFEST.json ya parseado (el sidecar puede asentarlo en su reporte).
 * @throws {Error} Con mensaje en español si el artefacto falta o está malformado.
 */
export function localizarArtefacto({ raiz, explicito = null }) {
  let ruta
  if (explicito) {
    // Ruta explícita: la que pidió quien corre (pruebas contra un artefacto
    // concreto, o una instalación que apunta a otra carpeta).
    ruta = explicito
  } else if (process.env.CONSTRUHUB_ARTEFACTO) {
    ruta = process.env.CONSTRUHUB_ARTEFACTO
  } else {
    // Por defecto: el artefacto del pin ACTUAL — mover el pin invalida la
    // referencia (la nueva corrida de build produce el nombre nuevo).
    let pin
    try {
      pin = JSON.parse(readFileSync(join(raiz, 'suite.pin.json'), 'utf8'))
    } catch {
      throw new Error(`no se pudo leer ${join(raiz, 'suite.pin.json')} — ¿estás en la raíz del repo?`)
    }
    ruta = join(raiz, 'dist', `plataforma-standalone-${pin.sha.slice(0, 12)}`)
  }

  // Validación de forma: el MANIFEST es la identidad del artefacto (SHA del
  // pin, versión del shell, overlays) y server.js el punto de entrada real.
  const manifestRuta = join(ruta, 'MANIFEST.json')
  if (!existsSync(manifestRuta)) {
    throw new Error(
      `no existe ${manifestRuta} — el artefacto no está construido o no es un artefacto de build.mjs. ` +
        'Correr primero: node scripts/build.mjs',
    )
  }
  let manifest
  try {
    manifest = JSON.parse(readFileSync(manifestRuta, 'utf8'))
  } catch {
    throw new Error(`${manifestRuta} no es JSON legible — artefacto corrupto; reconstruir con node scripts/build.mjs`)
  }
  const servidor = join(ruta, RUTA_SERVIDOR)
  if (!existsSync(servidor)) {
    throw new Error(
      `no existe el punto de entrada ${servidor} — el artefacto no tiene el layout de monorepo pnpm ` +
        '(lección bitácora sesión 3: standalone/apps/plataforma/server.js). Reconstruir: node scripts/build.mjs',
    )
  }
  return { ruta, servidor, manifest }
}
