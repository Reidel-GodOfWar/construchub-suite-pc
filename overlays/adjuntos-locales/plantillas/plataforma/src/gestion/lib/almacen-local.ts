// ===================================================================
// LIB: Almacén local de adjuntos (overlay «adjuntos-locales» — PC-F-D.4)
// ===================================================================
// Adaptador LOCAL de adjuntos del escritorio: la base del territorio
// vive en la máquina del usuario (ADR-0002) y sus adjuntos también —
// el almacenamiento en la nube (Cloudinary) es un servicio externo que
// el escritorio NO puede exigir: con la red cortada, la subida de una
// foto de obra o el anexo de un expediente tiene que funcionar igual.
//
// MODO: activo SOLO cuando el runtime del escritorio exporta
// CONSTRUHUB_ADJUNTOS_DIR (el sidecar lo fija a la carpeta
// «adjuntos/<territorio>» de la configuración local del usuario —
// %APPDATA% en Windows, junto a perfiles.json y los secretos). Sin
// esa variable, este módulo no hace nada: el despliegue web (Vercel)
// ni lo ve ni lo usa — su comportamiento es exactamente el del pin.
//
// QUÉ EXPONE (lo consume el despachador cloudinary.ts del overlay):
//   - modoLocal()               ¿el runtime pidió almacén local?
//   - subirArchivoLocal(...)    guarda el archivo en disco y devuelve
//                               la MISMA forma que Cloudinary (url,
//                               publicId, tamaño, formato) — la URL es
//                               una RUTA del propio servidor local
//                               (/gestion/api/adjuntos/archivo/…), que
//                               la WebView resuelve contra su origen
//                               (127.0.0.1:<puerto dinámico>): sobrevive
//                               a los reinicios (nada de puertos en la
//                               URL guardada en la base).
//   - eliminarArchivoLocal(...) borra el archivo si es un adjunto
//                               local; los publicId de Cloudinary (datos
//                               restaurados de producción) no tocan nada.
//   - NOMBRE_SEGURE_REGEX       la forma canónica del nombre de archivo
//                               (la valida también la ruta de servicio:
//                               nada de «..», separadores ni espacios —
//                               un nombre hostil jamás escapa de la
//                               carpeta del territorio).
//   - urlAnexoLocalValida(...)  la forma de URL que este adaptador
//                               produce (la acepta validar-url-anexo
//                               en modo local).
//
// POR QUÉ el nombre de archivo es <hex>.<ext> y no el original: el
// nombre original viaja en la base (columna «nombre») y nunca toca el
// sistema de archivos — un nombre hostil (../.., espacios, Unicode)
// no puede viajar por la URL ni por el disco. La extensión se conserva
// (saneada) porque decide el Content-Type al servir.
// ===================================================================

import { mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { randomBytes } from 'node:crypto'

/** ¿El runtime del escritorio pidió almacén local? (variable del sidecar). */
export function modoLocal(): boolean {
  return Boolean(process.env.CONSTRUHUB_ADJUNTOS_DIR)
}

/** La carpeta del territorio donde viven los adjuntos (modo local). */
function carpetaAdjuntos(): string {
  const dir = process.env.CONSTRUHUB_ADJUNTOS_DIR
  if (!dir) throw new Error('El almacén local de adjuntos no está configurado')
  return dir
}

/**
 * La forma canónica del nombre de archivo del almacén local:
 * 32 hex + punto + extensión corta. Es la MISMA forma que valida la
 * ruta de servicio (archivo/[nombre]) — cualquier otra cosa es un
 * nombre que este módulo jamás produjo y no se sirve.
 */
export const NOMBRE_SEGURO_REGEX = /^[0-9a-f]{32}\.[a-z0-9]{1,8}$/

/** ¿La URL es una de las que produce este adaptador? */
export function urlAnexoLocalValida(url: string): boolean {
  // Ruta relativa del propio servidor local — la WebView la resuelve
  // contra su origen. La parte final es un nombre de archivo seguro.
  const prefijo = '/gestion/api/adjuntos/archivo/'
  if (!url.startsWith(prefijo)) return false
  return NOMBRE_SEGURO_REGEX.test(url.slice(prefijo.length))
}

/** Extensiones → Content-Type al servir (el resto: octet-stream). */
const MIME_POR_EXT: Record<string, string> = {
  jpg: 'image/jpeg',
  jpeg: 'image/jpeg',
  png: 'image/png',
  webp: 'image/webp',
  gif: 'image/gif',
  pdf: 'application/pdf',
}

/** El Content-Type de un archivo del almacén (por su extensión). */
export function mimeDeNombre(nombre: string): string {
  const ext = nombre.split('.').pop() ?? ''
  return MIME_POR_EXT[ext] ?? 'application/octet-stream'
}

/** ¿Es público el archivo, o sea: su nombre tiene la forma del almacén? */
export function esNombreSeguro(nombre: string): boolean {
  return NOMBRE_SEGURO_REGEX.test(nombre)
}

/**
 * Guarda un archivo en el almacén del territorio y devuelve la MISMA
 * forma que subirArchivoCloudinary: el contrato que las 10 rutas del
 * original consumen — ni una línea de esas rutas cambia.
 */
export async function subirArchivoLocal(params: {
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
  const dir = carpetaAdjuntos()
  // La carpeta del territorio nace aquí (mkdir recursivo): el sidecar
  // no la crea, la crea el primer adjunto que llega.
  mkdirSync(dir, { recursive: true })

  // Nombre de archivo: 32 hex aleatorios + la extensión saneada del
  // original (minúsculas, alfanumérica, tope de 8 — sin ella el
  // Content-Type al servir sería octet-stream y la galería no pintaría).
  const extOriginal = (params.nombre.split('.').pop() ?? '').toLowerCase()
  const ext = /^[a-z0-9]{1,8}$/.test(extOriginal) ? extOriginal : 'bin'
  const nombreArchivo = `${randomBytes(16).toString('hex')}.${ext}`
  writeFileSync(join(dir, nombreArchivo), params.buffer)

  return {
    url: `/gestion/api/adjuntos/archivo/${nombreArchivo}`,
    publicId: nombreArchivo,
    tamaño: params.buffer.length,
    formato: ext,
  }
}

/**
 * Borra un archivo del almacén. Recibe el publicId tal como quedó en
 * la base: si es un nombre del almacén local y existe, se borra; si es
 * un publicId de Cloudinary (dato restaurado de un respaldo de
 * producción), no hay nada local que tocar — no-op deliberado.
 */
export async function eliminarArchivoLocal(publicId: string): Promise<void> {
  if (!esNombreSeguro(publicId)) return // publicId ajeno (Cloudinary): nada local
  try {
    rmSync(join(carpetaAdjuntos(), publicId))
  } catch {
    /* el archivo ya no estaba: borrar dos veces no es un error */
  }
}

/** Lee un archivo del almacén (la ruta de servicio lo usa). */
export function leerArchivoLocal(nombre: string): Buffer | null {
  if (!esNombreSeguro(nombre)) return null // nombre hostil: no existe
  try {
    return readFileSync(join(carpetaAdjuntos(), nombre))
  } catch {
    return null
  }
}
