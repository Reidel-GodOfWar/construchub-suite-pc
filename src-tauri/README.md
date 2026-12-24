# Cáscara Tauri 2 (`src-tauri/`) — andamio de PC-F-C.1

**La mitad nativa del escritorio**: binario Rust + WebView2 que abre la
ventana de ConstrucHub Suite PC (1440×900, mínimo 1024×700), sirve las
**páginas locales de la cáscara** bajo la CSP apretada de `tauri.conf.json`
(solo assets locales y `127.0.0.1`) y, desde PC-F-C.2, **orquestará el
runtime local fiel** (ADR-0002): PostgreSQL → migraciones → sidecar Node →
WebView, con apagado limpio al cerrar la ventana.

La lógica de la suite **no vive aquí** (ADR-0004): la WebView apuntará al
artefacto standalone del pin servido en `127.0.0.1:<puerto dinámico>` por el
sidecar de PC-F-B.4 — contrato: línea máquina `SIDECAR_LISTO <url>` + códigos
de salida 0/1/2.

## Estructura

| Ruta | Qué es |
|---|---|
| `Cargo.toml` | Manifiesto del crate de la cáscara (Tauri 2, dependencias mínimas a propósito) |
| `tauri.conf.json` | Ventana «principal», CSP apretada, identifier propio (`cu.reidelalcantara.construchub-suite-pc`), bundle Windows (`nsis`+`msi`, español, bootstraper de WebView2) |
| `src/main.rs` | Binario delgado: delega en la librería; consola visible solo en debug |
| `src/lib.rs` | Ciclo de vida de la cáscara; hoy abre la ventana, y PC-F-C.2 monta aquí la orquestación del runtime |
| `capabilities/principal.json` | Permisos de la ventana: solo el núcleo de Tauri (mínimo privilegio; crece por sección) |
| `paginas/` | Assets locales incrustados en el binario: hoy la página de **arranque**; PC-F-C.4 suma las de estado y diagnóstico |
| `icons/` | Iconos de la app (32, 128, 128@2x, `icon.ico` multi-tamaño) — mismo diseño que `paginas/arranque/logo.svg`, regenerables con `scripts/generar-iconos.py` (raíz del repo) |

## Cómo se compila

Requisitos: Rust estable + las librerías de WebView del SO (en Linux/Debian:
`libwebkit2gtk-4.1-dev` y cía., como en la CI; en Windows, ninguna extra —
WebView2 viene con el sistema).

```bash
cd src-tauri
cargo fmt --all -- --check   # formato (criterio de la sección, job «rust»)
cargo clippy --all-targets -- -D warnings   # lints estrictos (idem)
cargo build                  # binario de la cáscara (enlaza la WebView)
```

La **CI** reproduce exactamente eso en `ubuntu-latest` (job `rust`) y además
compila el binario en `windows-latest` (job `rust-windows`), la plataforma
del producto — así el repo no depende de la plataforma del desarrollador
(ADR-0001). Abrir la ventana con el runtime real es cosa de la máquina
Windows del usuario final: llega con la orquestación de PC-F-C.2.

## Qué falta (lo suma el plan, no la intuición)

- **PC-F-C.2** — orquestación Rust del runtime: lanzar el sidecar
  (`sidecar/sidecar.mjs --pg-url …`), esperar `SIDECAR_LISTO <url>`,
  apuntar la WebView, reintentos de salud y apagado limpio (código de
  salida 0) al cerrar la ventana.
- **PC-F-C.4** — páginas de estado y diagnóstico (arranque, error de base,
  restauración, puertos ocupados) como hermanas de `paginas/arranque/`.
- **PC-F-C.5** — vista «Novedades» enlazada al `CHANGELOG.md`.
- **PC-F-F** — instaladores NSIS/MSI sobre el bundle ya declarado
  (`targets: ["nsis", "msi"]`, `language: "es"`), updater y firma.
