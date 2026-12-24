# ESTADO ACTUAL — dónde continuar

> Puntero vivo del proyecto (AGENTS.md §0). Se actualiza al cierre de CADA
> sesión. Si perdiste el contexto: lee `AGENTS.md`, este archivo, la bitácora
> de la última sesión y la sección indicada del Plan Maestro. Después
> continúa exactamente donde dice «PRÓXIMA SECCIÓN».

**Última actualización:** 2026-12-25 (sesión 4) · **Bitácora vigente:**
[`2026-12-25-sesion-4-pc-f-b-4.md`](2026-12-25-sesion-4-pc-f-b-4.md)

## Dónde estamos

- **Fase PC-F-0 (investigación y planificación): CERRADA** — M0 verificado.
- **Fase PC-F-A (fundaciones del repo): CERRADA** — M1 verificado.
- **Fase PC-F-B (espique del runtime local): EN CURSO** — PC-F-B.1, B.2 y
  B.4 cerradas:
  - B.1: `scripts/vendor.mjs` materializa el clon del pin (idempotente, SHA
    verificado, solo-lectura) y el job `vendor` de la CI lo reproduce.
  - B.2: `scripts/build.mjs` produce el artefacto standalone del shell
    versionado por el pin (`dist/plataforma-standalone-995a8e4525db/`)
    aplicando el overlay `plataforma-standalone` y revirtiendo el vendor
    prístino; el humo (`scripts/humo-standalone.mjs`) demostró el criterio
    con secretos efímeros en memoria (5/5 sondeos).
  - B.4: **`sidecar/` convirtió el humo en producto** — `arrancarSidecar()`
    (CLI + API) arranca el artefacto contra una base PostgreSQL local por
    TCP con secretos de sesión generados al PRIMER arranque en la
    configuración del usuario (`%APPDATA%` y equivalentes; 0600, escritura
    atómica, reutilizados en cada arranque), puerto dinámico,
    `HOSTNAME=127.0.0.1` fijo, guarda de salud con reintentos sobre
    `/gestion/api/health` y guarda anti-Neon (URLs `neon.tech` rechazadas).
    Contrato para PC-F-C.2: línea máquina `SIDECAR_LISTO <url>` + códigos
    de salida 0/1/2. Prueba de aceptación ejecutable: 9/9 verdes en local
    (el criterio «la suite conecta a la base local; /gestion/api/health
    responde 200» verificado con la suite real + migraciones del vendor);
    la CI la corre en el job `build`.
- Repo público con licencia MIT: `Reidel-GodOfWar/construchub-suite-pc`.
- Pin sin cambios: `995a8e45…` de `suite.pin.json`.

## ▶ PRÓXIMA SECCIÓN: PC-F-B.5 — Humo offline end-to-end

**Qué hay que hacer** (criterio completo en el
[Plan Maestro §5](../planificacion/Plan-Maestro.md#5-fase-pc-f-b--espique-del-runtime-local-m2)):

1. Crear la rama `fase/pc-f-b-5-humo-offline` desde `develop`.
2. Humo end-to-end con la red cortada: ingresar → panel → `/gestion`,
   `/precons`, `/obra` usando el sidecar de B.4 (que ya arranca la suite
   contra PG local). La sesión de usuario debe crearse y usarse SIN ninguna
   salida a internet — es la prueba de la propiedad central del proyecto
   (ADR-0002: 100% offline).
3. Criterio de aceptación: flujo completo offline; evidencia en bitácora
   con capturas/registro (la corrida de la CI con la red intacta demuestra
   el flujo; la evidencia offline plena — red cortada de verdad — se
   documenta en la bitácora con la corrida local del agente).
4. Cerrar: PR a `develop`, bitácora de sesión, `ESTADO-ACTUAL` apuntando a
   PC-F-C.1 (andamio Tauri; requiere B.5 cerrado) y entrada en el
   `CHANGELOG`.

**Nota de dependencias:** B.5 solo depende de B.4 (resuelto). B.3
(PostgreSQL embebido para Windows) sigue en paralelo como sección L
independiente — para el humo offline sirve cualquier PG local por TCP (el
patrón efímero del humo), igual que para B.4.

**Recordatorio de automatización:** los jobs de la CI (`higiene`, `commits`,
`vendor`, `build`) ya cubren B.1/B.2/B.4; B.5 suma su humo end-to-end al
alcance que pida (directriz 3) — el flujo con sesión real puede ir en el
job `build` o en uno propio si el tiempo de corrida lo amerita.

## Pendientes del orquestador (no bloquean PC-F-B)

| Pendiente | Sección donde se decide | Estado |
|---|---|---|
| Semilla inicial: arranque vacío vs carga desde producción | PC-F-D.2 | Abierto |
| Firma de código del instalador | PC-F-F.3 | Abierto |
| Confirmar la cuenta titular del repo (`Reidel-GodOfWar`) como dueña definitiva | PC-F-A.3 | Abierto |
| Infra Neon del territorio `isla-juventud-db`: la alta ya existe (credencial compartida por el propietario por canal privado — jamás en el repo, directriz 2) y el endpoint Postgres es alcanzable desde el entorno del agente (sesión 2); la API `api.neon.tech` sigue sin resolver DNS desde ese entorno. Quedan por PC-F-E.2: esquemas y vistas puente equivalentes a producción | PC-F-E.2 | Alta resuelta; esquema pendiente |
| Conectar el endpoint del proyecto Neon en la app por la UI de perfiles — la credencial la introduce el usuario; jamás al repo | PC-F-C.3 / PC-F-E.2 | Abierto |

## Recordatorios de método (AGENTS.md)

- Commits: Conventional Commits **en español** + `--author="Reidel Alcántara
  Castellano <reidelalcantarac@gmail.com>"` + `Co-authored-by: ZCode <zcode@z.ai>`.
- Directriz 2: ningún secreto en el repo (el job `secretos` de la CI lo caza).
- El original se consulta, no se modifica (ADR-0004).
