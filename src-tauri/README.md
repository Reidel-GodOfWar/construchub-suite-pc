# Cáscara Tauri 2 (`src-tauri/`) — motor + ventana del escritorio

**La mitad nativa del escritorio**: binario Rust + WebView2 que abre la
ventana de ConstrucHub Suite PC (1440×900, mínimo 1024×700), sirve las
**páginas locales de la cáscara** bajo la CSP apretada de `tauri.conf.json`
(solo assets locales y `127.0.0.1`), **orquesta el runtime local fiel**
(ADR-0002: PostgreSQL → migraciones → sidecar Node → WebView, con apagado
limpio al cerrar la ventana — PC-F-C.2), **pone el modelo territorial del
ADR-0003 en manos del usuario** (perfiles, asistente de primer uso y
conmutación con reinicio del runtime — PC-F-C.3), **muestra los fallos en
páginas de estado y diagnóstico** (arranque fallido, base caída, registro
dañado, runtime muerto — PC-F-C.4) y **enlaza el CHANGELOG del repo desde
la app** con la vista «Novedades» del menú (PC-F-C.5, directriz 5).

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
| `src/lib.rs` | Ciclo de vida de la cáscara: `conmutar` (detener runtime actual → arrancar con el perfil ACTIVO de perfiles.json), menú «Territorios…» + «Novedades…», navegación de páginas locales y apagado limpio al cerrar la ventana |
| `src/comandos.rs` | Comandos IPC de las páginas locales (PC-F-C.3/C.4/C.5): `perfiles_listar/alta/activar`, `runtime_conmutar`, `runtime_url`, `diagnostico_leer` y `novedades_leer` — con guarda de origen local (la suite servida no los invoca) |
| `orquestacion/` | **El motor del runtime (PC-F-C.2), crate std puro sin dependencias**: guarda de PG, migraciones del vendor, sidecar con `SIDECAR_LISTO` y apagado por EOF de stdin — probable con `cargo test` donde haya Rust y Node, sin las librerías de WebView |
| `orquestacion/src/perfiles.rs` | **Perfiles territoriales (PC-F-C.3, ADR-0003)**: `perfiles.json` junto a `secretos.json` — alta, activación, conmutación del apuntador activo, mini-JSON a mano |
| `orquestacion/src/diagnostico.rs` | **Diagnóstico de estado (PC-F-C.4)**: el mapeo «fallo → página» (base caída / perfiles dañados / arranque fallido / muerte tras listo) y el armado del diagnóstico que las páginas pintan — std puro, probado en el mismo crate |
| `orquestacion/src/novedades.rs` | **Novedades (PC-F-C.5, directriz 5)**: el CHANGELOG del repo incrustado en el binario (`include_str!` — la decisión de empaquetado de la sección) y su analizador Keep-a-Changelog (versiones → secciones → entradas despojadas de Markdown) — std puro, probado en el mismo crate |
| `capabilities/principal.json` | Permisos de la ventana: solo el núcleo de Tauri (mínimo privilegio; crece por sección — C.4 no amplió ninguno) |
| `paginas/` | Assets locales incrustados en el binario: **arranque** (C.1, con el territorio que arranca desde C.4), **asistente** de primer uso (C.3, «Isla de la Juventud» predeterminado), **territorios** (C.3: listar, alta, activación), **cuatro páginas de estado y diagnóstico** (C.4: fallo-arranque, fallo-base, fallo-perfiles, fallo-muerte — CSS y JS compartidos en `comun/`) y **novedades** (C.5: el CHANGELOG del repo, la más reciente primero) |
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
vida (20 arranques), perfiles, conmutación territorial (criterio de C.3),
diagnóstico de las páginas de estado (criterio de C.4) y novedades del
CHANGELOG incrustado (criterio de C.5); nada de eso necesita librerías de
WebView.

## El flujo de la cáscara (C.4/C.5 en cinco líneas)

1. `setup` captura el origen local de la ventana y arma el menú territorial.
2. `conmutar` lee `perfiles.json` del disco: con perfil activo arranca el
   runtime (hilo propio → `SIDECAR_LISTO` → la WebView apunta a la suite y
   el VIGÍA de muerte toma la guardia); sin perfiles, navega al
   **asistente** de primer uso.
3. Al fallar algo, SU página: el mapeo del motor decide (base caída /
   perfiles dañados / arranque fallido), la cáscara guarda el diagnóstico y
   navega — las páginas lo pintan por IPC (`diagnostico_leer`) y reintentan
   con el MISMO camino de conmutación de C.3.
4. Si el runtime muere tras quedar listo, el vigía lo nota (la señal de
   `esperar_muerte`, sondeada sin sostener el candado) y pinta la página de
   la muerte con el código de salida y el registro reciente.
5. El menú «Novedades…» abre la vista que pinta el CHANGELOG del repo,
   incrustado en el binario y analizado por el motor (`novedades_leer`):
   el historial vive dentro de la app (directriz 5), sin tocar la suite.

## Qué falta (lo suma el plan, no la intuición)

- **PC-F-B.3** — el clúster PostgreSQL embebido: cuando aterrice, la URL de
  la base del perfil la gestiona él (hoy la trae el asistente, sección L
  en paralelo). Mientras no llegue, la página «fallo-base» es la guía del
  usuario cuya base no responde.
- **PC-F-F** — instaladores NSIS/MSI sobre el bundle ya declarado
  (`targets: ["nsis", "msi"]`, `language: "es"`), updater y firma.
