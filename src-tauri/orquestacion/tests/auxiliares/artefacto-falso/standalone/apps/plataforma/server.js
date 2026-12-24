// =============================================================================
// SERVIDOR FALSO DEL ARTEFACTO — fixture de las pruebas de contrato (PC-F-C.2)
// =============================================================================
// QUÉ HACE: imita la ÚNICA superficie del artefacto real que el contrato del
// sidecar (PC-F-B.4) observa: un servidor Node que escucha en el PORT del
// entorno, en 127.0.0.1, y responde 200 {"ok":true} en /gestion/api/health
// (la ruta pública de salud del shell — hallazgo sesión 33 del original: no
// toca la base). Todo lo demás responde 404: nada de lógica de la suite aquí.
//
// POR QUÉ: las pruebas de contrato de la orquestación (contrato-sidecar.rs)
// validan la línea máquina SIDECAR_LISTO, el apagado limpio por cierre de
// stdin y los códigos de salida CONTRA EL SIDECAR REAL (sidecar/sidecar.mjs),
// pero sin el artefacto real de 128,9 MiB que exige pnpm install + next build:
// este fixture tiene la forma exacta que artefacto.mjs valida (MANIFEST.json +
// standalone/apps/plataforma/server.js — layout de monorepo pnpm, lección de
// la bitácora sesión 3) y se inyecta por CONSTRUHUB_ARTEFACTO, la puerta que
// el propio sidecar documenta para pruebas contra un artefacto concreto.
//
// CONVENCIONES DE LA SUITE que respeta:
//   - ADR-0002: HOSTNAME/PORT por entorno, escucha SOLO en 127.0.0.1.
//   - Mismo ritmo de apagado que el servidor real: SIGTERM → cerrar → salir 0
//     (el sidecar espera hasta 5 s antes de SIGKILL — aquí sobra).
//   - Sin dependencias: Node pelado, CommonJS (el server.js real de Next
//     también lo es).
// =============================================================================
const http = require('http')

const puerto = Number(process.env.PORT ?? 0)
const host = process.env.HOSTNAME ?? '127.0.0.1'

const servidor = http.createServer((peticion, respuesta) => {
  if (peticion.url === '/gestion/api/health') {
    respuesta.writeHead(200, { 'content-type': 'application/json' })
    respuesta.end('{"ok":true}')
    return
  }
  respuesta.writeHead(404, { 'content-type': 'text/plain; charset=utf-8' })
  respuesta.end('artefacto falso: solo /gestion/api/health')
})

// Apagado limpio: SIGTERM → cerrar el servidor → salir 0 (contrato del hijo
// que el sidecar espera: sin este ritmo, su guarda de 5 s tiraría de SIGKILL).
process.on('SIGTERM', () => {
  servidor.close(() => process.exit(0))
})

servidor.listen(puerto, host, () => {
  console.log(`falso> escuchando en http://${host}:${puerto} (solo /gestion/api/health)`)
})
