#!/usr/bin/env node
// =============================================================================
// PRIMERA CARGA — el catálogo precons al Neon del territorio (PC-F-E.5)
// =============================================================================
// QUÉ HACE: siembra el CATÁLOGO NORMATIVO territorial (PRECONS III — ADR-0003)
// en el extremo remoto del territorio, desde la semilla empaquetada del pin
// (public/data/precons.json de la app preconsnav, la v39 del MICONS 2025):
//
//   1. DDL: aplica src-tauri/orquestacion/src/catalogo_esquema.sql (la FUENTE
//      ÚNICA — el MISMO archivo que el arranque del motor instala vacío en
//      la base local del perfil; las migraciones del pin NO traen estas
//      tablas, hallazgo de PC-F-E.3).
//   2. SIEMBRA: la semántica del sembrar-neon del original (apps/preconsnav/
//      herramientas/ingesta/sembrar-neon.mjs), llevada a la carga territorial:
//      upsert por «codigo» de TODA la semilla (todo activo, con la versión
//      que la semilla declara), baja (activo=false + versión vigente) de lo
//      que haya en la base y desapareciera del listado, y la fila de
//      VersionBase con el SHA-256 del ARCHIVO de la semilla (el patrón de
//      auditoría del original: cada versión publicada es identificable por
//      el hash de su paquete).
//   3. VERIFICACIÓN (contrato, el patrón del bootstrap de E.2): un bloque DO
//      que comprueba LOS CONTEOS por tabla, la fila de VersionBase y el
//      SHA-256 CANÓNICO del contenido por tabla — el patrón del respaldo
//      D.3 aplicado al ORIGEN: «conteos y SHA-256 coinciden» (criterio de
//      PC-F-E.5). Cualquier descuadre revienta con el detalle.
//
// POR QUÉ por prisma y no por el motor Rust: el motor NUNCA escribe el
// catálogo (la dirección del canal es UNA sola, Neon → local — diseño §3);
// esta herramienta es del OPERADOR, el que publica versiones al territorio,
// y el prisma del vendor ya trae el TLS que Neon exige (el mismo porqué del
// bootstrap de E.2). La contrafigura del OPERADOR en el motor es la CORRIDA:
// con el origen poblado, la primera corrida de cada PC trae el catálogo
// ENTERO «todo desde el epoch» (diseño §5) — verificada en tests/catalogo.rs.
//
// CONVENCIONES DE LA SUITE que respeta:
//   - Directriz 2 (AGENTS.md): la URL llega por argumento y JAMÁS se
//     registra — el registro la muestra SIN credenciales (patrón urlParaLog
//     del sidecar). Ningún secreto vive en este repo.
//   - ADR-0004: la semilla y el DDL vienen del pin y de nuestra capa de
//     pegamento respectivamente — nada de SQL propio duplicando formas: el
//     DDL es el mismo archivo del motor, la semilla es el mismo paquete que
//     la suite sirve en la web.
//   - Idempotencia real (regla 10.4 del original): ejecutarla N veces
//     produce el MISMO estado — los upserts reescriben lo idéntico y las
//     bajas no encuentran a nadie; la auto-prueba la corre DOS veces.
//   - Sin dependencias externas: Node pelado (misma convención que
//     vendor.mjs/build.mjs/neon-bootstrap.mjs); prisma y pnpm son del
//     vendor instalado.
//
// MODO DE USO:
//   node scripts/primera-carga.mjs --url <url-postgres> [--semilla <ruta>]
//   node scripts/primera-carga.mjs --prueba   (auto-prueba con PG efímero y
//                                              la SEMILLA REAL, sin red ni
//                                              credencial — la corre la CI)
// =============================================================================
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import {
  existsSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  rmSync,
  writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

// ---------- constantes --------------------------------------------------------

/** Raíz del repo (donde viven AGENTS.md, suite.pin.json y overlays/). */
const RAIZ = import.meta.dirname.endsWith('scripts')
  ? join(import.meta.dirname, '..')
  : join(import.meta.dirname, '..', '..')

/** Clon vendor del pin (materializado por scripts/vendor.mjs). */
const VENDOR = join(RAIZ, '.vendor', 'construchub-suite')

/** La app del shell dentro del vendor: su prisma CLI aplica el SQL (la
 *  misma vía del bootstrap de E.2 — el CLI es agnóstico del esquema). */
const APP = join(VENDOR, 'apps', 'plataforma')

/** La FUENTE ÚNICA del DDL del catálogo (el mismo include_str! del motor). */
const SQL_CATALOGO = readFileSync(
  join(RAIZ, 'src-tauri', 'orquestacion', 'src', 'catalogo_esquema.sql'),
  'utf8',
)

/** La semilla empaquetada del pin por omisión (la v39 real del PRECONS). */
const SEMILLA_POR_OMISION = join(
  VENDOR,
  'apps',
  'preconsnav',
  'public',
  'data',
  'precons.json',
)

/** Las cuatro tablas de la jerarquía, PADRES PRIMERO (el orden FK de la
 *  siembra; las bajas lo recorren al revés en el original — aquí son
 *  UPDATE de «activo», sin riesgo FK alguno). */
const JERARQUIA = [
  { tabla: 'SobreGrupo', campo: 'sobreGrupos', columnas: ['codigo', 'descripcion', 'orden', 'versionBase', 'activo'] },
  { tabla: 'Grupo', campo: 'grupos', columnas: ['codigo', 'descripcion', 'sobreGrupoId', 'versionBase', 'activo'] },
  { tabla: 'SubGrupo', campo: 'subGrupos', columnas: ['codigo', 'descripcion', 'grupoId', 'versionBase', 'activo'] },
  { tabla: 'Renglon', campo: 'renglones', columnas: ['codigo', 'descripcion', 'unidad', 'total', 'sinMat', 'mat', 'mo', 'eq', 'peso', 'subGrupoId', 'versionBase', 'activo'] },
]

/** Las columnas numéricas EXACTAS de 4 decimales (Decimal(12,4) del prisma
 *  del pin): la siembra las emite con esa escala fija para que el hash
 *  canónico de la verificación sea byte a byte el mismo en SQL y en la
 *  semilla — un valor con más decimales revienta la validación ANTES de
 *  tocar la base (nunca se redondea en silencio). */
const DECIMALES4 = new Set(['total', 'sinMat', 'mat', 'mo', 'eq', 'peso'])

/** El delimitador dollar-quote de los textos de la siembra (los valores del
 *  catálogo jamás lo contienen — la validación lo comprueba). */
const ETIQUETA = '$v$'

// ---------- argumentos --------------------------------------------------------

/** El valor de una bandera: --clave valor o --clave=valor (None si falta). */
function valorDe(clave) {
  const args = process.argv.slice(2)
  const igual = args.find((a) => a.startsWith(`--${clave}=`))
  if (igual) return igual.slice(clave.length + 3)
  const posicion = args.indexOf(`--${clave}`)
  if (posicion !== -1 && args[posicion + 1] && !args[posicion + 1].startsWith('--')) {
    return args[posicion + 1]
  }
  return undefined
}

const args = process.argv.slice(2)
const AYUDA = args.includes('--ayuda') || args.includes('-h')
const PRUEBA = args.includes('--prueba')
const urlArg = valorDe('url')
const semillaArg = valorDe('semilla')

if (AYUDA) {
  console.log(`Uso:
  node scripts/primera-carga.mjs --url <url-postgres> [--semilla <ruta>]
      Siembra el catálogo precons en el territorio (DDL + semilla +
      verificación por contrato). La URL jamás se registra (directriz 2).
  node scripts/primera-carga.mjs --prueba
      Auto-prueba con PG efímero y la SEMILLA REAL del pin: carga,
      verifica y vuelve a cargar (idempotencia) — sin red ni credencial.`)
  process.exit(0)
}
if (!PRUEBA && !urlArg) {
  console.error('✗ falta la URL del territorio: --url <url-postgres>  (--ayuda para más)')
  process.exit(2)
}

// ---------- utilidades --------------------------------------------------------

/** La URL para el registro SIN credenciales (patrón urlParaLog del sidecar):
 *  lo que se ve es el host y la base — jamás usuario ni contraseña. */
function urlParaLog(url) {
  try {
    const u = new URL(url)
    return `${u.protocol}//${u.host}${u.pathname}`
  } catch {
    return '<url ilegible>'
  }
}

/**
 * El endpoint DIRECTO del que trae la URL (patrón del bootstrap de E.2):
 * el pooler de Neon (PgBouncer transaccional) rompe el DDL por sesión — si
 * la URL trae «-pooler», el DDL y la siembra van por el directo.
 */
function urlDirecta(url) {
  try {
    const u = new URL(url)
    const etiqueta = u.hostname.split('.')[0]
    if (etiqueta.endsWith('-pooler')) {
      const directo = etiqueta.slice(0, -'-pooler'.length)
      u.hostname = [directo, ...u.hostname.split('.').slice(1)].join('.')
      console.log(`  · URL con pooler: DDL y siembra van por el endpoint DIRECTO (${u.hostname})`)
      return u.toString()
    }
    return url
  } catch {
    return url
  }
}

/** Ejecuta un paso con salida viva; si falla, muere con el paso que reventó. */
function ejecutar(titulo, comando, argumentos, opciones = {}) {
  console.log(`\n— ${titulo} —`)
  try {
    execFileSync(comando, argumentos, { stdio: 'inherit', ...opciones })
  } catch (fallo) {
    console.error(`\n✗ el paso falló: ${titulo}`)
    if (fallo.stderr) console.error(String(fallo.stderr).slice(0, 2000))
    process.exit(1)
  }
}

/** Ejecuta un SQL por el prisma del vendor («db execute»: sin resultados —
 *  la verificación con resultados vive en el bloque DO, que RAISE-iona). */
function sql(archivo, url, titulo) {
  ejecutar(titulo, 'pnpm', ['exec', 'prisma', 'db', 'execute', '--file', archivo], {
    cwd: APP,
    env: { ...process.env, DATABASE_URL: url },
  })
}

// ---------- la semilla: lectura y validación ----------------------------------

/** Lee la semilla y la valida COMPLETA antes de generar SQL alguno (la
 *  disciplina del cargarBase del original: una base corrupta no se usa a
 *  medias — aquí el listado de problemas es el diagnóstico del operador). */
function leerSemilla(ruta) {
  if (!existsSync(ruta)) {
    console.error(`✗ no existe la semilla: ${ruta}`)
    process.exit(1)
  }
  const crudo = readFileSync(ruta, 'utf8')
  let base
  try {
    base = JSON.parse(crudo)
  } catch (fallo) {
    console.error(`✗ la semilla no es JSON válido: ${fallo.message}`)
    process.exit(1)
  }
  const problemas = []
  const meta = base.meta ?? {}
  const version = meta.versionBase
  if (!Number.isInteger(version) || version < 1) {
    problemas.push('meta.versionBase debe ser un entero ≥ 1')
  }
  if (!/^\d{4}-\d{2}-\d{2}$/.test(String(meta.fecha ?? ''))) {
    problemas.push('meta.fecha debe tener la forma YYYY-MM-DD')
  }
  const vistas = new Map()
  for (const { tabla, campo, columnas } of JERARQUIA) {
    const filas = base[campo]
    if (!Array.isArray(filas) || filas.length === 0) {
      problemas.push(`${campo}: falta o está vacía`)
      continue
    }
    vistas.set(tabla, new Set())
    const codigos = vistas.get(tabla)
    filas.forEach((fila, indice) => {
      const donde = `${campo}[${indice}] (${fila.codigo ?? '¿?'})`
      if (typeof fila.codigo !== 'string' || fila.codigo === '') {
        problemas.push(`${donde}: codigo debe ser texto no vacío`)
      } else if (codigos.has(fila.codigo)) {
        problemas.push(`${donde}: codigo duplicado`)
      }
      codigos.add(fila.codigo)
      for (const [clave, valor] of Object.entries(fila)) {
        if (valor == null) continue
        if (typeof valor === 'string') {
          if (valor.includes(ETIQUETA)) {
            problemas.push(`${donde}: el texto contiene ${ETIQUETA} (delimitador reservado)`)
          }
          continue
        }
        if (DECIMALES4.has(clave)) {
          // La escala EXACTA del Decimal(12,4) del pin: un valor con más de
          // 4 decimales jamás se redondea en silencio — se reporta.
          if (typeof valor !== 'number' || !Number.isFinite(valor) || Number(valor.toFixed(4)) !== valor) {
            problemas.push(`${donde}: ${clave}=${valor} no cabe en Decimal(12,4)`)
          }
        } else if (clave === 'orden') {
          if (!Number.isInteger(valor)) {
            problemas.push(`${donde}: orden=${valor} debe ser entero`)
          }
        } else if (typeof valor !== 'number' || !Number.isInteger(valor)) {
          problemas.push(`${donde}: ${clave}=${valor} inesperado`)
        }
      }
      if (columnas.includes('descripcion') && typeof fila.descripcion !== 'string') {
        problemas.push(`${donde}: falta descripcion`)
      }
    })
  }
  // La integridad de la jerarquía (los huérfanos del cargarBase del original):
  // un hijo sin padre reventaría el FK del DDL — mejor el diagnóstico aquí.
  const padre = (campo, clave, tablaPadre) => {
    const indices = vistas.get(tablaPadre)
    for (const fila of base[campo] ?? []) {
      if (fila[clave] && !indices.has(fila[clave])) {
        problemas.push(`${campo} ${fila.codigo}: su ${clave} «${fila[clave]}» no existe en la semilla`)
      }
    }
  }
  padre('grupos', 'sobreGrupoId', 'SobreGrupo')
  padre('subGrupos', 'grupoId', 'Grupo')
  padre('renglones', 'subGrupoId', 'SubGrupo')
  if (problemas.length) {
    console.error(`✗ la semilla no es válida (${problemas.length} problemas):\n- ${problemas.slice(0, 20).join('\n- ')}`)
    process.exit(1)
  }
  return {
    base,
    version,
    fecha: meta.fecha,
    fuente: meta.fuente ?? '',
    // El SHA-256 del ARCHIVO (el patrón de VersionBase del original: cada
    // versión publicada es identificable por el hash de su paquete).
    sha256: createHash('sha256').update(crudo, 'utf8').digest('hex'),
    renglones: base.renglones.length,
    secciones: base.sobreGrupos.length,
  }
}

// ---------- la forma canónica (el patrón D.3 aplicado al origen) ---------------

/** El ORDEN de las claves de un objeto jsonb renderizado a texto: longitud
 *  primero, bytes después — el orden interno de jsonb en PostgreSQL. */
function ordenJsonb(claves) {
  return [...claves].sort((a, b) => a.length - b.length || (a < b ? -1 : a > b ? 1 : 0))
}

/** Una fila como to_jsonb(fila)::text la renderiza PostgreSQL — la forma
 *  canónica que la verificación compara contra el hash del servidor:
 *  claves ordenadas al estilo jsonb (longitud, luego bytes), separador
 *  «, » y «": » CON espacios (la forma exacta del ::text de jsonb —
 *  comprobada contra el servidor en la depuración de esta sección).
 *  enteros: dígitos planos · Decimal(12,4): CUATRO decimales fijos ·
 *  fecha: ISO sin zona (timestamp(3) a medianoche) · texto: JSON. */
function filaCanonica(fila, columnas, render) {
  const partes = ordenJsonb(columnas).map((col) => `"${col}": ${render(col, fila)}`)
  return `{${partes.join(', ')}}`
}

/** El SHA-256 canónico de UNA tabla: las filas activas ordenadas por codigo
 *  (COLLATE «C» en el servidor, orden de bytes aquí), cada una como
 *  to_jsonb(fila)::text, unidas por saltos de línea — idéntico byte a byte
 *  a la expresión del bloque DO de verificación. */
function hashTabla(filas, columnas, render) {
  const canonico = [...filas]
    .sort((a, b) => (a.codigo < b.codigo ? -1 : a.codigo > b.codigo ? 1 : 0))
    .map((fila) => filaCanonica(fila, columnas, render))
    .join('\n')
  return createHash('sha256').update(canonico, 'utf8').digest('hex')
}

// ---------- la generación del SQL de siembra ----------------------------------

/** El literal SQL de un valor de la semilla (dollar-quote para los textos:
 *  las descripciones del PRECONS traen apóstrofos y comillas de sobra). */
function literal(clave, valor) {
  if (clave === 'activo') return valor ? 'TRUE' : 'FALSE'
  if (clave === 'fecha') return `'${valor} 00:00:00'`
  if (DECIMALES4.has(clave)) return valor == null ? 'NULL' : Number(valor).toFixed(4)
  if (valor == null) return 'NULL'
  if (typeof valor === 'number') return String(valor)
  return `${ETIQUETA}${valor}${ETIQUETA}`
}

/** Las filas de una tabla COMO SE SIEMBRAN: el «orden» de SobreGrupo es el
 *  índice del listado oficial (el convenio del sembrar-neon del original)
 *  y TODAS las filas entran con la versión de la semilla y activas. */
function filasSembradas(filas, tabla, version) {
  const conOrden =
    tabla === 'SobreGrupo' ? filas.map((fila, indice) => ({ ...fila, orden: indice })) : filas
  return conOrden.map((fila) => ({ ...fila, versionBase: version, activo: true }))
}

/** El SQL COMPLETO de la siembra: DDL + transacción de upserts + bajas +
 *  la fila de la versión. Un solo archivo, una sola sesión del prisma. */
function sqlSiembra(semilla) {
  const { base, version } = semilla
  const trozos = [SQL_CATALOGO, 'BEGIN;\n']
  for (const { tabla, campo, columnas } of JERARQUIA) {
    const conOrden = filasSembradas(base[campo], tabla, version)
    // Los codigos en una tabla temporal: la baja de lo desaparecido los
    // consulta sin un NOT IN de 17 mil literales.
    trozos.push(
      `CREATE TEMP TABLE "${tabla}_semilla" (codigo TEXT) ON COMMIT DROP;\n`,
    )
    for (let i = 0; i < conOrden.length; i += 500) {
      const lote = conOrden.slice(i, i + 500)
        .map((fila) => `('${fila.codigo.replaceAll("'", "''")}')`)
        .join(',')
      trozos.push(`INSERT INTO "${tabla}_semilla" VALUES ${lote};\n`)
    }
    // Upserts por lotes de 500 filas: lo idéntico se reescribe igual
    // (idempotencia de estado, regla 10.4 del original).
    const lista = columnas.map((c) => `"${c}"`).join(',')
    const sinPk = columnas.filter((c) => c !== 'codigo')
    const sets = sinPk.map((c) => `"${c}" = EXCLUDED."${c}"`).join(',')
    for (let i = 0; i < conOrden.length; i += 500) {
      const lote = conOrden.slice(i, i + 500)
        .map((fila) => `(${columnas.map((c) => literal(c, fila[c])).join(',')})`)
        .join(',\n')
      trozos.push(
        `INSERT INTO public."${tabla}" (${lista}) VALUES\n${lote}\n` +
          `ON CONFLICT ("codigo") DO UPDATE SET ${sets};\n`,
      )
    }
    trozos.push(
      `UPDATE public."${tabla}" SET "activo" = FALSE, "versionBase" = ${version} ` +
        `WHERE "activo" AND "codigo" NOT IN (SELECT codigo FROM "${tabla}_semilla");\n`,
    )
  }
  // La fila de la versión: SHA-256 del archivo de la semilla, la fecha que
  // la semilla declara, y la descripción con las cuentas (el patrón del
  // original). ON CONFLICT DO NOTHING: el registro de una versión YA
  // publicada es historia, jamás se reescribe.
  trozos.push(
    `INSERT INTO public."VersionBase" ("version", "fecha", "descripcion", "sha256") VALUES\n` +
      `(${version}, '${semilla.fecha} 00:00:00', ` +
      `${ETIQUETA}Carga inicial v${version} · ${semilla.secciones} secciones · ${semilla.renglones} renglones${ETIQUETA}, ` +
      `'${semilla.sha256}')\n` +
      `ON CONFLICT ("version") DO NOTHING;\n`,
  )
  trozos.push('COMMIT;\n')
  return trozos.join('')
}

/** El bloque DO de VERIFICACIÓN (contrato): conteos por tabla, la fila de
 *  la versión con el SHA-256 del archivo, y el hash canónico del contenido
 *  — la MISMA expresión que hashTabla computa de la semilla. Si algo no
 *  cuadra, RAISE con el detalle (la verificación es un contrato, no un
 *  print — el patrón del bootstrap de E.2). */
function sqlVerificacion(semilla) {
  const { base, version, sha256 } = semilla
  const declaraciones = ['  n bigint;', '  h text;', '  v text;']
  const pasos = []
  for (const { tabla, campo, columnas } of JERARQUIA) {
    const conOrden = filasSembradas(base[campo], tabla, version)
    const render = (col, fila) => {
      const valor = fila[col]
      if (col === 'activo') return 'true'
      if (col === 'fecha') return `"${valor}T00:00:00"`
      if (col === 'version') return String(valor)
      if (col === 'sha256') return JSON.stringify(valor)
      if (col === 'descripcion') return JSON.stringify(valor)
      if (DECIMALES4.has(col)) return valor == null ? 'null' : Number(valor).toFixed(4)
      if (typeof valor === 'number') return String(valor)
      return JSON.stringify(valor ?? null)
    }
    const esperado = hashTabla(conOrden, columnas, render)
    declaraciones.push(`  e_${tabla} constant bigint := ${conOrden.length};`, `  h_${tabla} constant text := '${esperado}';`)
    pasos.push(
      `  SELECT count(*) INTO n FROM public."${tabla}" WHERE "activo";\n` +
        `  IF n <> e_${tabla} THEN RAISE EXCEPTION 'verificación: ${tabla} activos = % (esperados %)', n, e_${tabla}; END IF;\n` +
        `  SELECT encode(sha256(convert_to(string_agg(to_jsonb(t)::text, E'\\n' ORDER BY "codigo" COLLATE "C"), 'UTF8')), 'hex')\n` +
        `    INTO h FROM public."${tabla}" t WHERE t."activo";\n` +
        `  IF h <> h_${tabla} THEN RAISE EXCEPTION 'verificación: hash de ${tabla} = % (esperado el de la semilla %)', h, h_${tabla}; END IF;\n`,
    )
  }
  pasos.push(
    `  SELECT "sha256" INTO v FROM public."VersionBase" WHERE "version" = ${version};\n` +
      `  IF v IS NULL THEN RAISE EXCEPTION 'verificación: falta la fila de la versión ${version} en VersionBase'; END IF;\n` +
      `  IF v <> '${sha256}' THEN RAISE EXCEPTION 'verificación: sha256 de la versión ${version} = % (esperado el del archivo de la semilla)', v; END IF;\n`,
  )
  return `DO $verificar$\nDECLARE\n${declaraciones.join('\n')}\nBEGIN\n${pasos.join('')}END\n$verificar$;\n`
}

// ---------- la carga (el camino del operador) ----------------------------------

/** Siembra el catálogo del territorio (los tres pasos de la cabecera) con
 *  la semilla dada. La URL jamás se registra: los pasos la pasan al prisma
 *  por entorno y el registro muestra la forma sin credenciales. */
function cargar(urlBruta, rutaSemilla) {
  // 0. Prerrequisitos con diagnóstico claro (directriz 1).
  if (!existsSync(join(APP, 'node_modules'))) {
    console.error('✗ el vendor no está instalado. Correr antes: node scripts/build.mjs')
    process.exit(1)
  }
  const semilla = leerSemilla(rutaSemilla)
  const url = urlDirecta(urlBruta)
  console.log(`— primera carga del catálogo precons —`)
  console.log(`  · territorio: ${urlParaLog(url)}`)
  console.log(
    `  · semilla: ${rutaSemilla}`,
  )
  console.log(
    `  · versión ${semilla.version} · ${semilla.fecha} · ${semilla.secciones} secciones · ` +
      `${semilla.renglones.toLocaleString('es')} renglones · sha256 ${semilla.sha256.slice(0, 16)}…`,
  )
  if (semilla.fuente) console.log(`  · fuente: ${semilla.fuente}`)

  const tmp = mkdtempSync(join(tmpdir(), 'primera-carga-'))
  try {
    // 1. La siembra (el DDL va en el MISMO archivo: la base queda con las
    //    tablas y el dato en una sola sesión, y re-cargar es idempotente).
    const rutaSiembra = join(tmp, 'siembra.sql')
    writeFileSync(rutaSiembra, sqlSiembra(semilla))
    sql(rutaSiembra, url, 'siembra: DDL + upserts por codigo + bajas + la fila de la versión')

    // 2. La verificación como CONTRATO: conteos y SHA-256 contra la base
    //    VIVA — cualquier descuadre revienta con el detalle.
    const rutaVerificar = join(tmp, 'verificar.sql')
    writeFileSync(rutaVerificar, sqlVerificacion(semilla))
    sql(rutaVerificar, url, 'verificación: conteos y SHA-256 de la semilla (cualquier descuadre revienta)')
  } finally {
    rmSync(tmp, { recursive: true, force: true })
  }

  console.log(`\n— catálogo del territorio listo —`)
  for (const { tabla, campo } of JERARQUIA) {
    console.log(`  · ${tabla}: ${semilla.base[campo].length.toLocaleString('es')} activos`)
  }
  console.log(
    `  · VersionBase v${semilla.version} con el SHA-256 del archivo de la semilla (auditoría)`,
  )
  console.log(
    `  · re-cargar es idempotente: los upserts reescriben lo idéntico y las bajas no encuentran a nadie`,
  )
  console.log(
    `  · los PC del territorio reciben el catálogo con su PRIMERA corrida del sync (todo desde el epoch)`,
  )
}

// ---------- auto-prueba (la corre la CI: red ninguna, semilla REAL) -------------

/** Puerto TCP libre en 127.0.0.1 (el mismo mecanismo del bootstrap). */
async function puertoLibre() {
  const { createServer } = await import('node:net')
  return new Promise((resolver, rechazar) => {
    const oyente = createServer()
    oyente.once('error', rechazar)
    oyente.listen(0, '127.0.0.1', () => {
      const puerto = oyente.address().port
      oyente.close(() => resolver(puerto))
    }
    )
  })
}

/** Localiza binarios de PostgreSQL (mismo orden que el bootstrap de E.2). */
function localizarPostgres() {
  if (process.env.PG_BINARIOS && existsSync(join(process.env.PG_BINARIOS, 'initdb'))) {
    return process.env.PG_BINARIOS
  }
  try {
    execFileSync('initdb', ['--version'], { encoding: 'utf8' })
    return ''
  } catch {
    /* sigue el orden de búsqueda */
  }
  const candidatos = []
  const bases = ['/usr/lib/postgresql', `${process.env.HOME}/.herramientas`]
  for (const base of bases) {
    let entradas
    try {
      entradas = readdirSync(base)
    } catch {
      continue
    }
    for (const entrada of entradas) {
      const bin = join(base, entrada, 'bin')
      if (existsSync(join(bin, 'initdb'))) candidatos.push(bin)
    }
  }
  candidatos.sort()
  return candidatos.pop() ?? null
}

async function autoPrueba() {
  console.log('— auto-prueba de la primera carga: PG efímero, la SEMILLA REAL del pin, sin red ni credenciales —')
  const pg = localizarPostgres()
  if (!pg) {
    console.error('✗ no se hallaron binarios de PostgreSQL (PG_BINARIOS, PATH, /usr/lib/postgresql/*, ~/.herramientas/pg*/bin)')
    process.exit(1)
  }
  const pgBin = (nombre) => (pg ? join(pg, nombre) : nombre)
  if (!existsSync(SEMILLA_POR_OMISION)) {
    console.error(`✗ falta la semilla empaquetada del pin (${SEMILLA_POR_OMISION}). Correr antes: node scripts/build.mjs`)
    process.exit(1)
  }

  // Clúster efímero (el patrón del bootstrap): confianza local, 127.0.0.1,
  // socket dentro del propio clúster, se destruye al final.
  const PUERTO = await puertoLibre()
  const clúster = mkdtempSync(join(tmpdir(), 'primera-carga-pg-'))
  try {
    execFileSync(pgBin('initdb'), ['-D', clúster, '-U', 'suite', '--auth=trust', '-E', 'UTF8'], {
      stdio: 'ignore',
    })
    execFileSync(
      pgBin('pg_ctl'),
      [
        '-D', clúster,
        '-o', `-p ${PUERTO} -c listen_addresses=127.0.0.1 -c unix_socket_directories=${clúster}`,
        '-w', '-t', '30',
        'start',
      ],
      { stdio: 'ignore' },
    )
    console.log(`  · clúster efímero arriba (puerto ${PUERTO}) — hace de territorio`)

    // La carga con la semilla REAL (el camino del operador entero: validación,
    // DDL, siembra y verificación por contrato)…
    const url = `postgresql://suite@127.0.0.1:${PUERTO}/postgres`
    cargar(url, SEMILLA_POR_OMISION)
    // …y OTRA VEZ: la idempotencia de estado es parte del contrato.
    console.log('\n— segunda corrida (la idempotencia de estado es parte del contrato) —')
    cargar(url, SEMILLA_POR_OMISION)
    console.log('\n✓ auto-prueba completa: la primera carga funciona con la semilla real y es idempotente')
  } finally {
    try {
      execFileSync(pgBin('pg_ctl'), ['-D', clúster, '-m', 'immediate', 'stop'], { stdio: 'ignore' })
    } catch {
      /* el clúster se borra igual debajo */
    }
    rmSync(clúster, { recursive: true, force: true })
  }
}

// ---------- cierre --------------------------------------------------------------

if (PRUEBA) {
  autoPrueba().catch((fallo) => {
    console.error(`✗ la auto-prueba falló: ${fallo.message}`)
    process.exit(1)
  })
} else {
  cargar(urlArg, semillaArg || SEMILLA_POR_OMISION)
}
