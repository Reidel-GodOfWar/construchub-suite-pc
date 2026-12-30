// =============================================================================
// CREDENCIALES INICIALES — lógica de la página (PC-F-D.2)
// =============================================================================
// QUÉ HACE: trae por IPC las credenciales del administrador inicial del
// territorio ACTIVO (semilla_leer), las pinta con botones de copiado y
// entrega la entrada a la suite: el botón «Entrar a la suite» marca la
// entrega (semilla_mostrada — el flag «mostrada» del registro local del
// usuario) y navega al runtime vivo (runtime_navegar).
//
// POR QUÉ el copiado importa tanto: la contraseña la escribe a mano el
// usuario en la pantalla de ingreso de la suite; un clic que la deja en el
// portapapeles evita el error de transcripción. El portapapeles de la
// WebView es local (nada viaja a internet — la app es offline).
//
// POR QUÉ sin credenciales la página avisa y no falla: la página puede
// abrirse sin semilla (un arranque posterior del mismo territorio, o el
// registro local perdido) — el aviso dice dónde está el archivo y la
// entrada a la suite sigue disponible.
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
const correo = document.getElementById("correo");
const contrasena = document.getElementById("contrasena");
const botonEntrar = document.getElementById("entrar");
const error = document.getElementById("error");

/** Muestra el error de la cáscara (String en español) en la página. */
function fallar(mensaje) {
  error.textContent = mensaje;
  error.hidden = false;
}

/** Copia un texto al portapapeles y lo CONFIRMA en el propio botón: sin
 *  diálogos ni alertas — el botón dice «Copiado» un momento y vuelve. */
async function copiar(boton, texto) {
  try {
    await navigator.clipboard.writeText(texto);
  } catch {
    // Portapapeles denegado (política del WebView): la credencial sigue
    // seleccionable a mano (user-select: all en el CSS) — el clic sobre el
    // valor la selecciona completa y Ctrl+C la copia.
    boton.textContent = "Sel. y Ctrl+C";
    setTimeout(() => {
      boton.textContent = "Copiar";
    }, 2200);
    return;
  }
  boton.dataset.copiado = "1";
  boton.textContent = "¡Copiado!";
  setTimeout(() => {
    delete boton.dataset.copiado;
    boton.textContent = "Copiar";
  }, 1800);
}

// Los botones de copiado comparten despacho por data-copia (el id del dato).
for (const boton of document.querySelectorAll(".credenciales-copiar")) {
  boton.addEventListener("click", () => {
    const dato = document.getElementById(boton.dataset.copia)?.textContent ?? "";
    if (dato) void copiar(boton, dato);
  });
}

// La entrada a la suite: marcar la entrega (el flag del registro local) y
// navegar al runtime — la MISMA navegación del menú «Volver a la suite»,
// por comando de la cáscara (la página jamás inventa URLs absolutas).
botonEntrar.addEventListener("click", async () => {
  botonEntrar.disabled = true;
  error.hidden = true;
  try {
    await tauri.invoke("semilla_mostrada");
    await tauri.invoke("runtime_navegar");
    // La navegación cambia la página: nada más que hacer aquí. Si el
    // runtime no existiera, el comando devuelve el error y se muestra.
  } catch (fallo) {
    fallar(String(fallo));
    botonEntrar.disabled = false;
  }
});

// Al abrir: las credenciales del territorio activo (o el aviso de que no
// hay — la página también sirve de recordatorio de dónde vive el archivo).
(async () => {
  try {
    const credenciales = await tauri.invoke("semilla_leer");
    if (!credenciales) {
      correo.textContent = "(sin credenciales pendientes)";
      contrasena.textContent = "(sin credenciales pendientes)";
      document.querySelectorAll(".credenciales-copiar").forEach((boton) => {
        boton.disabled = true;
      });
      return;
    }
    correo.textContent = credenciales.correo;
    contrasena.textContent = credenciales.contrasena;
  } catch (fallo) {
    fallar(String(fallo));
  }
})();
