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
//   2. `enable-shell-emulator=true` en el .npmrc de la raíz del vendor (PC-F-F.1):
//      el build del original usa la sintaxis POSIX de variables en línea
//      (`PRISMA_SCHEMA_FILE=… prisma generate`), que cmd.exe no entiende —
//      el original jamás construyó en Windows (Vercel es Linux). El
//      emulador de shell de pnpm interpreta esa sintaxis en Windows SIN
//      tocar un script del pin; en Linux no cambia nada (pnpm sigue con
//      /bin/sh). El archivo es rastreado del pin: la reversión de build.mjs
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

/** El .npmrc de la raíz del vendor (rastreado del pin — la reversión lo
 *  devuelve). La línea nueva va al FINAL, comentada con su origen. */
const NPMRC = join(VENDOR, '.npmrc')
// OJO con el nombre del ajuste: pnpm lo renombró en la v8 (shell-emulator
// → enable-shell-emulator) y las claves desconocidas se IGNORAN en
// silencio — el nombre moderno es el que corre con el pnpm 12 del pin.
const LINEA_SHELL =
  'enable-shell-emulator=true # overlay «plataforma-standalone» (construchub-suite-pc, PC-F-F.1: sintaxis POSIX de los scripts del pin en Windows)'
const npmrc = readFileSync(NPMRC, 'utf8')
if (npmrc.includes('enable-shell-emulator=true')) {
  console.log('  · plataforma-standalone: el emulador de shell ya estaba en .npmrc')
} else {
  const aplicado = npmrc.endsWith('\n') ? `${npmrc}${LINEA_SHELL}\n` : `${npmrc}\n${LINEA_SHELL}\n`
  writeFileSync(NPMRC, aplicado)
  const resultado = readFileSync(NPMRC, 'utf8')
  if (!resultado.includes('enable-shell-emulator=true') || !resultado.includes('engine-strict=true')) {
    console.error('  ✗ plataforma-standalone: la verificación post-aplicación del .npmrc falló')
    process.exit(1)
  }
  console.log('  · plataforma-standalone: aplicado (enable-shell-emulator=true — los scripts POSIX del pin corren en Windows)')
}

