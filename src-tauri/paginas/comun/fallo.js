// =============================================================================
// PÁGINAS DE ESTADO Y DIAGNÓSTICO — lógica compartida (PC-F-C.4)
// =============================================================================
// QUÉ HACE: el comportamiento común de las CUATRO páginas de fallo de la
// cáscara (fallo-arranque, fallo-base, fallo-perfiles, fallo-muerte):
//
//   - PINTAR el diagnóstico que la cáscara guardó al fallar (IPC
//     `diagnostico_leer`): territorio, código de salida (la muerte), el
//     detalle íntegro del motor y las últimas líneas del registro del
//     runtime cuando las hay.
//   - REINTENTAR el arranque (IPC `runtime_conmutar`, el mismo camino de
//     conmutación de C.3: detener → releer perfiles.json → arrancar) y
//     navegar a la página de arranque, que es la superficie de espera.
//   - TERRITORIOS…: navegación directa a la página de territorios — no
//     necesita IPC alguno, es una página local hermana.
//
// POR QUÉ el diagnóstico llega por IPC y no por la URL: las páginas de la
// cáscara son estáticas (sin parámetros, sin inline, CSP 'self' — igual que
// arranque/asistente/territorios); el dato vive en el estado de la cáscara
// y la página lo pide al cargar. Quien lo guarda es quien falla (el hilo de
// arranque, la lectura del registro de perfiles o el vigía de muerte), y
// cada intento de arranque NUEVO lo limpia: el diagnóstico pintado siempre
// es el del fallo vigente.
//
// POR QUÉ window.__TAURI__.core: mismo patrón de territorios.js (C.3) —
// withGlobalTauri expone el puente a las páginas LOCALES; la guarda de
// origen de los comandos (comandos.rs) rechaza cualquier llamada que venga
// de la suite servida en 127.0.0.1.
//
// CONVENCIÓN: ES module pelado con async/await; cero estilos inline (la
// CSP); español de Cuba en todo lo visible; los elementos que falten en una
// página concreta (p. ej. «Territorios…» no está en fallo-perfiles) se
// detectan por la referencia nula y se omiten sin errores.
// =============================================================================
"use strict";

/** El puente IPC de Tauri (conGlobalTauri — solo páginas locales). */
const tauri = window.__TAURI__.core;

/** Referencias de la página (una sola vez, al cargar; las que falten en la
 *  página concreta quedan en null y sus ramales se omiten). */
const territorio = document.getElementById("territorio");
const codigo = document.getElementById("codigo");
const detalle = document.getElementById("detalle");
const registro = document.getElementById("registro");
const rotuloRegistro = document.getElementById("rotulo-registro");
const reintentar = document.getElementById("reintentar");
const territorios = document.getElementById("territorios");
const nota = document.getElementById("nota");

/** Pinta el diagnóstico guardado: territorio, código, detalle y registro —
 *  cada pieza solo si el diagnóstico la trae (las páginas son la MISMA
 *  superficie con datos distintos). Sin diagnóstico guardado (None) la caja
 *  avisa: ocurrirá tras un reintento en marcha (el arranque nuevo limpia el
 *  diagnóstico) o navegando a mano antes del primer fallo. */
async function pintarDiagnostico() {
  try {
    const diagnostico = await tauri.invoke("diagnostico_leer");
    if (!diagnostico) {
      if (detalle) {
        detalle.textContent =
          "No hay diagnóstico guardado: se limpia con cada arranque en marcha. Si la suite está \
arrancando, la página de arranque tomará el relevo.";
      }
      return;
    }
    if (territorio && diagnostico.territorio) {
      territorio.textContent = `Territorio: ${diagnostico.territorio}`;
      territorio.hidden = false;
    }
    if (codigo && typeof diagnostico.codigo === "number") {
      codigo.textContent = `Código de salida del runtime: ${diagnostico.codigo}`;
      codigo.hidden = false;
    }
    if (detalle) {
      detalle.textContent = diagnostico.detalle;
    }
    if (registro && Array.isArray(diagnostico.registro) && diagnostico.registro.length > 0) {
      registro.textContent = diagnostico.registro.join("\n");
      registro.hidden = false;
      if (rotuloRegistro) rotuloRegistro.hidden = false;
    }
  } catch (fallo) {
    // El IPC falló (p. ej. invocado desde un origen no local — no debería
    // pasar en la cáscara): el mensaje queda en la caja del diagnóstico.
    if (detalle) {
      detalle.textContent = String(fallo);
    }
  }
}

/** Reintenta el arranque con el perfil ACTIVO (runtime_conmutar: detener →
 *  releer perfiles.json del disco → arrancar) y toma la página de arranque
 *  como superficie de espera — exactamente el flujo de conmutación de la
 *  página de territorios (C.3), reutilizado para la recuperación. */
async function reintentarElArranque() {
  if (nota) {
    nota.textContent = "Releyendo el registro de territorios y arrancando el runtime…";
  }
  if (reintentar) reintentar.disabled = true;
  try {
    await tauri.invoke("runtime_conmutar");
    window.location.assign("../arranque/index.html");
  } catch (fallo) {
    if (nota) nota.textContent = "";
    if (reintentar) reintentar.disabled = false;
    if (detalle) {
      detalle.textContent = String(fallo);
    }
  }
}

// El botón de territorios existe solo en las páginas donde el registro de
// perfiles es legible (en fallo-perfiles el propio registro está dañado: esa
// página no ofrece el salto).
if (territorios) {
  territorios.addEventListener("click", () => {
    window.location.assign("../territorios/index.html");
  });
}
if (reintentar) {
  reintentar.addEventListener("click", reintentarElArranque);
}

// Carga inicial: pintar el diagnóstico vigente.
pintarDiagnostico();
