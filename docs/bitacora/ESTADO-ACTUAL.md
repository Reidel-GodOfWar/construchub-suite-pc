# ESTADO ACTUAL — dónde continuar

> Puntero vivo del proyecto (AGENTS.md §0). Se actualiza al cierre de CADA
> sesión. Si perdiste el contexto: lee `AGENTS.md`, este archivo, la bitácora
> de la última sesión y la sección indicada del Plan Maestro. Después
> continúa exactamente donde dice «PRÓXIMA SECCIÓN».

**Última actualización:** 2026-12-25 (sesión 2) · **Bitácora vigente:**
[`2026-12-25-sesion-2-pc-f-b-1.md`](2026-12-25-sesion-2-pc-f-b-1.md)

## Dónde estamos

- **Fase PC-F-0 (investigación y planificación): CERRADA** — M0 verificado.
- **Fase PC-F-A (fundaciones del repo): CERRADA** — M1 verificado.
- **Fase PC-F-B (espique del runtime local): EN CURSO** — PC-F-B.1 cerrada:
  `scripts/vendor.mjs` materializa el clon del pin (idempotente, SHA
  verificado, solo-lectura) y el job `vendor` de la CI lo reproduce; el
  pin sigue en `995a8e45…` de `suite.pin.json`.
- Repo público con licencia MIT: `Reidel-GodOfWar/construchub-suite-pc`.

## ▶ PRÓXIMA SECCIÓN: PC-F-B.2 — Build standalone de apps/plataforma

**Qué hay que hacer** (criterio completo en el
[Plan Maestro §5](../planificacion/Plan-Maestro.md#5-fase-pc-f-b--espique-del-runtime-local-m2)):

1. Crear la rama `fase/pc-f-b-2-build-standalone` desde `develop`.
2. Escribir el script de build (pauta: `scripts/build.mjs`): aplica los
   overlays de `overlays/` sobre el vendor (empezando por el ya documentado
   `plataforma-standalone`, que añade `output: 'standalone'` al
   `next.config.ts` del shell), corre la instalación y el build del original
   (`pnpm install` + el build de `apps/plataforma`, que ya trae sus pasos de
   Prisma), y **revierte el vendor al SHA del pin** al terminar
   (`git checkout -- .` — el árbol vuelve prístino).
3. Versionar el artefacto standalone con el SHA del pin (trazabilidad
   ADR-0004: un artefacto siempre remite al punto exacto del original).
4. Sumar a la CI la verificación del build según alcance (directriz 3; ver
   la nota del plan sobre peso/tiempo del runner).
5. Criterio de aceptación: `node .next/standalone/server.js` sirve el panel
   en `127.0.0.1` con un PostgreSQL efímero local levantado para la prueba.
6. Cerrar: PR a `develop`, bitácora de sesión, `ESTADO-ACTUAL` apuntando a
   PC-F-B.4 (B.3 es independiente: puede avanzar en paralelo si hay otra
   sesión disponible) y entrada en el `CHANGELOG`.

**Referencia del overlay:** `overlays/plataforma-standalone/README.md`
documenta exactamente qué toca y qué respeta (bases `/precons` `/obra`
`/gestion` intactas — runtime local fiel, ADR-0002).

## Pendientes del orquestador (no bloquean PC-F-B)

| Pendiente | Sección donde se decide | Estado |
|---|---|---|
| Semilla inicial: arranque vacío vs carga desde producción | PC-F-D.2 | Abierto |
| Firma de código del instalador | PC-F-F.3 | Abierto |
| Confirmar la cuenta titular del repo (`Reidel-GodOfWar`) como dueño definitiva | PC-F-A.3 | Abierto |
| Infra Neon del territorio `isla-juventud-db`: la alta ya existe (el propietario compartió la credencial por canal privado — jamás en el repo, directriz 2) y el entorno del agente SÍ alcanza el endpoint Postgres (DNS resuelto, TCP 5432 en ~240 ms, sonda SSLRequest respondida con `S`; evidencia en la bitácora de la sesión 2). Quedan por PC-F-E.2: esquemas y vistas puente equivalentes a producción | PC-F-E.2 | Alta resuelta; esquema pendiente |
| Conectar el endpoint del proyecto Neon en la app por la UI de perfiles — la credencial la introduce el usuario; jamás al repo | PC-F-C.3 / PC-F-E.2 | Abierto |

## Recordatorios de método (AGENTS.md)

- Commits: Conventional Commits **en español** + `--author="Reidel Alcántara
  Castellano <reidelalcantarac@gmail.com>"` + `Co-authored-by: ZCode <zcode@z.ai>`.
- Directriz 2: ningún secreto en el repo (el job `secretos` de la CI lo caza).
- El original se consulta, no se modifica (ADR-0004).
