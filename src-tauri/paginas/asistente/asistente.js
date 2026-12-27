// =============================================================================
// ASISTENTE DE PRIMER USO — lógica de la página (PC-F-C.3)
// =============================================================================
// QUÉ HACE: conecta el formulario del asistente con la cáscara: da de alta el
// territorio inicial (perfiles_alta) y dispara la primera conmutación del
// runtime (runtime_conmutar) — al volver, la página navega a la de arranque
// y el runtime apunta la WebView a la suite cuando SIDECAR_LISTO llegue.
//
// POR QUÉ los comandos de un solo paso y no un «instalador»: alta de
// territorio es DATO (perfiles.json — ADR-0003 regla 4); la cáscara ya sabe
// arrancar el runtime del perfil activo (su conmutación inicial es el MISMO
// camino que usará el segundo territorio). El botón «Crear y activar» es el
// flujo completo del asistente: crear → activar → arrancar.
//
// POR QUÉ window.__TAURI__.core: las páginas de la cáscara son estáticas
// (sin bundler) — conGlobalTauri de tauri.conf.json expone el puente IPC a
// las páginas LOCALES; la guarda de origen de los comandos (comandos.rs)
// rechaza cualquier llamada que venga de la suite servida en 127.0.0.1.
//
// CONVENCIÓN: nada de librerías ni módulos: ES module pelado con async/await
// (Node 26 es el motor de la WebView2 del producto — la sintaxis sobra).
// Español de Cuba en todo lo visible. Cero estilos inline (la CSP).
// =============================================================================
"use strict";

/** El puente IPC de Tauri (conGlobalTauri — solo páginas locales). */
const tauri = window.__TAURI__.core;

/** Referencias de la forma y sus mensajes (una sola vez, al cargar). */
const forma = document.getElementById("forma-asistente");
const boton = document.getElementById("boton");
const error = document.getElementById("error");
const nota = document.getElementById("nota");

/** Muestra el error de la cáscara (String en español) y re-habilita el botón. */
function fallar(mensaje) {
  error.textContent = mensaje;
  error.hidden = false;
  nota.textContent = "";
  boton.disabled = false;
}

/** Da de alta el territorio inicial y arranca el runtime del perfil nuevo. */
async function crearYActivar(evento) {
  // Sin evento.submit clásico: la forma jamás navega sola (la CSP de
  // tauri.conf.json tampoco dejaría un objetivo externo).
  evento.preventDefault();
  const nombre = forma.nombre.value.trim();
  const url = forma.url.value.trim();
  const neon = forma.neon.value.trim();
  if (!nombre || !url) {
    return fallar("El nombre del territorio y la URL de su base local no pueden quedar vacíos.");
  }

  // El botón se clava mientras la cáscara trabaja: sin doble clic, sin forma
  // que se reenvíe — el alta es una sola, con la misma disciplina atómica
  // de perfiles.json (escritura tmp+rename).
  boton.disabled = true;
  error.hidden = true;
  nota.textContent = "Creando el territorio y preparando su runtime local…";
  try {
    // Alta = crear y ACTIVAR (el flujo del asistente); el endpoint Neon
    // viaja vacío si el usuario no lo vinculó (None en la cáscara).
    await tauri.invoke("perfiles_alta", { nombre, url, neon });
    // La conmutación detiene (nada, aún) y arranca con el perfil ACTIVO.
    await tauri.invoke("runtime_conmutar");
    // La pantalla de arranque toma el relevo mientras el runtime se prepara:
    // navegación RELATIVA (mismo origen local de la cáscara, jamás absoluta).
    window.location.assign("../arranque/index.html");
  } catch (fallo) {
    // El diagnóstico de la cáscara llega en español (directriz 1) — tal cual.
    fallar(String(fallo));
  }
}

forma.addEventListener("submit", crearYActivar);
