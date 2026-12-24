#!/usr/bin/env node
// =============================================================================
// SIDECAR FALSO — modos de fallo deterministas para la prueba de contrato (PC-F-C.2)
// =============================================================================
// QUÉ HACE: imita SOLO los modos que el sidecar real (sidecar/sidecar.mjs) no
// puede representar de forma determinista en una prueba:
//
//   colgar            imprime una línea humana y vive para siempre — jamás
//                     emite SIDECAR_LISTO (para probar el TOPE de arranque y
//                     la CANCELACIÓN del orquestador).
//   morir-tras-listo  emite la línea máquina con la URL pedida y a los 200 ms
//                     muere solo con código 3 (para probar que el orquestador
//                     OBSERVA la muerte de un runtime ya listo — la puerta de
//                     diagnóstico de PC-F-C.4).
//
// POR QUÉ fixture aparte: la prueba de contrato usa el SIDECAR REAL con el
// artefacto falso para el camino feliz y el fallo de arranque (máxima
// fidelidad del contrato sellado en B.4); solo estos dos modos necesitan un
// actor que falle EXACTAMENTE cuando la prueba lo pide.
//
// CONVENCIONES: la línea máquina es la misma del contrato
// («SIDECAR_LISTO http://127.0.0.1:<puerto>»); el resto del registro es
// humano. Sin dependencias: Node pelado.
// =============================================================================
const modo = process.argv[2] ?? 'colgar'

if (modo === 'colgar') {
  console.log('· falso: colgado a propósito — jamás emitiré SIDECAR_LISTO')
  // Vigilar stdin como el sidecar real: el EOF es la señal de apagado limpio
  // (código 0). Defensivo en este modo: quien corta primero aquí es el tope
  // o la cancelación del orquestador (kill).
  process.stdin.resume()
  process.stdin.on('end', () => process.exit(0))
  process.stdin.on('close', () => process.exit(0))
  setInterval(() => {}, 1 << 30) // vivo para siempre hasta que alguien decida
} else if (modo === 'morir-tras-listo') {
  const url = process.argv[3] ?? 'http://127.0.0.1:45678'
  console.log('· falso: emitiendo la línea del contrato y muriendo solo (código 3)')
  console.log(`SIDECAR_LISTO ${url}`)
  setTimeout(() => process.exit(3), 200)
} else {
  console.error(`modo desconocido: ${modo}`)
  process.exit(2)
}
