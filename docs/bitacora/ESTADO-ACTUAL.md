# ESTADO ACTUAL — dónde continuar

> Puntero vivo del proyecto (AGENTS.md §0). Se actualiza al cierre de CADA
> sesión. Si perdiste el contexto: lee `AGENTS.md`, este archivo, la bitácora
> de la última sesión y la sección indicada del Plan Maestro. Después
> continúa exactamente donde dice «PRÓXIMA SECCIÓN».

**Última actualización:** 2026-12-27 (sesión 9) · **Bitácora vigente:**
[`2026-12-27-sesion-9-pc-f-c-4.md`](2026-12-27-sesion-9-pc-f-c-4.md)

## Dónde estamos

- **Fase PC-F-0 (investigación y planificación): CERRADA** — M0 verificado.
- **Fase PC-F-A (fundaciones del repo): CERRADA** — M1 verificado.
- **Fase PC-F-B (espique del runtime local): EN CURSO** — B.1, B.2, B.4 y
  B.5 cerradas; **solo falta B.3** (PostgreSQL embebido para Windows,
  sección L independiente que corre en paralelo) para el hito M2.
- **Fase PC-F-C (cáscara Tauri 2): EN CURSO** — C.1, C.2, C.3 y C.4
  cerradas; **solo falta C.5 (S)** para el hito M3:
  - C.4: **los fallos del escritorio ya tienen su página** — cuatro
    hermanas estáticas de `paginas/arranque/` (fallo-arranque, fallo-base,
    fallo-perfiles, fallo-muerte) con el mapeo «fallo → página» y el armado
    del diagnóstico en el MOTOR (`diagnostico.rs`, std puro, probado con
    `cargo test`); la cáscara guarda el diagnóstico y navega, las páginas
    lo pintan por IPC (`diagnostico_leer`, guarda de origen local) y
    reintentan por el MISMO camino de conmutación de C.3. **Vigía de
    muerte**: la puerta `esperar_muerte` de C.2 convertida en página
    (código de salida + registro reciente), con la cancelación que SIEMPRE
    precede al `detener` como discriminador del apagado pedido. La página
    de arranque muestra el TERRITORIO que arranca (deuda de la sesión 8
    saldada). **Criterio verificado: cada fallo inyectado en pruebas
    muestra SU página** (arranque fallido, PG caído, perfiles dañados,
    runtime muerto — prueba `tests/diagnostico.rs`, corrida local 1,19 s
    y en la CI job `rust`).
- Repo público con licencia MIT: `Reidel-GodOfWar/construchub-suite-pc`.
- Pin sin cambios: `995a8e45…` de `suite.pin.json`.

## ▶ PRÓXIMA SECCIÓN: PC-F-C.5 — Vista «Novedades» enlazada al CHANGELOG

**Qué hay que hacer** (criterio completo en el
[Plan Maestro §6](../planificacion/Plan-Maestro.md#6-fase-pc-f-c--cáscara-tauri-2--perfiles-territoriales-m3)):

1. Crear la rama `fase/pc-f-c-5-novedades` desde `develop`.
2. La vista «Novedades» dentro de la app (directriz 5 de AGENTS.md: «se
   enlaza desde la app»), con el patrón `changelog.ts` del módulo Control
   de Obra del original como referencia de forma (leer el CHANGELOG de
   Keep-a-Changelog y mostrarlo) — pero SIN tocar el original (ADR-0004):
   es una página LOCAL de la cáscara que consume el `CHANGELOG.md` del
   repo. Ojo: empaquetado aparte, el CHANGELOG no viaja hoy en `frontendDist`
   (decidir cómo llega el archivo al binario y documentarlo).
3. Superficie natural ya existente: el MENÚ nativo («Novedades…» junto a
   «Territorios…») — la suite no se toca.
4. Criterio de aceptación: **el CHANGELOG del repo se muestra dentro de la
   app** (sección a sección, Keep-a-Changelog).
5. Cerrar: PR a `develop`, bitácora de sesión, `ESTADO-ACTUAL` apuntando a
   PC-F-D.1 (primer arranque por perfil con migraciones — M3 cerrado con
   C.5) y entrada en el `CHANGELOG`.

**Nota de cierre de fase:** con C.5 el hito M3 queda verificado — la
próxima sección grande es PC-F-D.1 (persistencia: migraciones idempotentes
por perfil), cuya dependencia (C.3) ya está resuelta. B.3 sigue en paralelo
como único faltante de M2.

## Pendientes del orquestador (no bloquean PC-F-C)

| Pendiente | Sección donde se decide | Estado |
|---|---|---|
| Semilla inicial: arranque vacío vs carga desde producción (el humo de B.5 usa el seed e2e del original como fixture de prueba — NO prejuzga la decisión) | PC-F-D.2 | Abierto |
| Firma de código del instalador | PC-F-F.3 | Abierto |
| Confirmar la cuenta titular del repo (`Reidel-GodOfWar`) como dueña definitiva | PC-F-A.3 | Abierto |
| Infra Neon del territorio `isla-juventud-db`: la alta ya existe y el endpoint Postgres es alcanzable desde el entorno del agente (sesión 2); la API `api.neon.tech` sigue sin resolver DNS desde ese entorno. Quedan por PC-F-E.2: esquemas y vistas puente equivalentes a producción. La UI de perfiles ya guarda el endpoint Neon por perfil (perfiles.json, solo configuración local del usuario — directriz 2) | PC-F-E.2 | Alta resuelta; esquema pendiente |
| Conectar el endpoint del proyecto Neon en la app por la UI de perfiles — la credencial la introduce el usuario; jamás al repo | PC-F-C.3 / PC-F-E.2 | Resuelto en su mitad local (C.3) |
| B.3 (PostgreSQL embebido para Windows): sección L independiente en paralelo — el hito M2 no cierra hasta que aterrice; mientras tanto la página «fallo-base» (C.4) es la guía del usuario cuya base no responde | PC-F-B.3 | Abierto |

## Recordatorios de método (AGENTS.md)

- Commits: Conventional Commits **en español** + `--author="Reidel Alcántara
  Castellano <reidelalcantarac@gmail.com>"` + `Co-authored-by: ZCode <zcode@z.ai>`.
- Directriz 2: ningún secreto en el repo (el job `secretos` de la CI lo caza
  — hasta las URLs de prueba con clave se ensamblan por partes en el fuente).
- El original se consulta, no se modifica (ADR-0004).
