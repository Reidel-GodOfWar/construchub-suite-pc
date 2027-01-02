#!/usr/bin/env node
// =============================================================================
// HIGIENE DEL REPO — Validaciones de CI para construchub-suite-pc (PC-F-A.2)
// =============================================================================
// Sin dependencias externas a propósito: la CI de esta fase debe poder correr
// en cualquier runner con Node 26 y sin instalación. Cada modo es un paso de
// la CI (workflow `ci.yml`):
//
//   documentacion  Directrices 4-6 de AGENTS.md: archivos vivos al día,
//                  links rotos, títulos de docs y puntero ESTADO-ACTUAL.
//   estructura     Directrices 3/8: pin del original, licencia, workflows,
//                  carpetas canónicas y mecanismo §0 de AGENTS.md.
//   secretos       Directriz 2: patrones de credenciales en archivos
//                  rastreados (tokens, connection strings, claves privadas).
//   commits        AGENTS.md §4-3: Conventional Commits en español +
//                  coautoría del agente (los «Merge …» de GitHub se eximen).
// =============================================================================
import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs'
import { join, dirname, resolve } from 'node:path'

// ---------- utilidades compartidas -------------------------------------------

/** Sale con código 1 imprimiendo la lista de problemas en español. */
function fallar(problemas) {
  if (problemas.length === 0) return console.log('  · sin problemas')
  for (const p of problemas) console.error(`  ✗ ${p}`)
  process.exit(1)
}

/** Lista de archivos rastreados por git (texto plano de una sola vez). */
function archivosRastreados() {
  return execFileSync('git', ['ls-files'], { encoding: 'utf8' })
    .split('\n')
    .filter(Boolean)
}

/** ¿La ruta es un directorio? Con try por si desapareció entre listados. */
function esDirectorio(ruta) {
  try { return statSync(ruta).isDirectory() } catch { return false }
}

/** Lee un archivo como texto; devuelve null si no se puede (binario, etc.). */
function leerTexto(ruta) {
  try { return readFileSync(ruta, 'utf8') } catch { return null }
}

/** Itera recursivamente los .md del repo (excluye dependencias y vendor). */
function archivosMarkdown() {
  const resultados = []
  const excluir = new Set(['node_modules', '.vendor', 'vendor', '.git', 'target'])
  function caminar(dir) {
    for (const entrada of readdirSync(dir)) {
      if (excluir.has(entrada)) continue
      const ruta = join(dir, entrada)
      if (esDirectorio(ruta)) caminar(ruta)
      else if (entrada.endsWith('.md')) resultados.push(ruta)
    }
  }
  caminar('.')
  return resultados
}

// ---------- modo: documentacion ----------------------------------------------
// La documentación es VIVA: si algo de aquí falla, el repo está desalineado
// con su propio estado (directrices 4, 5 y 6 de AGENTS.md).
function validarDocumentacion() {
  const problemas = []
  const requeridos = [
    'AGENTS.md', 'README.md', 'CHANGELOG.md', 'LICENSE',
    'docs/README.md', 'docs/planificacion/Plan-Maestro.md',
    'docs/bitacora/ESTADO-ACTUAL.md',
  ]
  for (const archivo of requeridos) {
    if (!existsSync(archivo)) problemas.push(`falta el archivo vivo: ${archivo}`)
  }
  if (problemas.length) return fallar(problemas)

  // CHANGELOG: al menos una sección de versión con contenido (directriz 5).
  const changelog = leerTexto('CHANGELOG.md') ?? ''
  if (!/## \[(Sin publicar|v?\d+\.\d+\.\d+)/.test(changelog)) {
    problemas.push('CHANGELOG.md sin sección de versión («## [X.Y.Z]» o «## [Sin publicar]»)')
  }
  if (!/^### /m.test(changelog)) {
    problemas.push('CHANGELOG.md sin entradas (### Agregado/Cambiado/Corregido…)')
  }

  // ESTADO-ACTUAL: debe llevar el puntero vivo de «dónde continuar» (§0).
  const estado = leerTexto('docs/bitacora/ESTADO-ACTUAL.md') ?? ''
  if (!estado.includes('PRÓXIMA SECCIÓN')) {
    problemas.push('ESTADO-ACTUAL.md sin el marcador «PRÓXIMA SECCIÓN» (mecanismo §0 de AGENTS.md)')
  }
  if (!/Fase PC-F-[A-G]/.test(estado)) {
    problemas.push('ESTADO-ACTUAL.md no declara la fase vigente (PC-F-X)')
  }

  // Links relativos de todos los .md: un link roto es documentación muerta.
  const md = archivosMarkdown()
  for (const archivo of md) {
    const texto = leerTexto(archivo) ?? ''
    const patron = /\[([^\]]+)\]\(([^)]+)\)/g
    let coincide
    while ((coincide = patron.exec(texto)) !== null) {
      const destino = coincide[2].trim()
      if (/^(https?:|mailto:|#)/i.test(destino)) continue // externos y anclas
      const base = destino.split('#')[0]
      if (!base) continue // solo ancla interna
      const absoluta = destino.startsWith('/')
        ? resolve('.', base.slice(1))
        : resolve(dirname(archivo), base)
      if (!existsSync(absoluta)) {
        problemas.push(`link roto en ${archivo}: [${coincide[1]}](${destino})`)
      }
    }
  }

  // Títulos: todo .md de docs/ abre con «# » (índice legible).
  for (const archivo of md.filter((a) => a.startsWith('docs/'))) {
    const texto = leerTexto(archivo) ?? ''
    const primeraLinea = texto.split('\n').find((l) => l.trim() !== '')
    if (!primeraLinea?.startsWith('# ')) {
      problemas.push(`${archivo} no abre con un título «# »`)
    }
  }
  return fallar(problemas)
}

// ---------- modo: estructura --------------------------------------------------
// El esqueleto del repo: pin del original (ADR-0004), licencia, carpetas
// canónicas y workflows (directrices 3, 7 y 8 de AGENTS.md).
function validarEstructura() {
  const problemas = []

  // Pin del monorepo original: forma y contenido (ADR-0004).
  const pin = JSON.parse(leerTexto('suite.pin.json') ?? 'null')
  if (!pin || typeof pin !== 'object') {
    problemas.push('suite.pin.json ausente o no es JSON (ADR-0004)')
  } else {
    if (!/^https:\/\/github\.com\/.+\.git$/.test(String(pin.repo))) {
      problemas.push('suite.pin.json.repo no es una URL git de GitHub')
    }
    if (!/^[0-9a-f]{40}$/.test(String(pin.sha))) {
      problemas.push('suite.pin.json.sha no es un SHA-1 completo (40 hex)')
    }
    if (!/^\d{4}-\d{2}-\d{2}$/.test(String(pin.fecha_pin))) {
      problemas.push('suite.pin.json.fecha_pin no es YYYY-MM-DD')
    }
    if (!String(pin.descripcion ?? '').trim()) {
      problemas.push('suite.pin.json sin descripción del punto analizado')
    }
  }

  // Licencia MIT (el repo es público con MIT, decisión del propietario).
  const licencia = leerTexto('LICENSE') ?? ''
  if (!licencia.includes('MIT License') || !licencia.includes('Reidel')) {
    problemas.push('LICENSE no es la licencia MIT del propietario')
  }

  // Workflows y automatización (directriz 3).
  for (const flujo of ['.github/workflows/ci.yml', '.github/dependabot.yml', '.github/PULL_REQUEST_TEMPLATE.md']) {
    if (!existsSync(flujo)) problemas.push(`falta ${flujo}`)
  }

  // Carpetas canónicas de la documentación viva (directriz 4/6).
  for (const carpeta of ['docs/investigacion', 'docs/planificacion', 'docs/adr', 'docs/bitacora', 'scripts/ci']) {
    if (!esDirectorio(carpeta)) problemas.push(`falta la carpeta ${carpeta}/`)
  }
  if (!archivosMarkdown().some((a) => a.startsWith('docs/bitacora/2026-'))) {
    problemas.push('no hay bitácora de sesión alguna (directriz 6)')
  }

  // Cáscara Tauri 2 (PC-F-C.1): el andamio src-tauri/ es superficie de
  // primera clase desde esta sección — config, manifiesto, fuentes, página
  // de arranque, capacidades e iconos. Si algo falta o se mueve, la CI lo
  // reporta ANTES de que la compilación de Rust (jobs `rust`/`rust-windows`)
  // llegue a fallar por una ruta rota.
  const cascara = [
    'src-tauri/Cargo.toml', 'src-tauri/Cargo.lock', 'src-tauri/build.rs',
    'src-tauri/tauri.conf.json', 'src-tauri/tauri.conf.paquete.json',
    'src-tauri/src/main.rs', 'src-tauri/src/lib.rs',
    'src-tauri/src/comandos.rs',
    'src-tauri/capabilities/principal.json',
    'src-tauri/paginas/arranque/index.html', 'src-tauri/paginas/arranque/arranque.css',
    'src-tauri/paginas/arranque/arranque.js',
    'src-tauri/paginas/asistente/index.html', 'src-tauri/paginas/asistente/asistente.css',
    'src-tauri/paginas/asistente/asistente.js',
    'src-tauri/paginas/territorios/index.html', 'src-tauri/paginas/territorios/territorios.css',
    'src-tauri/paginas/territorios/territorios.js',
    'src-tauri/paginas/comun/fallo.css', 'src-tauri/paginas/comun/fallo.js',
    'src-tauri/paginas/novedades/index.html', 'src-tauri/paginas/novedades/novedades.css',
    'src-tauri/paginas/novedades/novedades.js',
    'src-tauri/paginas/credenciales/index.html',
    'src-tauri/paginas/credenciales/credenciales.css',
    'src-tauri/paginas/credenciales/credenciales.js',
    'src-tauri/paginas/respaldo/index.html',
    'src-tauri/paginas/respaldo/respaldo.css',
    'src-tauri/paginas/respaldo/respaldo.js',
    'src-tauri/paginas/sincronizacion/index.html',
    'src-tauri/paginas/sincronizacion/sincronizacion.css',
    'src-tauri/paginas/sincronizacion/sincronizacion.js',
    'src-tauri/paginas/fallo-arranque/index.html',
    'src-tauri/paginas/fallo-base/index.html',
    'src-tauri/paginas/fallo-perfiles/index.html',
    'src-tauri/paginas/fallo-muerte/index.html',
    'src-tauri/icons/32x32.png', 'src-tauri/icons/128x128.png',
    'src-tauri/icons/128x128@2x.png', 'src-tauri/icons/icon.ico',
  ]
  for (const archivo of cascara) {
    if (!existsSync(archivo)) problemas.push(`falta el archivo de la cáscara: ${archivo}`)
  }

  // Motor de orquestación (PC-F-C.2): crate puro (std, sin la cáscara) con
  // la secuencia PG → base del territorio → migraciones → semilla →
  // sidecar → SIDECAR_LISTO (y el respaldo del territorio como acción del
  // usuario, PC-F-D.3) y SUS pruebas de aceptación — la higiene las
  // vigila igual que el resto de la cáscara: un fixture movido rompe la
  // prueba de contrato, mejor verlo aquí. Desde PC-F-D.1 el módulo
  // `migraciones` (crear la base del territorio si falta + migraciones solo
  // si faltan) y desde PC-F-D.2 el `protocolo_pg` (el cliente mínimo del
  // protocolo de PostgreSQL, extraído a módulo compartido) y la `semilla`
  // (el administrador inicial del arranque vacío) con SUS pruebas de
  // aceptación son canónicos también. Desde PC-F-D.4, la prueba de
  // adjuntos locales (tests/adjuntos.rs) y su auxiliar de siembra del
  // usuario de gestión (bcrypt del vendor por prisma del vendor).
  const orquestacion = [
    'src-tauri/orquestacion/Cargo.toml', 'src-tauri/orquestacion/src/lib.rs',
    'src-tauri/orquestacion/src/perfiles.rs',
    'src-tauri/orquestacion/src/diagnostico.rs',
    'src-tauri/orquestacion/src/novedades.rs',
    'src-tauri/orquestacion/src/migraciones.rs',
    'src-tauri/orquestacion/src/protocolo_pg.rs',
    'src-tauri/orquestacion/src/semilla.rs',
    'src-tauri/orquestacion/src/sha256.rs',
    'src-tauri/orquestacion/src/respaldo.rs',
    'src-tauri/orquestacion/src/sync_esquema.rs',
    'src-tauri/orquestacion/src/sync_esquema.sql',
    'src-tauri/orquestacion/src/sync.rs',
    'src-tauri/orquestacion/src/catalogo_esquema.rs',
    'src-tauri/orquestacion/src/catalogo_esquema.sql',
    'src-tauri/orquestacion/src/sha1.rs',
    'src-tauri/orquestacion/src/scram.rs',
    'src-tauri/orquestacion/src/tls.rs',
    'src-tauri/orquestacion/src/http.rs',
    'src-tauri/orquestacion/tests/contrato-sidecar.rs',
    'src-tauri/orquestacion/tests/ciclo-vida.rs',
    'src-tauri/orquestacion/tests/perfiles.rs',
    'src-tauri/orquestacion/tests/conmutacion.rs',
    'src-tauri/orquestacion/tests/diagnostico.rs',
    'src-tauri/orquestacion/tests/novedades.rs',
    'src-tauri/orquestacion/tests/migraciones.rs',
    'src-tauri/orquestacion/tests/semilla.rs',
    'src-tauri/orquestacion/tests/respaldo.rs',
    'src-tauri/orquestacion/tests/adjuntos.rs',
    'src-tauri/orquestacion/tests/sync_esquema.rs',
    'src-tauri/orquestacion/tests/sync.rs',
    'src-tauri/orquestacion/tests/sync_ui.rs',
    'src-tauri/orquestacion/tests/catalogo.rs',
    'src-tauri/orquestacion/tests/comun/mod.rs',
    'src-tauri/orquestacion/tests/auxiliares/sidecar-falso.mjs',
    'src-tauri/orquestacion/tests/auxiliares/sembrar-usuario-gestion.mjs',
    'src-tauri/orquestacion/tests/auxiliares/artefacto-falso/MANIFEST.json',
    'src-tauri/orquestacion/tests/auxiliares/artefacto-falso/standalone/apps/plataforma/package.json',
    'src-tauri/orquestacion/tests/auxiliares/artefacto-falso/standalone/apps/plataforma/server.js',
  ]
  for (const archivo of orquestacion) {
    if (!existsSync(archivo)) problemas.push(`falta el archivo del motor de orquestación: ${archivo}`)
  }

  // Overlays (ADR-0004 §3, PC-F-D.4): el pegamento de build sobre el vendor
  // es superficie de PRIMERA CLASE — cada carpeta de overlays/ con su
  // aplicar.mjs (la regla del índice del build) y SUS plantillas. Un archivo
  // movido aquí rompe el build del artefacto O el overlay queda a medias
  // (el aplicar verifica anclas, pero solo si él mismo llegó intacto): la
  // higiene lo delata en el PRIMER job de la CI, antes de pagar el build.
  const overlays = [
    'overlays/README.md',
    'overlays/plataforma-standalone/README.md',
    'overlays/plataforma-standalone/aplicar.mjs',
    'overlays/adjuntos-locales/README.md',
    'overlays/adjuntos-locales/aplicar.mjs',
    'overlays/adjuntos-locales/plantillas/plataforma/src/gestion/lib/almacen-local.ts',
    'overlays/adjuntos-locales/plantillas/plataforma/src/gestion/lib/cloudinary.ts',
    'overlays/adjuntos-locales/plantillas/plataforma/src/gestion/lib/validar-url-anexo.ts',
    'overlays/adjuntos-locales/plantillas/plataforma/src/app/gestion/api/adjuntos/archivo/route.ts',
    'overlays/adjuntos-locales/plantillas/plataforma/src/app/gestion/api/adjuntos/archivo/[nombre]/route.ts',
    'overlays/adjuntos-locales/plantillas/paquetes/modulo-construchub/src/lib/subida-directa.ts',
  ]
  for (const archivo of overlays) {
    if (!existsSync(archivo)) problemas.push(`falta el archivo del overlay: ${archivo}`)
  }

  // Sidecar Node (PC-F-B.4 en adelante): los módulos del runtime local. La
  // higiene vigila los que las fases fueron sumando — desde PC-F-D.2 el
  // generador de la semilla (semilla.mjs: credenciales del administrador
  // inicial del arranque vacío, con su registro local por territorio).
  const sidecar = ['sidecar/sidecar.mjs', 'sidecar/configuracion.mjs', 'sidecar/artefacto.mjs', 'sidecar/servidor.mjs', 'sidecar/salud.mjs', 'sidecar/prueba-aceptacion.mjs', 'sidecar/semilla.mjs']
  for (const archivo of sidecar) {
    if (!existsSync(archivo)) problemas.push(`falta el archivo del sidecar: ${archivo}`)
  }

  // PG embebido (PC-F-B.3): el pegamento que materializa los binarios pineados
  // de PostgreSQL para Windows y el pin mismo — ADR-0004 aplicado a los
  // binarios de la base: URL reproducible de Maven Central + SHA-256 en
  // scripts/pg.pin.json, y los binarios JAMÁS viven en el repo (.gitignore
  // §«PG embebido»). La higiene vigila forma y presencia como con el pin del
  // original: una URL que no sea el jar de Maven Central o un SHA-256 corto
  // rompe la reproducción del clúster y se caza aquí, no en el runner.
  const pinPg = JSON.parse(leerTexto('scripts/pg.pin.json') ?? 'null')
  if (!pinPg || typeof pinPg !== 'object') {
    problemas.push('scripts/pg.pin.json ausente o no es JSON (PC-F-B.3)')
  } else {
    if (!/^https:\/\/repo1\.maven\.org\/maven2\/.+\.jar$/.test(String(pinPg.url))) {
      problemas.push('scripts/pg.pin.json.url no es un jar de Maven Central (URL reproducible)')
    }
    if (!/^[0-9a-f]{64}$/.test(String(pinPg.sha256))) {
      problemas.push('scripts/pg.pin.json.sha256 no es un SHA-256 completo (64 hex)')
    }
    if (!/^\d+\.\d+\.\d+$/.test(String(pinPg.version))) {
      problemas.push('scripts/pg.pin.json.version no es X.Y.Z')
    }
    if (!/^\d{4}-\d{2}-\d{2}$/.test(String(pinPg.fecha_pin))) {
      problemas.push('scripts/pg.pin.json.fecha_pin no es YYYY-MM-DD')
    }
    if (!/^\d+$/.test(String(pinPg.tamano_bytes))) {
      problemas.push('scripts/pg.pin.json.tamano_bytes no es un número entero de bytes')
    }
  }
  if (!existsSync('scripts/pg-embebido.mjs')) {
    problemas.push('falta el pegamento del PG embebido: scripts/pg-embebido.mjs')
  }
  // Bootstrap del territorio Neon (PC-F-E.2): prepara la base del territorio
  // remoto en el linaje del pin (migraciones + esquema sync + identidad +
  // verificación por contrato) y trae su auto-prueba (la corre la CI).
  if (!existsSync('scripts/neon-bootstrap.mjs')) {
    problemas.push('falta el bootstrap del territorio Neon: scripts/neon-bootstrap.mjs')
  }
  // El empaquetado del producto (PC-F-F.1): el staging del paquete y la
  // prueba de instalación limpia (los corre la CI en las dos generaciones
  // de Windows), más el pin del Node del paquete.
  if (!existsSync('scripts/empaquetar.mjs')) {
    problemas.push('falta el staging del paquete: scripts/empaquetar.mjs')
  }
  if (!existsSync('scripts/prueba-instalacion.mjs')) {
    problemas.push('falta la prueba de instalación: scripts/prueba-instalacion.mjs')
  }
  const pinNode = JSON.parse(leerTexto('scripts/node.pin.json') ?? 'null')
  if (!pinNode || typeof pinNode !== 'object') {
    problemas.push('scripts/node.pin.json ausente o no es JSON (PC-F-F.1)')
  } else {
    if (!/^https:\/\/nodejs\.org\/dist\/v\d+\.\d+\.\d+\/node-v\d+\.\d+\.\d+-win-x64\.zip$/.test(String(pinNode.url))) {
      problemas.push('scripts/node.pin.json.url no es el zip oficial de nodejs.org/dist (URL reproducible)')
    }
    if (!/^[0-9a-f]{64}$/.test(String(pinNode.sha256))) {
      problemas.push('scripts/node.pin.json.sha256 no es un SHA-256 completo (64 hex)')
    }
    if (!/^v\d+\.\d+\.\d+$/.test(String(pinNode.version))) {
      problemas.push('scripts/node.pin.json.version no es vX.Y.Z')
    }
    if (!/^\d+$/.test(String(pinNode.tamano_bytes))) {
      problemas.push('scripts/node.pin.json.tamano_bytes no es un número entero de bytes')
    }
    if (!/^\d{4}-\d{2}-\d{2}$/.test(String(pinNode.fecha_pin))) {
      problemas.push('scripts/node.pin.json.fecha_pin no es YYYY-MM-DD')
    }
  }
  // Primera carga del catálogo precons (PC-F-E.5): la herramienta del
  // operador que siembra la semilla empaquetada del pin en el territorio
  // con verificación por contrato (la auto-prueba la corre la CI).
  if (!existsSync('scripts/primera-carga.mjs')) {
    problemas.push('falta la primera carga del catálogo: scripts/primera-carga.mjs')
  }

  // Mecanismo de continuidad §0 presente en AGENTS.md.
  const agents = leerTexto('AGENTS.md') ?? ''
  if (!agents.includes('PARA CONTINUAR SIN PERDER EL HILO')) {
    problemas.push('AGENTS.md sin el mecanismo de continuidad §0')
  }
  if (!agents.includes('Directrices del propietario')) {
    problemas.push('AGENTS.md sin las directrices del propietario')
  }
  return fallar(problemas)
}

// ---------- modo: secretos ----------------------------------------------------
// Directriz 2 de AGENTS.md: NADA sensible vive en el repo. Los patrones son
// deliberadamente genéricos (sin valores reales): buscan FORMAS de credencial.
const PATRONES_SECRETOS = [
  [/ghp_[A-Za-z0-9]{20,}/, 'token clásico de GitHub (ghp_…)'],
  [/github_pat_[A-Za-z0-9_]{20,}/, 'token fino de GitHub (github_pat_…)'],
  [/gho_[A-Za-z0-9]{20,}/, 'token OAuth de GitHub (gho_…)'],
  [/napi_[A-Za-z0-9]{20,}/, 'clave de API de Neon (napi_…)'],
  // La contraseña de base de datos de Neon (npg_…) es CORTA (~12 tras el
  // prefijo): el patrón genérico de 20+ la dejaba pasar — la lección amarga
  // de la sesión 19 (una credencial real vivió un push entero como vector
  // de prueba). 8+ la caza sin falsos positivos conocidos en el árbol.
  [/npg_[A-Za-z0-9]{8,}/, 'contraseña de base de datos de Neon (npg_…)'],
  [/vcp_[A-Za-z0-9]{20,}/, 'token de Vercel (vcp_…)'],
  [/sk-[A-Za-z0-9]{20,}/, 'clave de API tipo sk-…'],
  [/AKIA[0-9A-Z]{16}/, 'identificador de clave AWS'],
  [/-----BEGIN [A-Z ]*PRIVATE KEY-----/, 'clave privada (BEGIN …)'],
  [/postgres(ql)?:\/\/[^\s`'"]*:[^\s`'"]*@/, 'connection string de PostgreSQL con credencial'],
  [/password\s*[:=]\s*["'][^"'\n]{6,}["']/i, 'contraseña literal asignada'],
  [/x-access-token:[A-Za-z0-9_-]{15,}/, 'token de acceso embebido en URL'],
]

function validarSecretos() {
  const problemas = []
  for (const relativa of archivosRastreados()) {
    // El propio script declara los patrones (no valores): se eximió a sí mismo
    // en el diseño; los binarios e imágenes no se leen como texto.
    const texto = leerTexto(relativa)
    if (texto === null) continue
    for (const [patron, descripcion] of PATRONES_SECRETOS) {
      if (patron.test(texto)) {
        problemas.push(`${relativa}: patrón sospechoso — ${descripcion}`)
      }
    }
  }
  return fallar(problemas)
}

// ---------- modo: commits -----------------------------------------------------
// AGENTS.md §4-3: Conventional Commits en español + coautoría del agente.
// Los «Merge …» que genera GitHub al fusionar PR se eximen por diseño.
function validarCommits() {
  const asunto = execFileSync('git', ['log', '-1', '--pretty=%s'], { encoding: 'utf8' }).trim()
  const cuerpo = execFileSync('git', ['log', '-1', '--pretty=%b'], { encoding: 'utf8' })
  const problemas = []
  if (asunto.startsWith('Merge ')) return fallar(problemas) // fusión de PR: eximido
  const prefijos = 'feat|fix|docs|chore|refactor|test|build|ci|perf|style'
  const convencion = new RegExp(`^(${prefijos})(\\([\\wáéíóúñ\\- .]+\\))?: .{3,}`)
  if (!convencion.test(asunto)) {
    problemas.push(`el asunto no sigue Conventional Commits en español: «${asunto}»`)
  }
  if (!cuerpo.includes('Co-authored-by:')) {
    problemas.push('el cuerpo del commit no lleva coautoría (Co-authored-by: …)')
  }
  return fallar(problemas)
}

// ---------- despacho ----------------------------------------------------------
const modos = {
  documentacion: validarDocumentacion,
  estructura: validarEstructura,
  secretos: validarSecretos,
  commits: validarCommits,
}
const solicitado = process.argv[2]
if (!solicitado || !(solicitado in modos)) {
  console.error('Uso: node scripts/ci/higiene.mjs <documentacion|estructura|secretos|commits>')
  process.exit(2)
}
console.log(`— higiene/${solicitado} —`)
modos[solicitado]()
