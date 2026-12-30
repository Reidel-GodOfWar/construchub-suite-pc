#!/usr/bin/env node
// =============================================================================
// OVERLAY «adjuntos-locales» — aplicar sobre el vendor (PC-F-D.4)
// =============================================================================
// QUÉ HACE: convierte el almacenamiento de adjuntos del shell en un
// DESPACHADOR local/remoto para el escritorio, sin tocar una línea de
// las rutas del original que lo consumen:
//
//   1. MUEVE src/gestion/lib/cloudinary.ts → cloudinary-remoto.ts (el
//      original queda intacto como módulo) y escribe un NUEVO
//      cloudinary.ts que despacha: modo local (CONSTRUHUB_ADJUNTOS_DIR
//      exportado por el sidecar) → almacen-local.ts; modo remoto (la
//      web de producción) → cloudinary-remoto.ts tal cual.
//   2. AÑADE src/gestion/lib/almacen-local.ts (el adaptador: escribir,
//      leer y borrar archivos de la carpeta del territorio).
//   3. REEMPLAZA src/gestion/lib/validar-url-anexo.ts (acepta la URL
//      local en modo local; la de Cloudinary se acepta SIEMPRE — los
//      respaldos restaurados de producción traen URLs de la nube).
//   4. AÑADE las rutas del extremo local: gestion/api/adjuntos/archivo
//      (POST subida con la FORMA de respuesta de Cloudinary + GET el
//      sondeo de modo del cliente) y gestion/api/adjuntos/archivo/
//      [nombre] (GET sirve el archivo con sesión).
//   5. REEMPLAZA packages/modulo-construchub/src/lib/subida-directa.ts
//      (la librería del cliente sondea el modo: local → XHR al extremo
//      local con el mismo progreso; remoto → el flujo firmado del pin,
//      intacto).
//
// POR QUÉ: PC-F-D.4 — la suite de escritorio es 100 % offline
// (ADR-0002): los adjuntos y fotos viven en la carpeta del territorio
// de la configuración local del usuario (%APPDATA%), no en un servicio
// externo. Regla 3 del contrato de overlays: esto es pegamento de
// ALMACENAMIENTO (mismas firmas, mismas rutas consumidoras), no un
// parche de lógica de negocio.
//
// CONTRATO de los overlays (overlays/README.md, reglas 1–5):
//   node aplicar.mjs <ruta-absoluta-del-vendor>
//   - aplica SOLO sobre el clon vendor que recibe como argumento;
//   - es idempotente (si ya está aplicado, no hace nada);
//   - verifica anclas ANTES de tocar nada y su propio resultado
//     DESPUÉS: si el pin se movió y la forma de un archivo cambió,
//     termina con 1 — actualizar este overlay y su README es parte de
//     la ventana de actualización del pin (PC-F-G.4);
//   - no toca ningún secreto (directriz 2): la carpeta del almacén la
//     decide el runtime del usuario, no este overlay.
// =============================================================================
import { copyFileSync, existsSync, mkdirSync, renameSync, readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

// ---------- argumentos --------------------------------------------------------

/** El clon vendor sobre el que se aplica (lo pasa scripts/build.mjs). */
const VENDOR = process.argv[2]
if (!VENDOR) {
  console.error('Uso: node overlays/adjuntos-locales/aplicar.mjs <ruta-del-vendor>')
  process.exit(1)
}

/** La carpeta de este overlay (las plantillas viven en plantillas/). */
const OVERLAY = dirname(fileURLToPath(import.meta.url))

/** La app del shell dentro del vendor. */
const APP = join(VENDOR, 'apps', 'plataforma')

/** El paquete del módulo ConstrucHub dentro del vendor (la librería
 *  de subida del cliente vive en su fuente y se compila con el build
 *  del workspace — el overlay se aplica ANTES, ver scripts/build.mjs). */
const PAQUETE = join(VENDOR, 'packages', 'modulo-construchub')

// ---------- idempotencia -------------------------------------------------------

// La marca de «ya aplicado»: el original movido a cloudinary-remoto.ts
// (la reversión del build lo devuelve a su sitio — checkout + clean).
const REMOTO = join(APP, 'src', 'gestion', 'lib', 'cloudinary-remoto.ts')
if (existsSync(REMOTO)) {
  console.log('  · adjuntos-locales: ya aplicado (cloudinary-remoto.ts presente)')
  process.exit(0)
}

// ---------- anclas: la forma EXACTA que el pin trae -----------------------------

/** Verifica que un archivo del vendor contiene su ancla (si el pin se
 *  movió y la forma cambió, el overlay se detiene — no parchea a
 *  ciegas; ADR-0004: la deriva se detecta, no se arrastra). */
function exigirAncla(ruta, ancla, que) {
  const texto = readFileSync(ruta, 'utf8')
  if (!texto.includes(ancla)) {
    console.error(`  ✗ adjuntos-locales: ancla no hallada en ${que}`)
    console.error('    (el pin pudo moverse — actualizar el overlay y su README en la ventana del pin, PC-F-G.4)')
    process.exit(1)
  }
}

exigirAncla(
  join(APP, 'src', 'gestion', 'lib', 'cloudinary.ts'),
  "import { v2 as cloudinary } from 'cloudinary'",
  'src/gestion/lib/cloudinary.ts (la importación del SDK)',
)
exigirAncla(
  join(APP, 'src', 'gestion', 'lib', 'validar-url-anexo.ts'),
  '/^https:\\/\\/res\\.cloudinary\\.com\\/[A-Za-z0-9_-]+\\/.+/.test(url)',
  'src/gestion/lib/validar-url-anexo.ts (la expresión de validación del pin)',
)
exigirAncla(
  join(PAQUETE, 'src', 'lib', 'subida-directa.ts'),
  'https://api.cloudinary.com/v1_1/${firma.cloudName}/image/upload',
  'packages/modulo-construchub/src/lib/subida-directa.ts (el XHR directo del pin)',
)

// ---------- aplicación ----------------------------------------------------------

/** Copia una plantilla del overlay a su destino del vendor (creando la
 *  carpeta si es nueva — las rutas del extremo local no existen en el
 *  original). Devuelve la ruta destino para la verificación. */
function colocar(relativaPlantilla, relativaDestino) {
  const destino = join(VENDOR, relativaDestino)
  mkdirSync(dirname(destino), { recursive: true })
  copyFileSync(join(OVERLAY, 'plantillas', relativaPlantilla), destino)
  return destino
}

console.log('  · adjuntos-locales: aplicando (despachador + adaptador + extremo local)…')

// 1. El original se mueve intacto; el nuevo despachador toma su sitio.
renameSync(join(APP, 'src', 'gestion', 'lib', 'cloudinary.ts'), REMOTO)
const despachador = colocar(
  'plataforma/src/gestion/lib/cloudinary.ts',
  'apps/plataforma/src/gestion/lib/cloudinary.ts',
)

// 2. El adaptador del almacén local.
const almacen = colocar(
  'plataforma/src/gestion/lib/almacen-local.ts',
  'apps/plataforma/src/gestion/lib/almacen-local.ts',
)

// 3. La validación de URLs de anexos (acepta la local en modo local).
const validador = colocar(
  'plataforma/src/gestion/lib/validar-url-anexo.ts',
  'apps/plataforma/src/gestion/lib/validar-url-anexo.ts',
)

// 4. Las rutas del extremo local: subir (POST + sondeo GET) y servir.
const subir = colocar(
  'plataforma/src/app/gestion/api/adjuntos/archivo/route.ts',
  'apps/plataforma/src/app/gestion/api/adjuntos/archivo/route.ts',
)
const servir = colocar(
  'plataforma/src/app/gestion/api/adjuntos/archivo/[nombre]/route.ts',
  'apps/plataforma/src/app/gestion/api/adjuntos/archivo/[nombre]/route.ts',
)

// 5. La librería del cliente: sondeo de modo + XHR local con progreso.
const cliente = colocar(
  'paquetes/modulo-construchub/src/lib/subida-directa.ts',
  'packages/modulo-construchub/src/lib/subida-directa.ts',
)

// ---------- verificación propia ---------------------------------------------------

/** Cada pieza quedó donde debía y con su marca (la línea distintiva). */
function verificar(ruta, marca, que) {
  const texto = readFileSync(ruta, 'utf8')
  if (!texto.includes(marca)) {
    console.error(`  ✗ adjuntos-locales: la verificación de ${que} falló`)
    process.exit(1)
  }
}
verificar(despachador, 'cloudinary-remoto', 'el despachador')
verificar(almacen, 'CONSTRUHUB_ADJUNTOS_DIR', 'el adaptador local')
verificar(validador, 'urlAnexoLocalValida', 'el validador de URLs')
verificar(subir, 'secure_url', 'la ruta de subida local')
verificar(servir, 'leerArchivoLocal', 'la ruta de servicio')
verificar(cliente, 'esModoLocal', 'la librería del cliente')

console.log('  · adjuntos-locales: aplicado (almacén local por CONSTRUHUB_ADJUNTOS_DIR; sin la variable, el comportamiento es el del pin)')
