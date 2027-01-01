// =============================================================================
// SINCRONIZACIÓN — lógica de la página (PC-F-E.4)
// =============================================================================
// QUÉ HACE: conecta la página con el motor de sync territorial por IPC:
// el estado completo (sync_estado: territorio, identidad, extremo, última
// corrida, cola y conflictos), la corrida manual (sync_correr) y la DECISIÓN
// ASISTIDA de los conflictos (sync_conflicto_resolver).
//
// POR QUÉ la decisión asistida pinta AMBAS filas lado a lado: el criterio de
// la sección son «escenarios de conflicto resueltos con evidencia» — la
// evidencia es ver las dos versiones (campo a campo) antes de elegir. La
// fila perdedora puede ser un BORRADO (la marca __borrada__ del motor): la
// tarjeta lo dice con sus palabras y la restauración aplica ese borrado.
//
// POR QUÉ «restaurar» exige DOS clics: es la decisión que ESCRIBE (la fila
// perdedora vuelve como escritura nueva del usuario y gana en la próxima
// corrida por ser la más nueva) — el primer clic arma la confirmación EN el
// propio botón (el patrón de la página de respaldo), el segundo la ejecuta.
// «Mantener» no escribe nada: un clic basta.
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
const retrato = document.getElementById("retrato");
const territorioEl = document.getElementById("territorio");
const equipoEl = document.getElementById("equipo");
const remotoEl = document.getElementById("remoto");
const automaticoEl = document.getElementById("automatico");
const sinExtremo = document.getElementById("sin-extremo");
const botonSincronizar = document.getElementById("sincronizar");
const resultado = document.getElementById("resultado");
const ultima = document.getElementById("ultima");
const cola = document.getElementById("cola");
const colaVacio = document.getElementById("cola-vacio");
const conflictosEl = document.getElementById("conflictos");
const conflictosVacio = document.getElementById("conflictos-vacio");
const error = document.getElementById("error");
const volver = document.getElementById("volver");

/** La fecha/hora del PG, legible: «2026-12-30 14:03 (UTC)». */
function fechaLegible(iso) {
  return `${iso.slice(0, 10)} ${iso.slice(11, 16)} (UTC)`;
}

/** Muestra el error de la cáscara (String en español) en la página. */
function fallar(mensaje) {
  error.textContent = mensaje;
  error.hidden = false;
}

/** Un texto de fila JSON, legible campo a campo — la evidencia de la
 *  decisión: pares «campo → valor» con las claves tal como las nombra la
 *  suite (camelCase del pin). Si el JSON no parsea, el texto crudo. */
function pintarFila(contenedor, texto) {
  let datos;
  try {
    datos = JSON.parse(texto);
  } catch {
    contenedor.textContent = texto;
    return;
  }
  if (datos === null || typeof datos !== "object") {
    contenedor.textContent = String(datos);
    return;
  }
  const lista = document.createElement("dl");
  for (const [campo, valor] of Object.entries(datos)) {
    const dt = document.createElement("dt");
    dt.textContent = campo;
    const dd = document.createElement("dd");
    dd.textContent = valor === null ? "null" : String(valor);
    lista.appendChild(dt);
    lista.appendChild(dd);
  }
  contenedor.appendChild(lista);
}

/** La tarjeta de un conflicto: encabezado (tabla, fila, fecha), las dos
 *  filas lado a lado y la decisión (mantener / restaurar). */
function tarjetaConflicto(conflicto) {
  const tarjeta = document.createElement("article");
  tarjeta.className = "sync-conflicto";

  // El encabezado: qué tabla, qué fila, cuándo se detectó.
  const encabezado = document.createElement("p");
  encabezado.className = "sync-conflicto-encabezado";
  const tabla = document.createElement("span");
  tabla.innerHTML = `<code>${conflicto.tabla}</code> · fila <code>${conflicto.fila}</code>`;
  const fecha = document.createElement("span");
  fecha.textContent = `detectado ${fechaLegible(conflicto.detectada)}`;
  encabezado.appendChild(tabla);
  encabezado.appendChild(fecha);
  tarjeta.appendChild(encabezado);

  // Las dos versiones LADO A LADO (la evidencia antes de la decisión).
  const filas = document.createElement("div");
  filas.className = "sync-filas";

  const ganadora = document.createElement("div");
  ganadora.className = "sync-fila sync-fila-ganadora";
  const tituloGanadora = document.createElement("h3");
  tituloGanadora.textContent = "La que quedó (ganadora)";
  ganadora.appendChild(tituloGanadora);
  pintarFila(ganadora, conflicto.ganadora);
  filas.appendChild(ganadora);

  const perdedora = document.createElement("div");
  perdedora.className = "sync-fila sync-fila-perdedora";
  const tituloPerdedora = document.createElement("h3");
  // El perdedor puede ser un BORRADO (la marca del motor): el título lo
  // dice con sus palabras — restaurarlo aplica ese borrado.
  tituloPerdedora.textContent = conflicto.perdedora.includes("__borrada__")
    ? "El borrado que perdió"
    : "La que se descartó (perdedora)";
  perdedora.appendChild(tituloPerdedora);
  if (conflicto.perdedora.includes("__borrada__")) {
    // El borrado no tiene campos que pintar: su momento basta.
    const nota = document.createElement("p");
    nota.textContent =
      "Esta versión era un borrado de la fila. Restaurarla aplica el borrado " +
      "(la fila desaparece y el borrado viaja al territorio).";
    perdedora.appendChild(nota);
  } else {
    pintarFila(perdedora, conflicto.perdedora);
  }
  filas.appendChild(perdedora);
  tarjeta.appendChild(filas);

  // La decisión: mantener (un clic, no escribe) y restaurar (dos clics,
  // escribe — la confirmación en el propio botón).
  const decision = document.createElement("div");
  decision.className = "sync-decision";
  decision.appendChild(botonMantener(conflicto));
  decision.appendChild(botonRestaurar(conflicto));
  tarjeta.appendChild(decision);
  return tarjeta;
}

/** «Mantener la ganadora»: no escribe nada — el LWW ya decidió y el usuario
 *  lo confirma; el conflicto se archiva como resuelto. */
function botonMantener(conflicto) {
  const boton = document.createElement("button");
  boton.type = "button";
  boton.className = "sync-boton";
  boton.textContent = "Mantener la ganadora";
  boton.addEventListener("click", async () => {
    boton.disabled = true;
    error.hidden = true;
    try {
      await tauri.invoke("sync_conflicto_resolver", {
        uuid: conflicto.uuid,
        decision: "mantener",
      });
      await pintar();
    } catch (fallo) {
      fallar(String(fallo));
      boton.disabled = false;
    }
  });
  return boton;
}

/** «Restaurar la perdedora»: ESCRIBE — la fila perdedora vuelve como
 *  escritura nueva y gana en la próxima corrida por ser la más nueva. La
 *  confirmación de DOS clics vive en el propio botón (patrón respaldo). */
function botonRestaurar(conflicto) {
  const boton = document.createElement("button");
  boton.type = "button";
  boton.className = "sync-boton";
  const esBorrado = conflicto.perdedora.includes("__borrada__");
  boton.textContent = esBorrado ? "Aplicar el borrado" : "Restaurar la perdedora";
  boton.addEventListener("click", async () => {
    if (boton.dataset.confirmando !== "1") {
      // Primer clic: armar la confirmación (sin temporizador — el usuario
      // desiste con un clic en cualquier otra parte).
      boton.dataset.confirmando = "1";
      boton.textContent = esBorrado
        ? "¿Seguro? La fila desaparece y el borrado viaja"
        : "¿Seguro? La perdedora vuelve y gana en todo el territorio";
      return;
    }
    // Segundo clic: la decisión viaja al motor (la escritura y el marcado
    // del conflicto entran en UNA transacción — o todo o nada).
    boton.disabled = true;
    error.hidden = true;
    try {
      await tauri.invoke("sync_conflicto_resolver", {
        uuid: conflicto.uuid,
        decision: "restaurar",
      });
      resultado.hidden = false;
      resultado.textContent = esBorrado
        ? "El borrado se aplicó: sincronice ahora para que viaje al territorio."
        : "La fila perdedora volvió como escritura nueva: sincronice ahora " +
          "para que gane en todo el territorio.";
      await pintar();
    } catch (fallo) {
      fallar(String(fallo));
      boton.disabled = false;
    }
  });
  return boton;
}

/** La última corrida como texto legible: cuándo terminó, qué movió por
 *  canal (del JSON chato que el motor guardó) y su error si falló. */
function textoUltima(corrida) {
  if (!corrida) {
    return "Aún no se ha sincronizado.";
  }
  let conteos = "";
  try {
    const c = JSON.parse(corrida.conteos);
    const partes = [];
    if (c.gestion) {
      partes.push(
        `gestión: ${c.gestion.aplicadas} aplicadas, ${c.gestion.omitidas} omitidas, ` +
          `${c.gestion.conflictos} conflictos, ${c.gestion.tombstones} borrados`,
      );
    }
    if (c.controlobra) {
      partes.push(
        `controlobra: ${c.controlobra.aplicadas} aplicadas, ${c.controlobra.omitidas} omitidas`,
      );
    }
    if (c.catalogo !== null && c.catalogo !== undefined) {
      if (c.catalogo === "sin-base") {
        partes.push("catálogo: sin base todavía");
      } else if (c.catalogo["al-dia"] !== undefined) {
        partes.push(`catálogo: al día (versión ${c.catalogo["al-dia"]})`);
      } else if (c.catalogo.cargada !== undefined) {
        // PC-F-E.5: la primera corrida que trae el catálogo ENTERO del
        // territorio (todo desde el epoch) — se reporta por su nombre
        // porque es EL suceso de la sincronización de un PC nuevo.
        partes.push(
          `catálogo: PRIMERA CARGA a la versión ${c.catalogo.cargada} ` +
            `(${c.catalogo.filas} filas)`,
        );
      } else if (c.catalogo.actualizada !== undefined) {
        partes.push(
          `catálogo: actualizado a la versión ${c.catalogo.actualizada} ` +
            `(${c.catalogo.novedades} novedades)`,
        );
      }
    }
    if (c.adjuntos) {
      partes.push(
        `adjuntos: ${c.adjuntos.subidas} subidas, ${c.adjuntos.pendientes} pendientes`,
      );
    }
    conteos = partes.join(" · ");
  } catch {
    conteos = corrida.conteos; // sin formato: el JSON crudo (algo es algo)
  }
  const cuando = corrida.fin ? `terminó ${fechaLegible(corrida.fin)}` : "sin terminar";
  const fallo = corrida.error ? ` — <strong>falló:</strong> ${corrida.error}` : "";
  return `${cuando} · ${conteos}${fallo}`;
}

// La corrída de «Sincronizar ahora»: el botón se clava mientras corre (la
// llave compartida con el automático ya evita el solape — esto es solo la
// señal visual) y el resumen del motor se pinta tal cual, en español.
botonSincronizar.addEventListener("click", async () => {
  botonSincronizar.disabled = true;
  error.hidden = true;
  resultado.hidden = true;
  try {
    const resumen = await tauri.invoke("sync_correr");
    resultado.hidden = false;
    resultado.textContent = resumen;
    await pintar();
  } catch (fallo) {
    fallar(String(fallo));
  } finally {
    botonSincronizar.disabled = false;
  }
});

// «Volver a la suite»: la MISMA navegación del menú (runtime_navegar), al
// alcance de la página — el patrón de novedades y credenciales.
volver.addEventListener("click", async (evento) => {
  evento.preventDefault();
  try {
    await tauri.invoke("runtime_navegar");
  } catch (fallo) {
    fallar(String(fallo));
  }
});

/** Refresca TODA la página con el estado del territorio activo. */
async function pintar() {
  let estado;
  try {
    estado = await tauri.invoke("sync_estado");
  } catch (fallo) {
    fallar(String(fallo));
    return;
  }
  error.hidden = true;
  retrato.hidden = false;
  territorioEl.textContent = estado.territorio;
  equipoEl.textContent = estado.equipo || "sin identidad todavía";
  remotoEl.textContent = estado.remoto ?? "sin extremo (territorio 100 % local)";
  automaticoEl.textContent = estado.automatico
    ? "encendida (corre sola tras el arranque)"
    : "apagada";
  // Sin extremo remoto no hay nada que sincronizar: el botón se apaga y la
  // guía explica dónde se vincula (la página de territorios).
  sinExtremo.hidden = estado.remoto !== null;
  botonSincronizar.disabled = estado.remoto === null;

  ultima.innerHTML = textoUltima(estado.ultima);

  // La cola visible: las tablas con pendientes y las tres cifras de cierre.
  cola.textContent = "";
  const totalPendientes = estado.pendientes.reduce(
    (total, [, cantidad]) => total + cantidad,
    0,
  );
  if (totalPendientes === 0 && estado.tombstones === 0 && estado.adjuntos === 0) {
    colaVacio.hidden = false;
  } else {
    colaVacio.hidden = true;
    for (const [tabla, filas] of estado.pendientes) {
      const li = document.createElement("li");
      const nombre = document.createElement("span");
      nombre.innerHTML = `<code>${tabla}</code>`;
      const cuenta = document.createElement("span");
      cuenta.textContent = `${filas} ${filas === 1 ? "cambio" : "cambios"} pendientes`;
      li.appendChild(nombre);
      li.appendChild(cuenta);
      cola.appendChild(li);
    }
    if (estado.tombstones > 0) {
      const li = document.createElement("li");
      const nombre = document.createElement("span");
      nombre.textContent = "Borrados";
      const cuenta = document.createElement("span");
      cuenta.textContent = `${estado.tombstones} pendientes de viajar`;
      li.appendChild(nombre);
      li.appendChild(cuenta);
      cola.appendChild(li);
    }
    if (estado.adjuntos > 0) {
      const li = document.createElement("li");
      const nombre = document.createElement("span");
      nombre.textContent = "Adjuntos";
      const cuenta = document.createElement("span");
      cuenta.textContent = `${estado.adjuntos} pendientes de subir a la nube`;
      li.appendChild(nombre);
      li.appendChild(cuenta);
      cola.appendChild(li);
    }
  }

  // Los conflictos: una tarjeta por cada decisión pendiente.
  conflictosEl.textContent = "";
  conflictosVacio.hidden = estado.conflictos.length > 0;
  for (const conflicto of estado.conflictos) {
    conflictosEl.appendChild(tarjetaConflicto(conflicto));
  }
}

// Al abrir: el estado completo, de una vez.
void pintar();
