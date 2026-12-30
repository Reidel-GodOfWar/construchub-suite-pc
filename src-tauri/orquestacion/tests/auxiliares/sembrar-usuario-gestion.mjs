#!/usr/bin/env node
// =============================================================================
// SEMBRAR USUARIO DE GESTIÓN — auxiliar de la prueba de PC-F-D.4
// =============================================================================
// QUÉ HACE: siembra el PRIMER usuario del módulo gestión (la pila legada
// de ConstrucHub: PIN + JWT, tabla construchub."Usuario") en la base de
// un territorio recién nacido — la prueba de aceptación de los adjuntos
// necesita INICIAR SESIÓN en /gestion (login con usuarioId + PIN) para
// recorrer el flujo real del criterio: login → alta de obra → foto.
//
// POR QUÉ un auxiliar Node y no SQL directo de la prueba: el PIN se
// guarda con BCRYPT (infraestructura/auth/index.ts del pin) — el hash
// lo produce la MISMA librería del original (bcryptjs, dependencia
// directa de apps/plataforma) y el INSERT corre por el prisma del
// vendor («db execute», su CLI directo). La prueba Rust no reimplementa
// ni el hash ni el dialecto: pide a Node lo que ya vive en Node (el
// mismo patrón del generador de la semilla, PC-F-D.2).
//
// LA VERIFICACIÓN ES EL LOGIN: este auxiliar no consulta nada — la
// prueba inicia sesión con el PIN sembrado y el servidor del pin es
// quien verifica el bcrypt (si el hash o la fila estuvieran mal, el
// login responde 401 y la prueba lo caza con el diagnóstico completo).
//
// MODO DE USO (lo llama la prueba, no el usuario):
//   node sembrar-usuario-gestion.mjs <app-del-vendor> <pg-url> <id> <nombre> <pin>
//   exit 0 = sembrado · 1 = fallo (diagnóstico a stderr)
// =============================================================================
import { createRequire } from 'node:module'
import { execFileSync } from 'node:child_process'
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

const [appVendor, pgUrl, id, nombre, pin] = process.argv.slice(2)
if (!appVendor || !pgUrl || !id || !nombre || !pin) {
  console.error('Uso: node sembrar-usuario-gestion.mjs <app-del-vendor> <pg-url> <id> <nombre> <pin>')
  process.exit(1)
}

// bcryptjs resuelve DESDE el vendor (dependencia directa de apps/plataforma
// bajo pnpm: createRequire anclado a SU package.json — jamás del entorno).
const req = createRequire(join(appVendor, 'package.json'))
const bcrypt = req('bcryptjs')

/** Escapa la comilla simple para el SQL literal (defensivo: los valores
 *  de la prueba son fijos, pero el camino es el canónico). */
const lit = (valor) => `'${String(valor).replaceAll("'", "''")}'`

try {
  // El hash del PIN: la MISMA librería y el MISMO costo que el login del
  // original verificará (bcrypt.compare en infraestructura/auth).
  const hash = bcrypt.hashSync(pin, 10)

  // El INSERT (SQL plano por el prisma del vendor): el rol DUEÑO del
  // primer usuario, activo, con el hash. Los nombres de columna van
  // entrecomillados tal cual el pin los creó (camelCase físico).
  const sql =
    `INSERT INTO construchub."Usuario" ("id", "nombre", "pinHash", "rol", "activo", "createdAt", "updatedAt") ` +
    `VALUES (${lit(id)}, ${lit(nombre)}, ${lit(hash)}, 'DUEÑO', true, NOW(), NOW());`

  const tmp = mkdtempSync(join(tmpdir(), 'sembrar-gestion-'))
  try {
    const rutaSql = join(tmp, 'sembrar.sql')
    writeFileSync(rutaSql, sql)
    // «db execute» del prisma del vendor: su CLI directo (cwd = la app).
    // Prisma 7 lee la URL del prisma.config.ts del pin, que a su vez la
    // toma del ENTORNO (DATABASE_URL) — jamás por argumento (lo cobró la
    // primera corrida: --url ya no existe). Nada de clientes propios ni
    // dependencias nuevas (el motor de la prueba sigue std puro).
    execFileSync(
      'pnpm',
      ['exec', 'prisma', 'db', 'execute', '--file', rutaSql],
      {
        cwd: appVendor,
        env: { ...process.env, DATABASE_URL: pgUrl },
        stdio: 'ignore',
      },
    )
  } finally {
    rmSync(tmp, { recursive: true, force: true })
  }
  console.log(`[sembrar-gestion] usuario «${nombre}» (${id}) sembrado con PIN de prueba`)
} catch (fallo) {
  console.error(`[sembrar-gestion] FALLÓ: ${fallo.message}`)
  process.exit(1)
}
