# ESTADO ACTUAL — dónde continuar

> Puntero vivo del proyecto (AGENTS.md §0). Se actualiza al cierre de CADA
> sesión. Si perdiste el contexto: lee `AGENTS.md`, este archivo, la bitácora
> de la última sesión y la sección indicada del Plan Maestro. Después
> continúa exactamente donde dice «PRÓXIMA SECCIÓN».

**Última actualización:** 2026-12-27 (sesión 8) · **Bitácora vigente:**
[`2026-12-27-sesion-8-pc-f-c-3.md`](2026-12-27-sesion-8-pc-f-c-3.md)

## Dónde estamos

- **Fase PC-F-0 (investigación y planificación): CERRADA** — M0 verificado.
- **Fase PC-F-A (fundaciones del repo): CERRADA** — M1 verificado.
- **Fase PC-F-B (espique del runtime local): EN CURSO** — B.1, B.2, B.4 y
  B.5 cerradas; **solo falta B.3** (PostgreSQL embebido para Windows,
  sección L independiente que corre en paralelo) para el hito M2.
- **Fase PC-F-C (cáscara Tauri 2): EN CURSO** — C.1, C.2 y C.3 cerradas:
  - C.3: **el modelo territorial de ADR-0003 en manos del usuario**:
    `perfiles.json` junto a `secretos.json` (módulo `perfiles` del motor,
    std puro, mini-JSON a mano); la cáscara **sustituyó la puerta interina
    `CONSTRUHUB_PG_URL`** — el arranque siempre lee del disco el perfil
    activo; asistente de primer uso («Isla de la Juventud» predeterminado) +
    página «Territorios» en el menú nativo (listar, alta, activación) +
    conmutación con REINICIO del runtime (`conmutar`: detener → unir →
    arrancar con la URL del activo). Comandos IPC con guarda de origen
    local: la suite servida no los invoca. **Criterio verificado: alta del
    segundo territorio («Cayo Largo del Sur») por DATOS, sin cambios de
    código, con conmutación entre bases aisladas por territorio** — prueba
    `tests/conmutacion.rs` contra el artefacto real (dos clústeres
    efímeros), corrida local 4,97 s y en la CI (job `build`).
- Repo público con licencia MIT: `Reidel-GodOfWar/construchub-suite-pc`.
- Pin sin cambios: `995a8e45…` de `suite.pin.json`.

## ▶ PRÓXIMA SECCIÓN: PC-F-C.4 — Páginas de estado y diagnóstico

**Qué hay que hacer** (criterio completo en el
[Plan Maestro §6](../planificacion/Plan-Maestro.md#6-fase-pc-f-c--cáscara-tauri-2--perfiles-territoriales-m3)):

1. Crear la rama `fase/pc-f-c-4-paginas-estado` desde `develop`.
2. Páginas locales hermanas de `paginas/arranque/` para los fallos que hoy
   quedan solo en el registro de la cáscara: error de arranque del runtime
   (con el `Fallo` del motor y el `registro_reciente` del sidecar), error de
   perfiles (registro dañado — ya diagnosticado por `FalloPerfiles`), base
   inalcanzable y runtime muerto tras quedar listo (`esperar_muerte()` es
   la puerta que dejó C.2 para esto).
3. Criterio de aceptación: **cada fallo inyectado en pruebas muestra su
   página correcta** (arranque fallido, PG caído, perfiles dañados, runtime
   muerto) — las páginas son estáticas como el resto: CSP `'self'`, español
   de Cuba, cero inline.
4. La superficie de diagnosis ya existe: `Manejable::registro_reciente` /
   `esperar_muerte`, `Fallo` con diagnóstico, `EstadoArranque.origen_local`
   para navegar a páginas nuevas desde Rust; los `eprintln!` de hoy son los
   puntos exactos donde entra cada página.
5. Cerrar: PR a `develop`, bitácora de sesión, `ESTADO-ACTUAL` apuntando a
   PC-F-C.5 (vista «Novedades» enlazada al CHANGELOG — S) y entrada en el
   `CHANGELOG`.

**Nota de dependencias:** C.4 depende de C.2 (resuelto). El humo de arranque
frio con asistente de C.3 no se repite: las páginas de estado lo sustituyen.

**Recordatorio de automatización:** los jobs de la CI cubren hasta C.3
(`higiene`, `commits`, `vendor`, `build` con ciclo de vida + conmutación
territorial, `rust` con contrato + perfiles de datos, `rust-windows`). C.4
suma las pruebas de las páginas de estado donde ya viven: junto al motor y a
la higiene de estructura si toca archivos canónicos.

## Pendientes del orquestador (no bloquean PC-F-C)

| Pendiente | Sección donde se decide | Estado |
|---|---|---|
| Semilla inicial: arranque vacío vs carga desde producción (el humo de B.5 usa el seed e2e del original como fixture de prueba — NO prejuzga la decisión) | PC-F-D.2 | Abierto |
| Firma de código del instalador | PC-F-F.3 | Abierto |
| Confirmar la cuenta titular del repo (`Reidel-GodOfWar`) como dueña definitiva | PC-F-A.3 | Abierto |
| Infra Neon del territorio `isla-juventud-db`: la alta ya existe y el endpoint Postgres es alcanzable desde el entorno del agente (sesión 2); la API `api.neon.tech` sigue sin resolver DNS desde ese entorno. Quedan por PC-F-E.2: esquemas y vistas puente equivalentes a producción. **Desde C.3 el asistente y la página de territorios ya guardan el endpoint Neon por perfil (perfiles.json, solo configuración local del usuario — directriz 2): el dato del encargo ya tiene dónde vivir.** | PC-F-E.2 | Alta resuelta; esquema pendiente |
| Conectar el endpoint del proyecto Neon en la app por la UI de perfiles — la credencial la introduce el usuario; jamás al repo | PC-F-C.3 / PC-F-E.2 | **C.3 resuelto: la UI de perfiles ya lo recoge** |
| B.3 (PostgreSQL embebido para Windows): sección L independiente en paralelo — el hito M2 no cierra hasta que aterrice | PC-F-B.3 | Abierto |

## Recordatorios de método (AGENTS.md)

- Commits: Conventional Commits **en español** + `--author="Reidel Alcántara
  Castellano <reidelalcantarac@gmail.com>"` + `Co-authored-by: ZCode <zcode@z.ai>`.
- Directriz 2: ningún secreto en el repo (el job `secretos` de la CI lo caza
  — hasta las URLs de prueba con clave se ensamblan por partes en el fuente).
- El original se consulta, no se modifica (ADR-0004).
