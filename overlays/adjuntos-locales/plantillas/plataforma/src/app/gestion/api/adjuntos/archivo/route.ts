// ===================================================================
// API ROUTE: /api/adjuntos/archivo (overlay «adjuntos-locales»
// — PC-F-D.4, construchub-suite-pc)
// ===================================================================
// El EXTREMO LOCAL de la subida directa del cliente. En producción
// (Vercel), la librería subida-directa.ts del módulo pide una firma a
// /api/uploads/sign y sube el archivo por XHR DIRECTO a Cloudinary
// (para no pagar el límite de ~4.5 MB del cuerpo de las funciones).
// En el escritorio no hay Cloudinary que firmar ni límite de Vercel:
// la MISMA librería (overlaid) detecta el modo local con el GET de
// esta ruta y sube aquí — mismo XHR, mismo progreso real, mismo
// contrato de respuesta ({ secure_url, public_id, bytes }) para que
// el resto del flujo del expediente no cambie.
//
//   GET  → { modo: 'local' } — el sondeo de la librería del cliente.
//   POST → FormData (archivo + carpeta) → { secure_url, public_id,
//          bytes }: la respuesta con la FORMA de Cloudinary, con la
//          URL relativa del almacén local.
// ===================================================================

import { NextRequest, NextResponse } from 'next/server'
import { obtenerSesionActual } from '@gestion/infraestructura/auth/session'
import { modoLocal, subirArchivoLocal } from '@gestion/lib/almacen-local'

/** Máximo real soportado — IGUAL que la subida directa (10 MB). */
const TAMANIO_MAX = 10 * 1024 * 1024

/** Tipos permitidos — IGUALES que la librería del cliente y las rutas
 *  del expediente (PDF + las cuatro imágenes). */
const MIME_PERMITIDOS = [
  'application/pdf',
  'image/jpeg',
  'image/png',
  'image/webp',
  'image/gif',
]

/** Carpetas permitidas — la MISMA blanca del sign del original. */
const PREFIJO_CARPETAS = 'construchub/'

/** ¿La carpeta pedida está dentro del árbol del proyecto? (misma regla
 *  y misma expresión que /api/uploads/sign del pin). */
function carpetaPermitida(carpeta: string): boolean {
  return (
    carpeta.startsWith(PREFIJO_CARPETAS) &&
    !carpeta.includes('..') &&
    /^[A-Za-z0-9/_-]+$/.test(carpeta)
  )
}

/** El sondeo del modo: la librería del cliente pregunta aquí ANTES de
 *  pedir firma — 200 { modo: 'local' } solo en el escritorio. */
export async function GET() {
  if (!modoLocal()) {
    // En el despliegue web esta ruta no existe en el pin: responder
    // 503 mantiene la semántica (no hay almacén local configurado).
    return NextResponse.json(
      { error: 'El almacén local de adjuntos no está configurado' },
      { status: 503 },
    )
  }
  return NextResponse.json({ modo: 'local' })
}

export async function POST(request: NextRequest) {
  if (!modoLocal()) {
    return NextResponse.json(
      { error: 'El almacén local de adjuntos no está configurado' },
      { status: 503 },
    )
  }

  const sesion = await obtenerSesionActual()
  if (!sesion) {
    return NextResponse.json({ error: 'Debe iniciar sesión' }, { status: 401 })
  }

  const formData = await request.formData()
  const archivo = formData.get('archivo') as File | null
  const carpeta = (formData.get('carpeta') as string | null) ?? 'construchub/expedientes/documentos'

  if (!archivo || !(archivo instanceof File)) {
    return NextResponse.json({ error: 'Archivo requerido' }, { status: 400 })
  }
  if (!MIME_PERMITIDOS.includes(archivo.type)) {
    return NextResponse.json(
      { error: 'Tipo no permitido. Use PDF, JPEG, PNG, WebP o GIF.' },
      { status: 400 },
    )
  }
  if (archivo.size > TAMANIO_MAX) {
    return NextResponse.json(
      {
        error: `El archivo pesa ${(archivo.size / 1048576).toFixed(1)} MB y el máximo es ${
          TAMANIO_MAX / 1048576
        } MB.`,
      },
      { status: 400 },
    )
  }
  if (!carpetaPermitida(carpeta)) {
    return NextResponse.json({ error: 'Carpeta de subida no permitida' }, { status: 400 })
  }

  const buffer = Buffer.from(await archivo.arrayBuffer())
  const resultado = await subirArchivoLocal({
    buffer,
    nombre: archivo.name,
    mimeType: archivo.type,
    carpeta,
  })

  // La respuesta con la FORMA de Cloudinary: la librería del cliente
  // (y, a través de ella, los 6 formularios de anexos del expediente)
  // parsea exactamente lo mismo que parseaba contra la nube.
  return NextResponse.json({
    secure_url: resultado.url,
    public_id: resultado.publicId,
    bytes: resultado.tamaño,
  })
}
