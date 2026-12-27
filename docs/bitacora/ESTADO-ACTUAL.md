# ESTADO ACTUAL — dónde continuar

> Puntero vivo del proyecto (AGENTS.md §0). Se actualiza al cierre de CADA
> sesión. Si perdiste el contexto: lee `AGENTS.md`, este archivo, la bitácora
> de la última sesión y la sección indicada del Plan Maestro. Después
> continúa exactamente donde dice «PRÓXIMA SECCIÓN».

**Última actualización:** 2026-12-28 (sesión 12) · **Bitácora vigente:**
[`2026-12-28-sesion-12-pc-f-d-1.md`](2026-12-28-sesion-12-pc-f-d-1.md)

## Dónde estamos

- **Fase PC-F-0 (investigación y planificación): CERRADA** — M0 verificado.
- **Fase PC-F-A (fundaciones del repo): CERRADA** — M1 verificado.
- **Fase PC-F-B (espique del runtime local): CERRADA** — M2 verificado
  (cierre en la sesión 11 con B.3: el clúster embebido de Windows).
- **Fase PC-F-C (cáscara Tauri 2): CERRADA** — C.1–C.5 · M3 verificado
  (cierre y detalle por sección en la bitácora de la sesión 10).
- **Fase PC-F-D (persistencia local): ABIERTA — D.1 CERRADA** (sesión 12,
  bitácora vigente): la base del TERRITORIO nace en el propio arranque
  (`CREATE DATABASE` del motor contra la base de mantenimiento, con un
  cliente mínimo del protocolo de PostgreSQL — std puro, la línea de
  binarios del pin no trae `createdb`/`psql`) y las migraciones del original
  del vendor del pin se aplican SOLO si falta alguna (la tabla
  `_prisma_migrations` de la base es la verdad única, no un marcador).
  **Criterio verificado en local (PG efímero + artefacto real del pin):
  el segundo arranque no re-aplica nada (11/11 ya en la base, «sin tocar
  prisma»), sin rastro de «primera vez» ni re-creación, con ambos arranques
  sirviendo la suite (salud 200) y cerrando limpio** — y el ciclo de vida
  de C.2 bajó de ~34 s a 17,6 s (los arranques sucesivos ya no pagan
  pnpm+prisma). La CI reproduce el criterio en el job `build`
  (`--test migraciones`).
- Repo público con licencia MIT: `Reidel-GodOfWar/construchub-suite-pc`.
- Pin sin cambios: `995a8e45…` de `suite.pin.json`.

## ▶ PRÓXIMA SECCIÓN: PC-F-D.2 — Semilla inicial (DECISIÓN DEL ORQUESTADOR)

**Qué hay que hacer** (criterio completo en el
[Plan Maestro §7](../planificacion/Plan-Maestro.md#7-fase-pc-f-d--persistencia-local-m4)):

1. Crear la rama `fase/pc-f-d-2-semilla` desde `develop`.
2. **LA DECISIÓN QUE ABRE LA SECCIÓN ES DEL ORQUESTADOR, NO DEL AGENTE**:
   (a) arranque vacío o (b) carga inicial desde las bases de producción; si
   (b), procedimiento verificable con SHA-256 (patrón F-0.3 del original).
   Plantearla al orquestador con el costo/beneficio de cada opción ANTES de
   codificar.
3. Criterio de aceptación: **la opción elegida ejecuta y se verifica con
   conteos**; bitácora con evidencia.
4. Nota de alcance: el humo de B.5 usa el seed e2e del original como
   FIXTURE de prueba — NO prejuzga la decisión de producción.
5. Cerrar: PR a `develop`, bitácora de sesión, `ESTADO-ACTUAL` apuntando
   a PC-F-D.3 y entrada en el `CHANGELOG`.

**Nota de dependencia:** la base del territorio ya NACE por nombre propio
en la URL del perfil (D.1: se crea si falta, se migra solo si falta) —
D.2 solo decide QUÉ DATOS entran en ella la primera vez.

## Pendientes del orquestador (no bloquean PC-F-D)

| Pendiente | Sección donde se decide | Estado |
|---|---|---|
| Semilla inicial: arranque vacío vs carga desde producción (el humo de B.5 usa el seed e2e del original como fixture de prueba — NO prejuzga la decisión) | PC-F-D.2 | **Abierto — es la PRÓXIMA sección** |
| Cableado del clúster embebido con el arranque de la app (quién llama a `pg-embebido.mjs --arrancar` y cómo persiste el puerto por territorio) | PC-F-D.1 / PC-F-F.1 | Abierto (puerta y clúster ya existen; con D.1 la URL del perfil puede nombrar una base inexistente y el arranque la crea — el cableado no exige cambios de código) |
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
