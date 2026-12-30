// ===================================================================
// API ROUTE: /api/adjuntos/archivo/[nombre] (overlay «adjuntos-locales»
// — PC-F-D.4, construchub-suite-pc)
// ===================================================================
// SIRVE un adjunto del almacén local del territorio: la URL relativa
// que el adaptador guarda en la base apunta aquí, y la WebView la
// resuelve contra su origen (127.0.0.1:<puerto del runtime>) — la
// galería de fotos y el visor de anexos del original pintan estos
// adjuntos igual que pintaban los de Cloudinary, sin tocar UNA línea
// de su código.
//
// Por qué la sesión se exige: los adjuntos pueden ser documentos
// sensibles (escaneos de contratos, facturas) — el almacén del
// territorio no es público aunque sea local. Las etiquetas <img> de
// la galería viajan con la cookie del mismo origen: la sesión está.
// ===================================================================

import { NextRequest, NextResponse } from 'next/server'
import { obtenerSesionActual } from '@gestion/infraestructura/auth/session'
import { leerArchivoLocal, mimeDeNombre, modoLocal } from '@gestion/lib/almacen-local'

export async function GET(
  _request: NextRequest,
  { params }: { params: Promise<{ nombre: string }> },
) {
  // Sin almacén local configurado (¿despliegue web?): esta ruta no
  // tiene nada que servir — el original no la trae y el pin la desconoce.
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

  // El nombre viaja por la URL: SOLO la forma canónica del almacén
  // (32 hex + extensión) se sirve — un nombre hostil («..», rutas,
  // espacios) jamás sale de la carpeta del territorio.
  const { nombre } = await params
  const contenido = leerArchivoLocal(nombre)
  if (!contenido) {
    return NextResponse.json({ error: 'Adjunto no encontrado' }, { status: 404 })
  }

  return new NextResponse(new Uint8Array(contenido), {
    status: 200,
    headers: {
      'Content-Type': mimeDeNombre(nombre),
      'Content-Length': String(contenido.length),
      // El adjunto es del territorio y se revalida por sesión en cada
      // pedido: nada de caché de navegador que sobreviva a un logout.
      'Cache-Control': 'no-store',
    },
  })
}
