// ===================================================================
// LIB: Subida directa de adjuntos (v1.43.2) — versión del overlay
// «adjuntos-locales» (PC-F-D.4, construchub-suite-pc)
// ===================================================================
// PROBLEMA (el del pin, intacto): los anexos de los expedientes
// subían como multipart al servidor (fetch+FormData → ruta API →
// Cloudinary). Vercel limita el CUERPO de las funciones a ~4.5 MB
// (FUNCTION_PAYLOAD_TOO_LARGE), así que los PDF escaneados (actas de
// inicio, típicamente de 5-15 MB) NUNCA llegaban a la ruta — fallaban
// con un error críptico aunque la app declara 10 MB de máximo.
//
// SOLUCIÓN del pin (intacta en la web): subida firmada — el cliente
// pide una FIRMA a POST /api/uploads/sign y sube el archivo DIRECTO a
// Cloudinary por XHR (progreso real, hasta 10 MB), y el documento se
// registra por JSON con la URL pública resultante.
//
// LO QUE AÑADE EL OVERLAY (escritorio): en el runtime local NO hay
// Cloudinary — la subida iría a la red y la suite perdería su
// propiedad 100 % offline (ADR-0002). El cliente SONDEA el modo
// (GET /api/adjuntos/archivo, el extremo local del overlay): si
// responde «local», el MISMO XHR sube al endpoint local con el mismo
// progreso y la MISMA forma de respuesta ({ secure_url, public_id,
// bytes }) — los 6 formularios de anexos del expediente no cambian.
// Si el sondeo no es local (la web de producción), el flujo del pin
// corre tal cual: firma + Cloudinary.
// ===================================================================

'use client'

import { rutaInterna } from '../rutas'

/** Máximo real soportado (Cloudinary plan gratuito, recurso imagen). */
export const TAMANIO_MAX_SUBIDA = 10 * 1024 * 1024 // 10 MB

/** Tipos permitidos — igual que las rutas del expediente. */
export const MIME_PERMITIDOS_SUBIDA = [
  'application/pdf',
  'image/jpeg',
  'image/png',
  'image/webp',
  'image/gif',
] as const

interface FirmaUpload {
  cloudName: string
  apiKey: string
  timestamp: number
  signature: string
  folder: string
}

export interface SubidaDirecta {
  url: string
  publicId: string
  tamaño: number
}

/** Mensajes claros ANTES de intentar subir. */
export function validarArchivoParaSubida(archivo: File): string | null {
  if (!MIME_PERMITIDOS_SUBIDA.includes(archivo.type as (typeof MIME_PERMITIDOS_SUBIDA)[number])) {
    return `Tipo no permitido: ${archivo.type || 'desconocido'}. Use PDF, JPEG, PNG, WebP o GIF.`
  }
  if (archivo.size > TAMANIO_MAX_SUBIDA) {
    return `El archivo pesa ${(archivo.size / 1048576).toFixed(1)} MB y el máximo es ${
      TAMANIO_MAX_SUBIDA / 1048576
    } MB. Redúzcalo (p. ej. reexporte el PDF escaneado con compresión) e inténtelo de nuevo.`
  }
  if (archivo.size === 0) {
    return 'El archivo está vacío.'
  }
  return null
}

/**
 * ¿El runtime pidió almacén local? (el sondeo del overlay: el extremo
 * local responde { modo: 'local' } solo en el escritorio; en la web la
 * ruta no existe en el pin y el 503/404 se interpreta como «remoto»).
 */
async function esModoLocal(): Promise<boolean> {
  try {
    const res = await fetch(rutaInterna('/api/adjuntos/archivo'), {
      cache: 'no-store',
      method: 'GET',
    })
    if (!res.ok) return false
    const data = (await res.json()) as { modo?: string }
    return data?.modo === 'local'
  } catch {
    return false // sin respuesta: el flujo del pin decide después
  }
}

/**
 * Sube un archivo DIRECTO al almacenamiento con progreso real.
 *
 * En el escritorio (modo local): XHR al endpoint local del overlay.
 * En la web: firma del servidor + XHR directo a Cloudinary (el flujo
 * del pin, intacto).
 *
 * onProgreso (0-100) usa el progreso REAL de la subida del XHR.
 */
export function subirArchivoDirectoCloudinary(
  archivo: File,
  carpeta: string,
  onProgreso?: (porcentaje: number) => void,
): Promise<SubidaDirecta> {
  return (async () => {
    const errorValidacion = validarArchivoParaSubida(archivo)
    if (errorValidacion) throw new Error(errorValidacion)

    // El sondeo del modo decide el destino del XHR (una sola petición
    // extra, sin cuerpo — barata en ambos modos).
    const local = await esModoLocal()
    if (local) {
      // MODO LOCAL (escritorio): mismo XHR, mismo progreso, endpoint
      // del overlay — la respuesta trae la MISMA forma que Cloudinary.
      return new Promise<SubidaDirecta>((resolve, reject) => {
        const xhr = new XMLHttpRequest()
        const formData = new FormData()
        formData.append('archivo', archivo)
        formData.append('carpeta', carpeta)

        xhr.open('POST', rutaInterna('/api/adjuntos/archivo'))

        xhr.upload.onprogress = (e) => {
          if (e.lengthComputable && onProgreso) {
            onProgreso(Math.round((e.loaded / e.total) * 100))
          }
        }
        xhr.onload = () => {
          if (xhr.status >= 200 && xhr.status < 300) {
            try {
              const data = JSON.parse(xhr.responseText)
              resolve({
                url: data.secure_url as string,
                publicId: data.public_id as string,
                tamaño: (data.bytes as number) ?? archivo.size,
              })
            } catch {
              reject(new Error('Respuesta inválida del almacén local'))
            }
          } else {
            try {
              const data = JSON.parse(xhr.responseText)
              reject(new Error(data?.error ?? `El almacén local respondió ${xhr.status}`))
            } catch {
              reject(new Error(`El almacén local respondió ${xhr.status}`))
            }
          }
        }
        xhr.onerror = () => reject(new Error('Error al subir el archivo al almacén local'))
        xhr.send(formData)
      })
    }

    // MODO REMOTO (la web del pin, intacto): firma del servidor…
    const res = await fetch(rutaInterna('/api/uploads/sign'), {
      cache: 'no-store',
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ carpeta }),
    })
    if (!res.ok) {
      const data = await res.json().catch(() => ({}))
      throw new Error(data.error ?? 'No se pudo autorizar la subida del archivo')
    }
    const firma = (await res.json()) as FirmaUpload

    // …y XHR directo a Cloudinary (progreso real; NO pasa por Vercel
    // ni por el puente del escritorio — URL externa absoluta).
    return new Promise<SubidaDirecta>((resolve, reject) => {
      const xhr = new XMLHttpRequest()
      const formData = new FormData()
      formData.append('file', archivo)
      formData.append('api_key', firma.apiKey)
      formData.append('timestamp', String(firma.timestamp))
      formData.append('folder', firma.folder)
      formData.append('signature', firma.signature)

      // v1.38.0: los PDF suben como recurso «image» (admite
      // transformaciones → miniatura de la 1.ª página).
      xhr.open('POST', `https://api.cloudinary.com/v1_1/${firma.cloudName}/image/upload`)

      xhr.upload.onprogress = (e) => {
        if (e.lengthComputable && onProgreso) {
          onProgreso(Math.round((e.loaded / e.total) * 100))
        }
      }
      xhr.onload = () => {
        if (xhr.status >= 200 && xhr.status < 300) {
          try {
            const data = JSON.parse(xhr.responseText)
            resolve({
              url: data.secure_url as string,
              publicId: data.public_id as string,
              tamaño: (data.bytes as number) ?? archivo.size,
            })
          } catch {
            reject(new Error('Respuesta inválida de Cloudinary'))
          }
        } else {
          try {
            const data = JSON.parse(xhr.responseText)
            const detalle =
              data?.error?.message ??
              (xhr.status === 401 ? 'Firma de subida inválida o expirada' : undefined)
            reject(new Error(detalle ?? `Cloudinary respondió ${xhr.status}`))
          } catch {
            reject(new Error(`Cloudinary respondió ${xhr.status}`))
          }
        }
      }
      xhr.onerror = () => reject(new Error('Error de red al subir el archivo'))
      xhr.send(formData)
    })
  })()
}
