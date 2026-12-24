# ESTADO ACTUAL — dónde continuar

> Puntero vivo del proyecto (AGENTS.md §0). Se actualiza al cierre de CADA
> sesión. Si perdiste el contexto: lee `AGENTS.md`, este archivo, la bitácora
> de la última sesión y la sección indicada del Plan Maestro. Después
> continúa exactamente donde dice «PRÓXIMA SECCIÓN».

**Última actualización:** 2026-12-25 (sesión 3) · **Bitácora vigente:**
[`2026-12-25-sesion-3-pc-f-b-2.md`](2026-12-25-sesion-3-pc-f-b-2.md)

## Dónde estamos

- **Fase PC-F-0 (investigación y planificación): CERRADA** — M0 verificado.
- **Fase PC-F-A (fundaciones del repo): CERRADA** — M1 verificado.
- **Fase PC-F-B (espique del runtime local): EN CURSO** — PC-F-B.1 y
  PC-F-B.2 cerradas:
  - B.1: `scripts/vendor.mjs` materializa el clon del pin (idempotente, SHA
    verificado, solo-lectura) y el job `vendor` de la CI lo reproduce.
  - B.2: `scripts/build.mjs` produce el artefacto standalone del shell
    versionado por el pin (`dist/plataforma-standalone-995a8e4525db/`,
    128,9 MiB con MANIFEST), aplicando el overlay `plataforma-standalone`
    (contrato `aplicar.mjs`) y revirtiendo el vendor prístino; el humo
    (`scripts/humo-standalone.mjs`) demostró el criterio: `node
    standalone/apps/plataforma/server.js` sirve el shell en 127.0.0.1
    contra un PostgreSQL efímero local — 5/5 sondeos, incluida la cadena
    Prisma `PrismaPg` → PG local por TCP (hipótesis del ADR-0002). El job
    `build` de la CI reproduce build + humo en cada push.
- Repo público con licencia MIT: `Reidel-GodOfWar/construchub-suite-pc`.
- Pin sin cambios: `995a8e45…` de `suite.pin.json`.

## ▶ PRÓXIMA SECCIÓN: PC-F-B.4 — Sidecar Node

**Qué hay que hacer** (criterio completo en el
[Plan Maestro §5](../planificacion/Plan-Maestro.md#5-fase-pc-f-b--espique-del-runtime-local-m2)):

1. Crear la rama `fase/pc-f-b-4-sidecar-node` desde `develop`.
2. Convertir el humo de B.2 en producto: un módulo sidecar (pegamento de
   este repo) que arranque el artefacto standalone con `DATABASE_URL`
   local — la URL sin «neon.tech» ya selecciona la rama `PrismaPg` del
   original (`src/lib/db.ts`), sin tocar una línea del original.
3. Secretos de sesión generados al PRIMER ARRANQUE y guardados en la
   configuración local del usuario (`%APPDATA%` en Windows; equivalente
   local en otros SO para pruebas) — JAMÁS en el repo (directriz 2). El
   humo de B.2 ya ensayó el patrón con secretos efímeros en memoria;
   B.4 los persiste con permisos de usuario.
4. Puertos dinámicos y guardas de salud (reintentos sobre
   `/gestion/api/health`) — base de lo que PC-F-C.2 orquestará desde Rust.
5. Criterio de aceptación: la suite conecta a la base local y
   `/gestion/api/health` responde 200.
6. Cerrar: PR a `develop`, bitácora de sesión, `ESTADO-ACTUAL` apuntando a
   PC-F-B.5 (humo offline end-to-end) y entrada en el `CHANGELOG`.

**Nota de dependencias:** B.4 depende de B.2 (resuelto) y B.3 (PostgreSQL
embebido para Windows, sección L independiente). Para DESARROLLAR el sidecar
sirve cualquier PG local por TCP (el humo de B.2 lo demuestra con un clúster
efímero); la integración con el PG embebido de B.3 en `%APPDATA%` se cierra
cuando B.3 aterrice — si B.3 avanza en paralelo (otra sesión), mejor; el
orden B.4 → B.5 también queda válido porque B.5 (humo offline) es corto.

**Recordatorio de automatización:** los jobs de la CI (`higiene`, `commits`,
`vendor`, `build`) ya cubren B.1/B.2; B.4 suma sus pruebas del sidecar al
job que su alcance pida (directriz 3).

## Pendientes del orquestador (no bloquean PC-F-B)

| Pendiente | Sección donde se decide | Estado |
|---|---|---|
| Semilla inicial: arranque vacío vs carga desde producción | PC-F-D.2 | Abierto |
| Firma de código del instalador | PC-F-F.3 | Abierto |
| Confirmar la cuenta titular del repo (`Reidel-GodOfWar`) como dueño definitiva | PC-F-A.3 | Abierto |
| Infra Neon del territorio `isla-juventud-db`: la alta ya existe (credencial compartida por el propietario por canal privado — jamás en el repo, directriz 2) y el endpoint Postgres es alcanzable desde el entorno del agente (sesión 2); la API `api.neon.tech` sigue sin resolver DNS desde ese entorno. Quedan por PC-F-E.2: esquemas y vistas puente equivalentes a producción | PC-F-E.2 | Alta resuelta; esquema pendiente |
| Conectar el endpoint del proyecto Neon en la app por la UI de perfiles — la credencial la introduce el usuario; jamás al repo | PC-F-C.3 / PC-F-E.2 | Abierto |

## Recordatorios de método (AGENTS.md)

- Commits: Conventional Commits **en español** + `--author="Reidel Alcántara
  Castellano <reidelalcantarac@gmail.com>"` + `Co-authored-by: ZCode <zcode@z.ai>`.
- Directriz 2: ningún secreto en el repo (el job `secretos` de la CI lo caza).
- El original se consulta, no se modifica (ADR-0004).
