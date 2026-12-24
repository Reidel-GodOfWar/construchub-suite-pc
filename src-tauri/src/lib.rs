// =============================================================================
// CÁSCARA TAURI 2 DE CONSTRUCHUB SUITE PC — librería de la cáscara (PC-F-C.1)
// =============================================================================
// QUÉ: aquí vive el ciclo de vida de la aplicación de escritorio: abrir la
// ventana nativa (WebView2, 1440×900 con mínimo 1024×700) sirviendo las
// páginas locales de la cáscara desde `paginas/`, bajo la CSP apretada de
// `tauri.conf.json` (solo assets locales y `127.0.0.1`).
// POR QUÉ: la UI y la lógica de la suite NO viven en este binario — se
// sirven del artefacto standalone del pin (ADR-0004) en `127.0.0.1:<puerto
// dinámico>`; esta capa es pegamento nativo y nada más (directriz operativa
// 1-2 de AGENTS.md: la lógica de negocio no se reescribe).
// CONVENCIÓN: comentarios en español explicando QUÉ y POR QUÉ (directriz 1
// de AGENTS.md). El contrato con el runtime local ya está sellado por
// PC-F-B.4: el sidecar Node emite la línea máquina `SIDECAR_LISTO <url>` y
// termina con códigos de salida 0/1/2 — PC-F-C.2 lo consumirá desde este
// mismo archivo (lanzar → esperar la línea → apuntar la WebView → tumbar
// el proceso al cerrar la ventana).
// =============================================================================

// QUÉ: puerta de entrada de la cáscara; la llama `src/main.rs`.
// POR QUÉ: con `tauri::generate_context!()` el archivo `tauri.conf.json`
// (ventana, CSP, iconos, assets) queda validado e incrustado EN COMPILACIÓN:
// si algo de la configuración está mal, el error aparece en la CI de Rust
// (criterio de PC-F-C.1) y no en la pantalla del usuario.
// El atributo `mobile_entry_point` es la marca canónica de los andamios
// Tauri 2 para que esta misma función sirva de entrada si algún día se
// compila para móvil; en el escritorio de Windows es inerte.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        // QUÉ: si el runtime de la ventana falla, la cáscara muere con un
        // mensaje claro en español en vez de un panic críptico.
        // POR QUÉ: el usuario final de la suite es personal técnico de la
        // construcción, no un desarrollador — los mensajes que ve (o que
        // reporta a soporte) hablan su idioma (directriz de español de Cuba,
        // AGENTS.md §4-4).
        .expect("la cáscara de ConstrucHub Suite PC no pudo arrancar");
}
