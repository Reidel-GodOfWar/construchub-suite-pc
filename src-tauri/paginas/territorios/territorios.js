// =============================================================================
// TERRITORIOS — lógica de la página de perfiles (PC-F-C.3)
// =============================================================================
// QUÉ HACE: el panel territorial del ADR-0003 en manos del usuario:
//
//   - LISTAR   los perfiles de perfiles.json (perfiles_listar) y pintarlos.
//   - ACTIVAR un territorio existente (perfiles_activar) y conmutar el
//              runtime (runtime_conmutar): detener el actual y arrancar con
//              la URL del perfil recién activo — REINICIO, no intercambio
//              en caliente (aislamiento por territorio).
//   - DAR DE ALTA un territorio nuevo (perfiles_alta) y conmutar igual: así
//              entrará «Cayo Largo del Sur» mañana, sin cambios de código.
//   - VOLVER a la suite (runtime_url): si el runtime vive, navegación directa
//              — sin reiniciar nada.
//
// POR QUÉ al conmutar se navega a la página de ARRANQUE: el runtime tarda
// unos segundos (PG → migraciones → sidecar → salud) y la pantalla de
// arranque ES la superficie de espera de la cáscara desde C.1; la WebView
// apunta sola a la suite cuando SIDECAR_LISTO llegue. Navegación RELATIVA:
// mismo origen local de la cáscara, jamás una URL absoluta de plataforma.
//
// POR QUÉ window.__TAURI__.core: las páginas de la cáscara son estáticas
// (sin bundler) — conGlobalTauri expone el puente IPC a las páginas
// LOCALES; la guarda de origen de los comandos (comandos.rs) rechaza
// cualquier llamada que venga de la suite servida en 127.0.0.1.
//
// CONVENCIÓN: ES module pelado con async/await; la tabla se repinta entera
// tras cada operación (estado simple de mantener). Español de Cuba en todo
// lo visible. Cero estilos inline (la CSP).
// =============================================================================
"use strict";

/** El puente IPC de Tauri (conGlobalTauri — solo páginas locales). */
const tauri = window.__TAURI__.core;

/** Referencias de la página (una sola vez, al cargar). */
const lista = document.getElementById("lista");
const forma = document.getElementById("forma-territorios");
const boton = document.getElementById("boton");
const error = document.getElementById("error");
const nota = document.getElementById("nota");
const volver = document.getElementById("volver");

/** Celda con el nombre del territorio y su id de perfil debajo. */
function celdaNombre(perfil) {
  const celda = document.createElement("td");
  const nombre = document.createElement("span");
  nombre.className = "territorios-nombre";
  nombre.textContent = perfil.nombre;
  const id = document.createElement("span");
  id.className = "territorios-id";
  id.textContent = perfil.id;
  celda.append(nombre, id);
  return celda;
}

/** Fila de un perfil: nombre+id · base (ya enmudecida por la cáscara) ·
 *  Neon · estado · acción de activar. */
function filaPerfil(perfil) {
  const fila = document.createElement("tr");
  if (perfil.activo) fila.className = "territorios-fila-activa";

  fila.append(celdaNombre(perfil));

  const base = document.createElement("td");
  base.className = "territorios-url";
  base.textContent = perfil.url;
  fila.append(base);

  const neon = document.createElement("td");
  neon.className = "territorios-neon";
  neon.textContent = perfil.neon ? "vinculado" : "—";
  fila.append(neon);

  const estado = document.createElement("td");
  if (perfil.activo) {
    const activo = document.createElement("span");
    activo.className = "territorios-activo";
    activo.textContent = "activo";
    estado.append(activo);
  } else {
    estado.textContent = "inactivo";
  }
  fila.append(estado);

  // El botón de activar: la CONMUTACIÓN completa (activar el perfil en el
  // registro + reiniciar el runtime con su base) en un solo gesto.
  const accion = document.createElement("td");
  if (!perfil.activo) {
    const botonActivar = document.createElement("button");
    botonActivar.type = "button";
    botonActivar.className = "territorios-activar";
    botonActivar.textContent = "Activar y reiniciar";
    botonActivar.addEventListener("click", () => conmutar(perfil, botonActivar));
    accion.append(botonActivar);
  }
  fila.append(accion);
  return fila;
}

/** Repinta la tabla completa con el registro que devuelve la cáscara. */
async function pintarLista() {
  lista.replaceChildren();
  const vacio = document.createElement("tr");
  const celda = document.createElement("td");
  celda.colSpan = 5;
  celda.className = "territorios-vacio";
  celda.textContent = "Cargando los perfiles…";
  vacio.append(celda);
  lista.append(vacio);

  try {
    const perfiles = await tauri.invoke("perfiles_listar");
    lista.replaceChildren();
    if (perfiles.length === 0) {
      const sinPerfiles = document.createElement("tr");
      const celdaVacia = document.createElement("td");
      celdaVacia.colSpan = 5;
      celdaVacia.className = "territorios-vacio";
      celdaVacia.textContent =
        "Todavía no hay territorios: dé de alta el primero con la forma de abajo.";
      sinPerfiles.append(celdaVacia);
      lista.append(sinPerfiles);
      return;
    }
    for (const perfil of perfiles) {
      lista.append(filaPerfil(perfil));
    }
  } catch (fallo) {
    const celdaError = lista.querySelector("td");
    if (celdaError) {
      celdaError.textContent = String(fallo);
    }
  }
}

/** Conmuta al perfil elegido: activarlo en el registro y reiniciar el
 *  runtime con su base; la página de arranque toma el relevo de la espera. */
async function conmutar(perfil, botonActivar) {
  if (botonActivar) botonActivar.disabled = true;
  nota.textContent = `Conmutando a «${perfil.nombre}» — el runtime se reinicia con su base…`;
  try {
    await tauri.invoke("perfiles_activar", { id: perfil.id });
    await tauri.invoke("runtime_conmutar");
    window.location.assign("../arranque/index.html");
  } catch (fallo) {
    nota.textContent = "";
    if (botonActivar) botonActivar.disabled = false;
    error.textContent = String(fallo);
    error.hidden = false;
  }
}

/** Alta de territorio nuevo: crear y activar, conmutar, arranque. */
async function crearYActivar(evento) {
  evento.preventDefault();
  const nombre = forma.nombre.value.trim();
  // PC-F-F.1: la URL vacía usa la base embebida del paquete (la cáscara
  // compone la URL del territorio desde el nombre) — igual que el asistente.
  const url = forma.url.value.trim();
  const neon = forma.neon.value.trim();
  if (!nombre) {
    error.textContent = "El nombre del territorio no puede quedar vacío.";
    error.hidden = false;
    return;
  }
  boton.disabled = true;
  error.hidden = true;
  nota.textContent = "Creando el territorio y preparando su runtime local…";
  try {
    await tauri.invoke("perfiles_alta", { nombre, url, neon });
    await tauri.invoke("runtime_conmutar");
    window.location.assign("../arranque/index.html");
  } catch (fallo) {
    nota.textContent = "";
    boton.disabled = false;
    error.textContent = String(fallo);
    error.hidden = false;
  }
}

/** «Volver a la suite»: navegación directa al runtime vivo si lo hay. */
async function volverALaSuite() {
  try {
    const url = await tauri.invoke("runtime_url");
    if (url) {
      window.location.assign(url);
    } else {
      nota.textContent =
        "El runtime local no está corriendo: active un territorio y arranque de nuevo.";
    }
  } catch (fallo) {
    nota.textContent = String(fallo);
  }
}

forma.addEventListener("submit", crearYActivar);
volver.addEventListener("click", volverALaSuite);

// Carga inicial de la tabla (y refresco cada vez que se vuelve a la página:
// la WebView la recarga al navegar de vuelta desde la suite).
pintarLista();
