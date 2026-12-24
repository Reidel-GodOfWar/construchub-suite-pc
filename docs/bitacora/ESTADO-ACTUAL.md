# ESTADO ACTUAL — dónde continuar

> Puntero vivo del proyecto (AGENTS.md §0). Se actualiza al cierre de CADA
> sesión. Si perdiste el contexto: lee `AGENTS.md`, este archivo, la bitácora
> de la última sesión y la sección indicada del Plan Maestro. Después
> continúa exactamente donde dice «PRÓXIMA SECCIÓN».

**Última actualización:** 2026-12-25 (sesión 6) · **Bitácora vigente:**
[`2026-12-25-sesion-6-pc-f-c-1.md`](2026-12-25-sesion-6-pc-f-c-1.md)

## Dónde estamos

- **Fase PC-F-0 (investigación y planificación): CERRADA** — M0 verificado.
- **Fase PC-F-A (fundaciones del repo): CERRADA** — M1 verificado.
- **Fase PC-F-B (espique del runtime local): EN CURSO** — B.1, B.2, B.4 y
  B.5 cerradas; **solo falta B.3** (PostgreSQL embebido para Windows,
  sección L independiente que corre en paralelo) para el hito M2. El humo
  offline end-to-end de B.5 ya demostró la propiedad central del proyecto
  (ADR-0002): 14/14 verificaciones verdes con la red cortada de verdad.
- **Fase PC-F-C (cáscara Tauri 2): EN CURSO** — C.1 cerrada:
  - `src-tauri/` andamiado (ADR-0001): crate `construchub-suite-pc` con
    Tauri 2.13.1 (lock sellado, 378 paquetes), ventana «principal»
    1440×900 (mín 1024×700), identifier propio
    `cu.reidelalcantara.construchub-suite-pc`, CSP apretada (`'self'` +
    `http://127.0.0.1:*`), capacidades de mínimo privilegio y página local
    estática de arranque (`paginas/arranque/`) con iconos propios
    (`icons/`, regenerables con `scripts/generar-iconos.py`).
  - CI: job `rust` (fmt + clippy `-D warnings` en ubuntu con las librerías
    WebView de Tauri 2) y job `rust-windows` (`cargo build` en
    windows-latest, la plataforma del producto); ecosistema **cargo** de
    dependabot restaurado; la higiene `estructura` vigila los archivos
    canónicos de la cáscara.
  - Alcance interino según la sesión 5: la ventana carga hoy la página de
    arranque; abrir la SUITE servida exige la orquestación de C.2.
- Repo público con licencia MIT: `Reidel-GodOfWar/construchub-suite-pc`.
- Pin sin cambios: `995a8e45…` de `suite.pin.json`.

## ▶ PRÓXIMA SECCIÓN: PC-F-C.2 — Orquestación Rust del runtime

**Qué hay que hacer** (criterio completo en el
[Plan Maestro §6](../planificacion/Plan-Maestro.md#6-fase-pc-f-c--cáscara-tauri-2--perfiles-territoriales-m3)):

1. Crear la rama `fase/pc-f-c-2-orquestacion-runtime` desde `develop`.
2. En `src-tauri/src/lib.rs` (el andamio ya deja el sitio): orquestar la
   secuencia del runtime local fiel (ADR-0002) — PostgreSQL →
   `migrate deploy` → sidecar → WebView — consumiendo el contrato sellado
   por B.4: lanzar `node sidecar/sidecar.mjs --pg-url …`, esperar la línea
   máquina **`SIDECAR_LISTO <url>`**, apuntar la WebView a esa URL,
   reintentos de salud y apagado limpio al cerrar la ventana (el sidecar
   termina con código 0 en apagado limpio, 1 en fallo de arranque).
3. Puertos dinámicos (el sidecar ya los elige solos); guardas de salud con
   reintentos; sin escribir rutas mágicas: el artefacto llega por
   `dist/plataforma-standalone-<sha12>` del pin (B.2) y la base por
   `--pg-url` (hoy PG local por TCP; el clúster embebido de B.3 entrará
   por esa misma puerta).
4. Criterio de aceptación: **ciclo de vida completo estable en 20 arranques
   consecutivos** (arranque → suite servida → cierre limpio), documentado
   en la bitácora con la corrida y su registro.
5. Cerrar: PR a `develop`, bitácora de sesión, `ESTADO-ACTUAL` apuntando a
   PC-F-C.3 (perfiles territoriales) y entrada en el `CHANGELOG`.

**Nota de dependencias:** C.2 depende de C.1 (resuelto). B.3 (PostgreSQL
embebido) sigue en paralelo como sección L independiente: quien la tome
debe leer su criterio en el Plan Maestro §5 (binarios portables, init del
clúster en `%APPDATA%`, arranque/parada limpios) y sabe que el sidecar ya
la espera por `--pg-url` por TCP.

**Recordatorio de automatización:** los jobs de la CI (`higiene`,
`commits`, `vendor`, `build`, `rust`, `rust-windows`) cubren hasta C.1;
C.2 suma las pruebas de la orquestación (corridas de arranque/apagado como
las de aceptación del sidecar, desde Rust o contra él) en los jobs de Rust
que ya existen. Dependabot ya vigila cargo (`/src-tauri`).

## Pendientes del orquestador (no bloquean PC-F-C)

| Pendiente | Sección donde se decide | Estado |
|---|---|---|
| Semilla inicial: arranque vacío vs carga desde producción (el humo de B.5 usa el seed e2e del original como fixture de prueba — NO prejuzga la decisión) | PC-F-D.2 | Abierto |
| Firma de código del instalador | PC-F-F.3 | Abierto |
| Confirmar la cuenta titular del repo (`Reidel-GodOfWar`) como dueña definitiva | PC-F-A.3 | Abierto |
| Infra Neon del territorio `isla-juventud-db`: la alta ya existe (credencial compartida por el propietario por canal privado — jamás en el repo, directriz 2) y el endpoint Postgres es alcanzable desde el entorno del agente (sesión 2); la API `api.neon.tech` sigue sin resolver DNS desde ese entorno. Quedan por PC-F-E.2: esquemas y vistas puente equivalentes a producción | PC-F-E.2 | Alta resuelta; esquema pendiente |
| Conectar el endpoint del proyecto Neon en la app por la UI de perfiles — la credencial la introduce el usuario; jamás al repo | PC-F-C.3 / PC-F-E.2 | Abierto |

## Recordatorios de método (AGENTS.md)

- Commits: Conventional Commits **en español** + `--author="Reidel Alcántara
  Castellano <reidelalcantarac@gmail.com>"` + `Co-authored-by: ZCode <zcode@z.ai>`.
- Directriz 2: ningún secreto en el repo (el job `secretos` de la CI lo caza).
- El original se consulta, no se modifica (ADR-0004).
