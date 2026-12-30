// ===================================================================
// LIB: Validación de URLs de anexos (server-side, v1.43.2) — versión
// del overlay «adjuntos-locales» (PC-F-D.4, construchub-suite-pc)
// ===================================================================
// Con la subida directa a Cloudinary, las rutas de expedientes
// registran el documento por JSON con la URL pública que devolvió el
// almacenamiento. Este helper garantiza que la URL recibida por JSON
// (cuando viene) sea del almacén que corresponde — evita que un
// cliente registre enlaces arbitrarios como «archivo».
//
// El overlay añade UNA forma aceptada: la URL RELATIVA del almacén
// local del escritorio (/gestion/api/adjuntos/archivo/<nombre>) —
// SOLO cuando el runtime pidió almacén local (CONSTRUHUB_ADJUNTOS_DIR,
// ver almacen-local.ts). La forma de Cloudinary se acepta SIEMPRE
// (también en el escritorio): un respaldo restaurado de producción
// trae URLs de la nube y su registro no puede romperse.
// ===================================================================

import { modoLocal, urlAnexoLocalValida } from './almacen-local'

/** ¿Es una URL de anexo aceptable? (vacía/null → válida: sin anexo) */
export function urlAnexoValida(url: string | null | undefined): boolean {
  if (!url) return true
  if (modoLocal() && urlAnexoLocalValida(url)) return true
  return /^https:\/\/res\.cloudinary\.com\/[A-Za-z0-9_-]+\/.+/.test(url)
}

/** Mensaje de error estándar cuando la URL no pasa la validación. */
export const ERROR_URL_ANEXO =
  'La URL del archivo no es válida (se esperaba un anexo del almacenamiento)'
