// QUÉ: oculta la ventana de consola en los binarios de RELEASE de Windows.
// POR QUÉ: la cáscara es una aplicación de escritorio, no una herramienta de
// consola; en debug la consola se conserva a propósito porque el registro
// del propio proceso y del runtime local (líneas `·` y `servidor>` del
// sidecar) es la herramienta de diagnóstico de las sesiones de trabajo.
// CONVENCIÓN: atributo estándar de los andamios Tauri 2 en Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // QUÉ: el proceso solo delega en la librería de la cáscara.
    // POR QUÉ: mantener `main` delgado deja todo el ciclo de vida (ventana
    // hoy; PostgreSQL → migraciones → sidecar → WebView desde PC-F-C.2)
    // dentro de `lib.rs`, donde se puede probar y crecer por secciones sin
    // reescribir la puerta de entrada del binario.
    construchub_suite_pc_lib::run()
}
