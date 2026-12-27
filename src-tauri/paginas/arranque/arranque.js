// =============================================================================
// ARRANQUE — lógica de la página de arranque (PC-F-C.4)
// =============================================================================
// QUÉ HACE: pinta el TERRITORIO que está arrancando — el nombre del perfil
// ACTIVO de perfiles.json (IPC `perfiles_listar`, el comando existente de
// C.3: cero comandos nuevos por esta línea).
// POR QUÉ: la bitácora de la sesión 8 lo dejó anotado para C.4 («la página
// de arranque podría mostrar el TERRITORIO que está arrancando — se dejó
// para C.4 para no mezclar superficies»): el usuario que conmuta de
// territorio necesita ver CONFIRMACIÓN de con cuál base está arrancando la
// suite — el aislamiento por territorio (ADR-0003) se vuelve visible.
// POR QUÉ calla los errores a propósito: si el registro de perfiles no se
// puede leer, esa lectura falla y esa clase de fallo tiene SU página
// (fallo-perfiles); la página de arranque no es quien diagnostique — y el
// conmutador que la navega ya viene de diagnosticar. La línea simplemente
// no aparece.
// CONVENCIÓN: ES module pelado; cero estilos inline (la CSP de
// tauri.conf.json solo permite assets locales — 'self'); español de Cuba.
// =============================================================================
"use strict";

/** El puente IPC de Tauri (conGlobalTauri — solo páginas locales). */
const tauri = window.__TAURI__.core;

/** Pinta «Territorio: …» con el perfil activo — solo si hay uno. */
async function pintarTerritorio() {
  try {
    const perfiles = await tauri.invoke("perfiles_listar");
    const activo = perfiles.find((perfil) => perfil.activo);
    if (!activo) {
      return; // sin activo no hay línea: el asistente de primer uso decide
    }
    const linea = document.getElementById("territorio");
    if (linea) {
      linea.textContent = `Territorio: ${activo.nombre}`;
      linea.hidden = false;
    }
  } catch (fallo) {
    // Sin registro legible no hay territorio que anunciar: la página queda
    // como estaba (el fallo del registro tiene SU página de diagnóstico).
    console.debug("arranque: sin perfiles legibles", fallo);
  }
}

pintarTerritorio();
