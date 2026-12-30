// =============================================================================
// RESPALDO — lógica de la página (PC-F-D.3)
// =============================================================================
// QUÉ HACE: conecta la página con el respaldo del territorio por IPC:
// el estado actual del dato (respaldo_contar), la creación de respaldos
// (respaldo_crear) y la lista con su restauración (respaldos_listar /
// respaldo_restaurar).
//
// POR QUÉ la restauración exige DOS clics: reemplaza TODO el dato del
// territorio — el primer clic arma la confirmación EN el propio botón
// («¿Seguro? Reemplaza el dato actual») y el segundo la ejecuta; sin
// diálogos del navegador y sin posibilidad de tocar sin querer.
//
// POR QUÉ tras restaurar se refrescan el estado y la lista: el usuario VE
// el dato que le quedó (el conteo por tabla) y el archivo sigue en su
// sitio — otra restauración no exige recargar nada.
//
// CONVENCIÓN: nada de librerías ni módulos: ES module pelado con async/await
// (Node 26 es el motor de la WebView2 del producto). window.__TAURI__.core
// es el puente IPC (conGlobalTauri — solo páginas locales; la guarda de
// origen de comandos.rs rechaza a la suite servida en 127.0.0.1). Español
// de Cuba en todo lo visible. Cero estilos inline (la CSP).
// =============================================================================
"use strict";

/** El puente IPC de Tauri (conGlobalTauri — solo páginas locales). */
const tauri = window.__TAURI__.core;

/** Referencias de la página (una sola vez, al cargar). */
const estadoDato = document.getElementById("estado-dato");
const botonCrear = document.getElementById("crear");
const resultado = document.getElementById("resultado");
const lista = document.getElementById("archivos");
const vacio = document.getElementById("vacio");
const error = document.getElementById("error");

/** La fecha ISO del respaldo, legible: «2026-12-30 14:03 (UTC)». */
function fechaLegible(iso) {
  return `${iso.slice(0, 10)} ${iso.slice(11, 16)} (UTC)`;
}

/** Muestra el error de la cáscara (String en español) en la página. */
function fallar(mensaje) {
  error.textContent = mensaje;
  error.hidden = false;
}

/** Refresca el conteo por tabla del territorio activo (el dato actual). */
async function pintarEstado() {
  try {
    const conteo = await tauri.invoke("respaldo_contar");
    const tablas = conteo.length;
    const filas = conteo.reduce((total, [, cantidad]) => total + cantidad, 0);
    estadoDato.innerHTML =
      `<strong>${tablas}</strong> tablas · <strong>${filas}</strong> filas en el territorio activo`;
  } catch (fallo) {
    estadoDato.textContent = String(fallo);
  }
}

/** Refresca la lista de respaldos (la más nueva primero, con su estado). */
async function pintarLista() {
  try {
    const respaldos = await tauri.invoke("respaldos_listar");
    lista.textContent = "";
    vacio.hidden = respaldos.length > 0;
    for (const respaldo of respaldos) {
      lista.appendChild(filaDe(respaldo));
    }
  } catch (fallo) {
    fallar(String(fallo));
  }
}

/** La fila de un respaldo: su info a la izquierda, su botón a la derecha. */
function filaDe(respaldo) {
  const fila = document.createElement("li");
  fila.className = "respaldo-archivo";
  if (!respaldo.valido) {
    fila.classList.add("respaldo-archivo-roto");
  }

  const info = document.createElement("div");
  info.className = "respaldo-archivo-info";
  const fecha = document.createElement("p");
  fecha.className = "respaldo-archivo-fecha";
  const detalle = document.createElement("p");
  detalle.className = "respaldo-archivo-detalle";
  if (respaldo.valido) {
    fecha.textContent = fechaLegible(respaldo.fecha);
    detalle.innerHTML =
      `territorio <code>${respaldo.territorio}</code> · ${respaldo.tablas} tablas · ` +
      `${respaldo.filas} filas · sha <code>${respaldo.sha256.slice(0, 12)}…</code>`;
  } else {
    // Un archivo corrupto NO se restaura: la fila lo dice con su error.
    fecha.textContent = respaldo.nombre;
    detalle.textContent = respaldo.error ?? "el archivo no verificó su SHA-256";
  }
  info.appendChild(fecha);
  info.appendChild(detalle);
  fila.appendChild(info);

  if (respaldo.valido) {
    fila.appendChild(botonRestaurar(respaldo.nombre));
  }
  return fila;
}

/** El botón de restaurar con su confirmación de DOS clics en el propio
 *  botón: el primero arma la pregunta, el segundo la ejecuta. */
function botonRestaurar(nombre) {
  const boton = document.createElement("button");
  boton.type = "button";
  boton.className = "respaldo-restaurar";
  boton.textContent = "Restaurar";
  boton.addEventListener("click", async () => {
    if (boton.dataset.confirmando !== "1") {
      // Primer clic: armar la confirmación (sin temporizador — el usuario
      // decide cuándo desistir con un clic en cualquier otra parte).
      boton.dataset.confirmando = "1";
      boton.textContent = "¿Seguro? Reemplaza el dato actual";
      return;
    }
    // Segundo clic: la restauración (la cáscara verifica el SHA-256 y la
    // ejecuta en una transacción — o todo o nada).
    boton.disabled = true;
    error.hidden = true;
    try {
      const resumen = await tauri.invoke("respaldo_restaurar", { nombre });
      resultado.hidden = false;
      resultado.innerHTML =
        `Restaurado <strong>${fechaLegible(resumen.fecha)}</strong>: ` +
        `${resumen.tablas} tablas · ${resumen.filas} filas. Las credenciales vigentes son ` +
        `las del momento del respaldo.`;
      await pintarEstado();
      await pintarLista();
    } catch (fallo) {
      fallar(String(fallo));
      await pintarLista(); // la fila vuelve con su botón armado de nuevo
    }
  });
  return boton;
}

// Crear respaldo: el botón se clava mientras el motor vuelca (sin doble
// clic) y el resultado pinta la identidad del archivo con su SHA recortado.
botonCrear.addEventListener("click", async () => {
  botonCrear.disabled = true;
  error.hidden = true;
  resultado.hidden = true;
  try {
    const resumen = await tauri.invoke("respaldo_crear");
    resultado.hidden = false;
    resultado.innerHTML =
      `Respaldo creado: <strong>${fechaLegible(resumen.fecha)}</strong> · ` +
      `${resumen.tablas} tablas · ${resumen.filas} filas · ` +
      `sha <code>${resumen.sha256.slice(0, 12)}…</code> · archivo ` +
      `<code>${resumen.nombre}</code>`;
    await pintarLista();
  } catch (fallo) {
    fallar(String(fallo));
  } finally {
    botonCrear.disabled = false;
  }
});

// Al abrir: el estado del dato y la lista, de una vez.
void pintarEstado();
void pintarLista();
