# Cáscara Tauri 2 (`src-tauri/`) — motor + ventana del escritorio

**La mitad nativa del escritorio**: binario Rust + WebView2 que abre la
ventana de ConstrucHub Suite PC (1440×900, mínimo 1024×700), sirve las
**páginas locales de la cáscara** bajo la CSP apretada de `tauri.conf.json`
(solo assets locales y `127.0.0.1`), **orquesta el runtime local fiel**
(ADR-0002: PostgreSQL → migraciones → sidecar Node → WebView, con apagado
limpio al cerrar la ventana — PC-F-C.2) y **pone el modelo territorial del
ADR-0003 en manos del usuario** (perfiles, asistente de primer uso y
conmutación con reinicio del runtime — PC-F-C.3).

La lógica de la suite **no vive aquí** (ADR-0004): la WebView apunta al
artefacto standalone del pin servido en `127.0.0.1:<puerto dinámico>` por el
sidecar de PC-F-B.4 — contrato: línea máquina `SIDECAR_LISTO <url>` + códigos
de salida 0/1/2.

## Estructura

| Ruta | Qué es |
|---|---|
| `Cargo.toml` | Manifiesto del workspace: la cáscara (Tauri 2, dependencias mínimas) + el crate del motor por dependencia de ruta |
| `tauri.conf.json` | Ventana «principal», CSP apretada (`withGlobalTauri` para las páginas estáticas + `ipc:` del puente), identifier propio (`cu.reidelalcantara.construchub-suite-pc`), bundle Windows (`nsis`+`msi`, español, bootstraper de WebView2) |
| `src/main.rs` | Binario delgado: delega en la librería; consola visible solo en debug |
| `src/lib.rs` | Ciclo de vida de la cáscara: `conmutar` (detener runtime actual → arrancar con el perfil ACTIVO de perfiles.json), menú «Territorios…», navegación de páginas locales y apagado limpio al cerrar la ventana |
| `src/comandos.rs` | Comandos IPC de las páginas locales (PC-F-C.3): `perfiles_listar/alta/activar`, `runtime_conmutar`, `runtime_url` — con guarda de origen local (la suite servida no los invoca) |
| `orquestacion/` | **El motor del runtime (PC-F-C.2), crate std puro sin dependencias**: guarda de PG, migraciones del vendor, sidecar con `SIDECAR_LISTO` y apagado por EOF de stdin — probable con `cargo test` donde haya Rust y Node, sin las librerías de WebView |
| `orquestacion/src/perfiles.rs` | **Perfiles territoriales (PC-F-C.3, ADR-0003)**: `perfiles.json` junto a `secretos.json` — alta, activación, conmutación del apuntador activo, mini-JSON a mano |
| `capabilities/principal.json` | Permisos de la ventana: solo el núcleo de Tauri (mínimo privilegio; crece por sección) |
| `paginas/` | Assets locales incrustados en el binario: **arranque** (C.1), **asistente de primer uso** (C.3, «Isla de la Juventud» predeterminado) y **territorios** (C.3: listar, alta, activación); PC-F-C.4 suma las de estado y diagnóstico |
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
(ADR-0001). Sin runner de Windows a mano, la cáscara también se verifica
CRUZADA al objetivo real: `cargo check --target x86_64-pc-windows-gnu` con
el mingw portable (ver la bitácora de la sesión 8) — sin webkit y sin sudo.

El **motor** (`orquestacion/`) se prueba aparte de la ventana:
`cargo test -p construchub-orquestacion` — contrato del sidecar, ciclo de
vida (20 arranques), perfiles y conmutación territorial (criterio de C.3);
nada de eso necesita librerías de WebView.

## El flujo de la cáscara (C.3 en tres líneas)

1. `setup` captura el origen local de la ventana y arma el menú territorial.
2. `conmutar` lee `perfiles.json` del disco: con perfil activo arranca el
   runtime (hilo propio → `SIDECAR_LISTO` → la WebView apunta a la suite);
   sin perfiles, navega al **asistente** de primer uso.
3. Las páginas locales mandan por IPC (`perfiles_alta`, `perfiles_activar`,
   `runtime_conmutar`): el alta de un territorio nuevo o la activación de
   otro REINICIA el runtime con SU base — aislamiento por territorio
   (ADR-0003), verificado por `tests/conmutacion.rs`.

## Qué falta (lo suma el plan, no la intuición)

- **PC-F-C.4** — páginas de estado y diagnóstico (arranque, error de base,
  restauración, puertos ocupados) como hermanas de `paginas/arranque/`: hoy
  los fallos quedan en el registro de la cáscara.
- **PC-F-C.5** — vista «Novedades» enlazada al `CHANGELOG.md`.
- **PC-F-B.3** — el clúster PostgreSQL embebido: cuando aterrice, la URL de
  la base del perfil la gestiona él (hoy la trae el asistente, sección L
  en paralelo).
- **PC-F-F** — instaladores NSIS/MSI sobre el bundle ya declarado
  (`targets: ["nsis", "msi"]`, `language: "es"`), updater y firma.
