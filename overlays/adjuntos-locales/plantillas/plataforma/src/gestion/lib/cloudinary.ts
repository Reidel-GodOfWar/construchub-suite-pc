// ===================================================================
// LIB: Despachador de almacenamiento de adjuntos (overlay
// «adjuntos-locales» — PC-F-D.4, construchub-suite-pc)
// ===================================================================
// Este archivo SUSTITUYE al cloudinary.ts del pin durante el build del
// escritorio (el original se mueve, intacto, a cloudinary-remoto.ts):
// MISMAS funciones, MISMAS firmas, dos almacenes según el modo —
//
//   - MODO LOCAL (el runtime del escritorio exporta
//     CONSTRUHUB_ADJUNTOS_DIR): los adjuntos viven en la carpeta del
//     territorio en la configuración local del usuario (%APPDATA%) —
//     la suite funciona 100 % offline (ADR-0002) porque NINGÚN flujo
//     de adjuntos toca la red.
//   - MODO REMOTO (sin la variable — el despliegue web de producción):
//     delega ÍNTEGRO en el original (cloudinary-remoto.ts): el
//     comportamiento de la PWA no cambia en absoluto.
//
// POR QUÉ un despachador y no un reemplazo: las 10 rutas del original
// que suben o borran adjuntos importan de aquí — con las mismas
// firmas, ni una línea de esas rutas (ni de su lógica de negocio)
// cambia: es pegamento de almacenamiento, no un parche de lógica
// (regla 3 del contrato de overlays, ADR-0004 §3).
// ===================================================================

import {
  subirArchivoLocal,
  eliminarArchivoLocal,
  modoLocal,
} from './almacen-local'
import * as remoto from './cloudinary-remoto'

/** Firma del servidor para subida directa del cliente (contrato del pin). */
export async function generarFirmaUpload(params: {
  carpeta: string
  tipoArchivo: 'pdf' | 'imagen'
  nombrePublico?: string
}) {
  // En modo local la subida directa del cliente no pasa por Cloudinary:
  // la librería del cliente (subida-directa.ts, también overlaid)
  // detecta el modo y sube al endpoint local. Esta firma solo la pide
  // el flujo remoto — se delega tal cual.
  return remoto.generarFirmaUpload(params)
}

/** Sube un archivo: almacén local en el escritorio, Cloudinary en la web. */
export async function subirArchivoCloudinary(params: {
  buffer: Buffer
  nombre: string
  mimeType: string
  carpeta: string
}): Promise<{
  url: string
  publicId: string
  tamaño: number
  formato: string
}> {
  if (modoLocal()) return subirArchivoLocal(params)
  return remoto.subirArchivoCloudinary(params)
}

/** Elimina un archivo del almacén que corresponda. */
export async function eliminarArchivoCloudinary(publicId: string): Promise<void> {
  if (modoLocal()) return eliminarArchivoLocal(publicId)
  return remoto.eliminarArchivoCloudinary(publicId)
}

/** Construye una URL del almacén (contrato del pin, flujo remoto). */
export function construirUrl(params: {
  publicId: string
  formato?: string
  transformaciones?: string
}): string {
  return remoto.construirUrl(params)
}

/** URL firmada de un asset privado (contrato del pin, flujo remoto). */
export function generarUrlFirmada(publicId: string, expiraSegundos: number = 3600): string {
  return remoto.generarUrlFirmada(publicId, expiraSegundos)
}

/** ¿Asset authenticated? (contrato del pin — hoy siempre falso). */
export function esAssetAuthenticado(publicId: string): boolean {
  return remoto.esAssetAuthenticado(publicId)
}
