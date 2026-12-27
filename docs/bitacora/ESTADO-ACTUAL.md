# ESTADO ACTUAL — dónde continuar

> Puntero vivo del proyecto (AGENTS.md §0). Se actualiza al cierre de CADA
> sesión. Si perdiste el contexto: lee `AGENTS.md`, este archivo, la bitácora
> de la última sesión y la sección indicada del Plan Maestro. Después
> continúa exactamente donde dice «PRÓXIMA SECCIÓN».

**Última actualización:** 2026-12-27 (sesión 11) · **Bitácora vigente:**
[`2026-12-27-sesion-11-pc-f-b-3.md`](2026-12-27-sesion-11-pc-f-b-3.md)

## Dónde estamos

- **Fase PC-F-0 (investigación y planificación): CERRADA** — M0 verificado.
- **Fase PC-F-A (fundaciones del repo): CERRADA** — M1 verificado.
- **Fase PC-F-B (espique del runtime local): CERRADA** — **M2 verificado
  con el cierre de B.3 en la sesión 11**: la línea zonky embedded-postgres
  17.12.0 pineada en `scripts/pg.pin.json` (Maven Central, URL
  reproducible + SHA-256 — ADR-0004 aplicado a los binarios), materializada
  y gobernada por `scripts/pg-embebido.mjs` (initdb del clúster en
  `%APPDATA%`, `pg_ctl` con puerto dinámico solo en `127.0.0.1`, parada
  `-m fast`, sin servicios ni permisos elevados). **Criterio verificado en
  el job `pg-windows` de la CI (windows-latest): PG local acepta
  conexiones TCP (5/5), arranque en frío 2,7 s + 0,3 s, arranque en
  caliente 0,3 s, parada limpia sin huérfanos, 100,3 MiB en disco / 22,8
  MiB de descarga.** La URL del clúster
  (`postgresql://suite@127.0.0.1:<puerto>/postgres`) entra por la MISMA
  puerta de la guarda de PG del motor — nada de `orquestacion/` cambió.
- **Fase PC-F-C (cáscara Tauri 2): CERRADA** — C.1–C.5 · M3 verificado
  (cierre y detalle por sección en la bitácora de la sesión 10).
- Repo público con licencia MIT: `Reidel-GodOfWar/construchub-suite-pc`.
- Pin sin cambios: `995a8e45…` de `suite.pin.json`.

## ▶ PRÓXIMA SECCIÓN: PC-F-D.1 — Primer arranque por perfil con migraciones idempotentes

**Qué hay que hacer** (criterio completo en el
[Plan Maestro §7](../planificacion/Plan-Maestro.md#7-fase-pc-f-d--persistencia-local-m4)):

1. Crear la rama `fase/pc-f-d-1-migraciones` desde `develop`.
2. La creación de la base del territorio + `prisma migrate deploy`
   IDEMPOTENTE por perfil (el original sigue siendo el dueño único de las
   migraciones — hoy la orquestación de C.2 ya corre `migrate deploy` en
   cada arranque: D.1 convierte esa corrida en la del PRIMER arranque por
   perfil y la hace no-repetida en los siguientes).
3. Criterio de aceptación: **el segundo arranque no re-aplica nada**;
   bitácora con evidencia.
4. Ojo (decisión de PC-F-D.2, NO prejuzgarla aquí): la semilla inicial
   (arranque vacío vs carga desde producción) es decisión del
   orquestador — el humo de B.5 usa el seed e2e del original como
   FIXTURE de prueba, nada más.
5. Cerrar: PR a `develop`, bitácora de sesión, `ESTADO-ACTUAL` apuntando
   a PC-F-D.2 y entrada en el `CHANGELOG`.

**Nota de dependencia:** la URL de la base por perfil ya existe (C.3,
`perfiles.json`); el clúster embebido de B.3 YA ATERIZÓ y entra por la
misma puerta de la guarda de PG — D.1 puede consumirlo cuando decida el
cableado (quién arranca el clúster del territorio y cómo persiste su
puerto: decisión de D.1, la puerta y el clúster ya existen).

## Pendientes del orquestador (no bloquean PC-F-D)

| Pendiente | Sección donde se decide | Estado |
|---|---|---|
| Semilla inicial: arranque vacío vs carga desde producción (el humo de B.5 usa el seed e2e del original como fixture de prueba — NO prejuzga la decisión) | PC-F-D.2 | Abierto |
| Cableado del clúster embebido con el arranque de la app (quién llama a `pg-embebido.mjs --arrancar` y cómo persiste el puerto por territorio) | PC-F-D.1 / PC-F-F.1 | Abierto (puerta y clúster ya existen) |
| Recorte fino de `share/` del PG embebido (~25 MiB de locales) con la medición en frío ya publicada | PC-F-F.1 | Abierto |
| Firma de código del instalador | PC-F-F.3 | Abierto |
| Confirmar la cuenta titular del repo (`Reidel-GodOfWar`) como dueña definitiva | PC-F-A.3 | Abierto |
| Infra Neon del territorio `isla-juventud-db`: la alta ya existe y el endpoint Postgres es alcanzable desde el entorno del agente (sesión 2); la API `api.neon.tech` sigue sin resolver DNS desde ese entorno. Quedan por PC-F-E.2: esquemas y vistas puente equivalentes a producción. La UI de perfiles ya guarda el endpoint Neon por perfil (perfiles.json, solo configuración local del usuario — directriz 2) | PC-F-E.2 | Alta resuelta; esquema pendiente |
| Conectar el endpoint del proyecto Neon en la app por la UI de perfiles — la credencial la introduce el usuario; jamás al repo | PC-F-C.3 / PC-F-E.2 | Resuelto en su mitad local (C.3) |

## Recordatorios de método (AGENTS.md)

- Commits: Conventional Commits **en español** + `--author="Reidel Alcántara
  Castellano <reidelalcantarac@gmail.com>"` + `Co-authored-by: ZCode <zcode@z.ai>`.
- Directriz 2: ningún secreto en el repo (el job `secretos` de la CI lo caza
  — hasta las URLs de prueba con clave se ensamblan por partes en el fuente).
- El original se consulta, no se modifica (ADR-0004).
