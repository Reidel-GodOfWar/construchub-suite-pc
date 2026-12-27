// =============================================================================
// NOVEDADES — lógica de la vista «Novedades» (PC-F-C.5)
// =============================================================================
// QUÉ HACE: pinta el historial de versiones del CHANGELOG del repo tal como
// se lo entrega el comando IPC `novedades_leer` (el MOTOR ya lo analizó
// Keep-a-Changelog y despojó la decoración de Markdown — ver
// orquestacion/src/novedades.rs):
//
//   - Una TARJETA por versión (la más reciente primero, el orden del
//     archivo): identificador + fecha; «Sin publicar» lleva la banda ámbar
//     plena — es la versión que el usuario está usando.
//   - Dentro de cada tarjeta, una lista por sección («Agregado»,
//     «Cambiado», …) con sus entradas; los saltos de línea de las
//     subviñetas («· …») se respetan (pre-line en el CSS).
//   - «Volver a la suite» (runtime_url): navegación directa al runtime
//     vivo si lo hay — sin reiniciar nada, el mismo patrón de territorios.
//
// POR QUÉ el historial llega por IPC y no horneado en el HTML: la página es
// ESTÁTICA (cero inline, CSP 'self' — mismo canon que arranque/asistente/
// territorios/fallo-*); el dato vive en el BINARIO (include_str! del motor,
// la decisión de empaquetado de la sección) y la página lo pide al cargar:
// cada binario reconstruido trae su CHANGELOG de fábrica, sin editar HTML.
//
// POR QUÉ window.__TAURI__.core: mismo patrón de territorios.js (C.3) —
// withGlobalTauri expone el puente a las páginas LOCALES; la guarda de
// origen de los comandos (comandos.rs) rechaza cualquier llamada que venga
// de la suite servida en 127.0.0.1.
//
// CONVENCIÓN: ES module pelado con async/await; cero estilos inline (la
// CSP); español de Cuba en todo lo visible; el DOM se arma con createElement
// — el contenido del CHANGELOG es TEXTO, jamás markup que inyectar
// (textContent, no innerHTML: la vista pinta datos, no HTML de nadie).
// =============================================================================
"use strict";

/** El puente IPC de Tauri (conGlobalTauri — solo páginas locales). */
const tauri = window.__TAURI__.core;

/** Referencias de la página (una sola vez, al cargar). */
const historial = document.getElementById("historial");
const volver = document.getElementById("volver");

/** La fecha cruda del CHANGELOG tal cual («2026-12-24»): no se reformatea —
 *  el dato que viaja es el del documento, que es lo que la vista promete
 *  pintar (y el mismo formato que soporte técnico lee en el repo). */
function encabezadoVersion(version) {
  const cabecera = document.createElement("header");
  cabecera.className = "novedades-version-cabecera";

  const titulo = document.createElement("h2");
  titulo.className = "novedades-version-titulo";
  titulo.textContent = version.version;
  cabecera.append(titulo);

  if (version.fecha) {
    const fecha = document.createElement("span");
    fecha.className = "novedades-version-fecha";
    fecha.textContent = version.fecha;
    cabecera.append(fecha);
  }
  return cabecera;
}

/** La lista de entradas de una sección: <li> por entrada, texto plano con
 *  las subviñetas respetadas (el CSS las pinta con pre-line). */
function listaEntradas(seccion) {
  const entradas = document.createElement("ul");
  entradas.className = "novedades-entradas";
  for (const entrada of seccion.entradas) {
    const item = document.createElement("li");
    item.className = "novedades-entrada";
    item.textContent = entrada;
    entradas.append(item);
  }
  return entradas;
}

/** La TARJETA de una versión: encabezado (ident + fecha) y, sección a
 *  sección, su nombre y sus entradas — la forma del patrón changelog.ts del
 *  módulo Control de Obra del original (versión + fecha + novedades). */
function tarjetaVersion(version) {
  const tarjeta = document.createElement("section");
  tarjeta.className = "novedades-version";
  if (version.version === "Sin publicar") {
    tarjeta.classList.add("novedades-version-vigente");
  }
  tarjeta.append(encabezadoVersion(version));

  for (const seccion of version.secciones) {
    const nombre = document.createElement("h3");
    nombre.className = "novedades-seccion";
    nombre.textContent = seccion.nombre;
    tarjeta.append(nombre, listaEntradas(seccion));
  }
  return tarjeta;
}

/** Pinta el historial completo que devuelve la cáscara: la versión más
 *  reciente arriba (el orden del CHANGELOG). */
async function pintarHistorial() {
  try {
    const versiones = await tauri.invoke("novedades_leer");
    historial.replaceChildren();
    if (!Array.isArray(versiones) || versiones.length === 0) {
      const aviso = document.createElement("p");
      aviso.className = "novedades-cargando";
      aviso.textContent =
        "El historial llegó vacío: algo raro pasa con el CHANGELOG del binario — " +
        "repórtelo a soporte con esta pantalla a la vista.";
      historial.append(aviso);
      return;
    }
    for (const version of versiones) {
      historial.append(tarjetaVersion(version));
    }
  } catch (fallo) {
    // El IPC falló (p. ej. invocado desde un origen no local — no debería
    // pasar en la cáscara): el mensaje queda a la vista, mismo canon de
    // las páginas de fallo.
    historial.replaceChildren();
    const error = document.createElement("p");
    error.className = "novedades-error";
    error.textContent = String(fallo);
    historial.append(error);
  }
}

/** «Volver a la suite»: navegación directa al runtime vivo si lo hay. */
async function volverALaSuite() {
  try {
    const url = await tauri.invoke("runtime_url");
    if (url) {
      window.location.assign(url);
    } else {
      const nota = document.createElement("p");
      nota.className = "novedades-cargando";
      nota.textContent =
        "El runtime local no está corriendo: active un territorio y arranque de nuevo.";
      historial.prepend(nota);
    }
  } catch (fallo) {
    const error = document.createElement("p");
    error.className = "novedades-error";
    error.textContent = String(fallo);
    historial.prepend(error);
  }
}

volver.addEventListener("click", volverALaSuite);

// Carga inicial: pintar el historial del binario.
pintarHistorial();
