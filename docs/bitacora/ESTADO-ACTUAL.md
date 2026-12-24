# ESTADO ACTUAL — dónde continuar

> Puntero vivo del proyecto (AGENTS.md §0). Se actualiza al cierre de CADA
> sesión. Si perdiste el contexto: lee `AGENTS.md`, este archivo, la bitácora
> de la última sesión y la sección indicada del Plan Maestro. Después
> continúa exactamente donde dice «PRÓXIMA SECCIÓN».

**Última actualización:** 2026-12-25 (sesión 5) · **Bitácora vigente:**
[`2026-12-25-sesion-5-pc-f-b-5.md`](2026-12-25-sesion-5-pc-f-b-5.md)

## Dónde estamos

- **Fase PC-F-0 (investigación y planificación): CERRADA** — M0 verificado.
- **Fase PC-F-A (fundaciones del repo): CERRADA** — M1 verificado.
- **Fase PC-F-B (espique del runtime local): EN CURSO** — B.1, B.2, B.4 y
  B.5 cerradas:
  - B.1: `scripts/vendor.mjs` materializa el clon del pin (idempotente, SHA
    verificado, solo-lectura) y el job `vendor` de la CI lo reproduce.
  - B.2: `scripts/build.mjs` produce el artefacto standalone del shell
    versionado por el pin (`dist/plataforma-standalone-995a8e4525db/`)
    aplicando el overlay `plataforma-standalone` y revirtiendo el vendor
    prístino; el humo (`scripts/humo-standalone.mjs`) demostró el criterio
    con secretos efímeros en memoria (5/5 sondeos).
  - B.4: `sidecar/` convirtió el humo en producto — `arrancarSidecar()`
    (CLI + API) arranca el artefacto contra una base PostgreSQL local por
    TCP con secretos de sesión generados al PRIMER arranque en la
    configuración del usuario (`%APPDATA%` y equivalentes; 0600, escritura
    atómica, reutilizados en cada arranque), puerto dinámico,
    `HOSTNAME=127.0.0.1` fijo, guarda de salud con reintentos sobre
    `/gestion/api/health` y guarda anti-Neon (URLs `neon.tech` rechazadas).
    Contrato para PC-F-C.2: línea máquina `SIDECAR_LISTO <url>` + códigos
    de salida 0/1/2. Prueba de aceptación ejecutable: 9/9 verdes en local
    y en la CI (job `build`).
  - B.5: **el humo offline end-to-end cerró la propiedad central del
    proyecto (ADR-0002)** — `scripts/humo-offline.mjs` monta el runtime
    completo (PG efímero + migraciones + usuario sembrado con el seed e2e
    del original vía bun + sidecar de B.4) y recorre el flujo del usuario:
    ingresar → panel → `/gestion`, `/precons`, `/obra`, con controles
    negativos (guard sin cookie, revocación tras sign-out) y barrido de
    secretos en el registro. **14/14 verdes con la red cortada de verdad**
    (namespace de red solo-loopback, `--red-cortada` verifica que DNS y
    TCP exteriores fallan antes de correr; comando exacto en el encabezado
    del script y en la bitácora). La CI reproduce el flujo en el job
    `build` (con `oven-sh/setup-bun@v2` para el seed). Hallazgo para
    PC-F-C: la cookie de sesión es `plataforma.session_token` (HttpOnly,
    SameSite=Lax, sin Secure) — la WebView la usa tal cual sobre
    `http://127.0.0.1`.
- **El hito M2 NO cierra todavía**: falta B.3 (PostgreSQL embebido para
  Windows, sección L independiente que corre en paralelo). El camino
  crítico sigue por PC-F-C, que no depende de B.3 (el sidecar consume
  cualquier PG local por TCP).
- Repo público con licencia MIT: `Reidel-GodOfWar/construchub-suite-pc`.
- Pin sin cambios: `995a8e45…` de `suite.pin.json`.

## ▶ PRÓXIMA SECCIÓN: PC-F-C.1 — Andamio `src-tauri/`

**Qué hay que hacer** (criterio completo en el
[Plan Maestro §6](../planificacion/Plan-Maestro.md#6-fase-pc-f-c--cáscara-tauri-2--perfiles-territoriales-m3)):

1. Crear la rama `fase/pc-f-c-1-andamio-tauri` desde `develop`.
2. Andamio Tauri 2 en `src-tauri/`: ventana 1440×900 (mínimo 1024×700),
   CSP apretada a `127.0.0.1` + assets locales, iconos, `identifier`
   propio del escritorio.
3. Por ahora la ventana puede cargar una página local estática de
   «arranque» (la orquestación del sidecar llega en C.2; el contrato ya
   está listo: línea máquina `SIDECAR_LISTO <url>` + códigos 0/1/2).
4. Criterio de aceptación: app nativa abre la suite local;
   `cargo fmt`/`clippy` verdes en CI (jobs nuevos de Rust — directriz 3;
   dependabot puede sumar el ecosistema cargo cuando exista `Cargo.toml`).
5. Cerrar: PR a `develop`, bitácora de sesión, `ESTADO-ACTUAL` apuntando a
   PC-F-C.2 (orquestación Rust del runtime) y entrada en el `CHANGELOG`.

**Nota de dependencias:** C.1 depende de B.5 (resuelto). B.3 (PostgreSQL
embebido) sigue disponible como sección paralela — quien la tome debe
leer su criterio en el Plan Maestro §5 (binarios portables, init del
clúster en `%APPDATA%`, arranque/parada limpios) y sabe que el sidecar ya
la espera por `--pg-url` por TCP.

**Recordatorio de automatización:** los jobs de la CI (`higiene`,
`commits`, `vendor`, `build`) cubren B.1/B.2/B.4/B.5; PC-F-C.1 suma los
jobs de Rust (`fmt`/`clippy`) que el plan maestro pide para la fase
(directriz 3) — con `Cargo.toml` en el repo, valorar reactivar el
ecosistema cargo de dependabot (registro del CHANGELOG 0.1.0).

## Pendientes del orquestador (no bloquean PC-F-B)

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
