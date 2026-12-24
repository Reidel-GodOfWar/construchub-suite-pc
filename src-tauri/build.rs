// QUÉ: paso de compilación de Tauri 2 — valida `tauri.conf.json` (tamaño de
// ventana, CSP, iconos, `frontendDist`), incrusta en el binario los assets
// de `paginas/` y registra las capacidades de `capabilities/`.
// POR QUÉ: con este paso, una configuración o un icono mal puesto rompe la
// COMPILACIÓN en vez de aparecer como ventana en blanco en la máquina del
// usuario — la CI (`cargo fmt`/`clippy`/`build`, criterio PC-F-C.1) caza
// cualquier desviación sin abrir ventana alguna.
// CONVENCIÓN: todo bin de Tauri 2 lleva este archivo; no se le añade lógica
// propia — el pegamento adicional de la cáscara (orquestación del runtime,
// PC-F-C.2) vive en `src/lib.rs`, no aquí.
fn main() {
    tauri_build::build()
}
