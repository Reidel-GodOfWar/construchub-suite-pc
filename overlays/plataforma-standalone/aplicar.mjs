#!/usr/bin/env node
// =============================================================================
// OVERLAY «plataforma-standalone» — aplicar sobre el vendor (PC-F-B.2)
// =============================================================================
// QUÉ HACE: DOS piezas de pegamento de build sobre el clon vendor (la
// materialización ejecutable del overlay que PC-F-B.1 dejó documentado en
// el README de esta carpeta):
//
//   1. `output: "standalone"` como primera propiedad del `nextConfig` de
//      apps/plataforma/next.config.ts (ADR-0002: la salida standalone del
//      runtime local fiel).
//   2. `shellEmulator: true` en el pnpm-workspace.yaml de la raíz del
//      vendor (PC-F-F.1): el build del original usa la sintaxis POSIX de
//      variables en línea (`PRISMA_SCHEMA_FILE=… prisma generate`), que
//      cmd.exe no entiende — el original jamás construyó en Windows (Vercel
//      es Linux). El emulador de shell de pnpm interpreta esa sintaxis en
//      Windows SIN tocar un script del pin; en Linux no cambia nada (pnpm
//      sigue con /bin/sh). El ajuste vive en el WORKSPACE yaml porque desde
//      pnpm ≥ 10 los ajustes generales NO se leen del .npmrc (solo
//      registro/auth/TLS/proxy — lo demás se ignora en silencio); el
//      archivo es rastreado del pin: la reversión de build.mjs
//      (git checkout -- .) lo devuelve exacto.
//
// POR QUÉ: ADR-0002 (runtime local fiel) — el sidecar de escritorio arranca
// el servidor con `node .next/standalone/server.js`; esa salida solo la
// produce el modo standalone de Next.js. El despliegue de Vercel no lo
// necesita (el original no lo trae) y el original JAMÁS se modifica
// (ADR-0004): la línea vive durante el build y se revierte al terminar
// (`git checkout -- .` en el vendor, ver scripts/build.mjs).
//
// CONTRATO de los overlays (overlays/README.md, reglas 1–5):
//   node aplicar.mjs <ruta-absoluta-del-vendor>
//   - aplica SOLO sobre el clon vendor que recibe como argumento;
//   - es idempotente: si el overlay ya está aplicado, no hace nada (salida 0);
//   - verifica su propio resultado y sale con 1 si algo no encaja (por
//     ejemplo, el pin se movió y el next.config.ts cambió de forma: actualizar
//     este overlay y su README es parte de la ventana de actualización del
//     pin, PC-F-G.4);
//   - no toca ningún secreto (directriz 2): este overlay no inyecta entorno.
//
// CONVENCIONES DE LA SUITE que respeta:
//   - Las bases de montaje NEXT_PUBLIC_PRECONS_BASE/OBRA_BASE/GESTION_BASE
//     («/precons» «/obra» «/gestion») quedan INTACTAS: mismas rutas en local
//     que en producción (la parte «fiel» del ADR-0002).
//   - Las banderas NEXT_PUBLIC_FLAGS_FD no se tocan: el escritorio hereda los
//     flujos FD encendidos tal cual el original.
//   - Sin dependencias externas: Node pelado, igual que scripts/vendor.mjs.
// =============================================================================
import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

// ---------- argumentos --------------------------------------------------------

/** El clon vendor sobre el que se aplica (lo pasa scripts/build.mjs). */
const VENDOR = process.argv[2]
if (!VENDOR) {
  console.error('Uso: node overlays/plataforma-standalone/aplicar.mjs <ruta-del-vendor>')
  process.exit(1)
}

/** Archivo único que este overlay toca (documentado en el README de la carpeta). */
const ARCHIVO = join(VENDOR, 'apps', 'plataforma', 'next.config.ts')

// ---------- aplicación --------------------------------------------------------

const ANCLA = 'const nextConfig: NextConfig = {'
const LINEA_OVERLAY =
  '  output: "standalone", // overlay «plataforma-standalone» (construchub-suite-pc, PC-F-B.2 — ADR-0002)'

// ---------- pieza 1: la salida standalone del next.config ----------------------

const original = readFileSync(ARCHIVO, 'utf8')

// IDEMPOTENCIA de la pieza: si la línea ya está, no se toca (build
// reentrante — pero la pieza 2 se evalúa igual: cada archivo manda sobre
// el suyo).
if (original.includes('output: "standalone"')) {
  console.log('  · plataforma-standalone: la salida standalone ya estaba presente')
} else {
  // El ancla es la forma exacta que el archivo trae en el pin 995a8e45…: si
  // el pin se movió y la forma cambió, este overlay se detiene con error en
  // vez de parchear a ciegas (ADR-0004: la deriva se detecta, no se arrastra).
  if (!original.includes(ANCLA)) {
    console.error('  ✗ plataforma-standalone: no se encontró el ancla esperada en next.config.ts')
    console.error('    (el pin pudo moverse — actualizar el overlay y su README en la ventana del pin, PC-F-G.4)')
    process.exit(1)
  }

  // Inyección mínima: la línea del overlay como PRIMERA propiedad del
  // objeto, antes del bloque `env` del original — sin tocar ninguna otra.
  const aplicado = original.replace(ANCLA, `${ANCLA}\n${LINEA_OVERLAY}`)
  writeFileSync(ARCHIVO, aplicado)

  // VERIFICACIÓN propia: la línea quedó exactamente una vez y el resto del
  // archivo es idéntico salvo esa inserción (longitud = original + línea + \n).
  const resultado = readFileSync(ARCHIVO, 'utf8')
  const apariciones = resultado.split('output: "standalone"').length - 1
  if (apariciones !== 1 || resultado.length !== original.length + LINEA_OVERLAY.length + 1) {
    console.error('  ✗ plataforma-standalone: la verificación post-aplicación del next.config falló')
    process.exit(1)
  }
  console.log('  · plataforma-standalone: aplicado (output: "standalone" como primera propiedad del nextConfig)')
}

// ---------- pieza 2: el emulador de shell de pnpm para Windows (F.1) -----------

/** El pnpm-workspace.yaml de la raíz del vendor (rastreado del pin — la
 *  reversión de build.mjs lo devuelve exacto). La clave nueva va al FINAL,
 *  con su origen. OJO con el ARCHIVO: desde pnpm ≥ 10 los ajustes
 *  generales viven en pnpm-workspace.yaml — el .npmrc solo lleva
 *  registro/auth/TLS/proxy y las claves generales puestas ahí se IGNORAN
 *  en silencio (lección cobrada en vivo contra la CI de Windows). */
const WORKSPACE = join(VENDOR, 'pnpm-workspace.yaml')
const LINEA_SHELL =
  'shellEmulator: true # overlay «plataforma-standalone» (construchub-suite-pc, PC-F-F.1: sintaxis POSIX de los scripts del pin en Windows)'
const workspace = readFileSync(WORKSPACE, 'utf8')
if (workspace.includes('shellEmulator')) {
  console.log('  · plataforma-standalone: el emulador de shell ya estaba en pnpm-workspace.yaml')
} else {
  const aplicado = workspace.endsWith('\n')
    ? `${workspace}${LINEA_SHELL}\n`
    : `${workspace}\n${LINEA_SHELL}\n`
  writeFileSync(WORKSPACE, aplicado)
  const resultado = readFileSync(WORKSPACE, 'utf8')
  if (!resultado.includes('shellEmulator: true') || !resultado.includes('packages:')) {
    console.error('  ✗ plataforma-standalone: la verificación post-aplicación del pnpm-workspace.yaml falló')
    process.exit(1)
  }
  console.log('  · plataforma-standalone: aplicado (shellEmulator: true — los scripts POSIX del pin corren en Windows)')
}
