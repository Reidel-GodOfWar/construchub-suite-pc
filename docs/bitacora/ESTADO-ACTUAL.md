# ESTADO ACTUAL — dónde continuar

> Puntero vivo del proyecto (AGENTS.md §0). Se actualiza al cierre de CADA
> sesión. Si perdiste el contexto: lee `AGENTS.md`, este archivo, la bitácora
> de la última sesión y la sección indicada del Plan Maestro. Después
> continúa exactamente donde dice «PRÓXIMA SECCIÓN».

**Última actualización:** 2026-12-30 (sesión 13) · **Bitácora vigente:**
[`2026-12-30-sesion-13-pc-f-d-2.md`](2026-12-30-sesion-13-pc-f-d-2.md)

## Dónde estamos

- **Fase PC-F-0 (investigación y planificación): CERRADA** — M0 verificado.
- **Fase PC-F-A (fundaciones del repo): CERRADA** — M1 verificado.
- **Fase PC-F-B (espique del runtime local): CERRADA** — M2 verificado
  (cierre en la sesión 11 con B.3: el clúster embebido de Windows).
- **Fase PC-F-C (cáscara Tauri 2): CERRADA** — C.1–C.5 · M3 verificado
  (cierre y detalle por sección en la bitácora de la sesión 10).
- **Fase PC-F-D (persistencia local): ABIERTA — D.1 y D.2 CERRADAS.**
  D.1 (sesión 12): la base del TERRITORIO nace en el propio arranque
  (`CREATE DATABASE` del motor contra la base de mantenimiento, con el
  cliente mínimo del protocolo de PostgreSQL — std puro, extraído a
  `protocolo_pg.rs` en la sesión 13) y las migraciones del original del
  vendor del pin se aplican SOLO si falta alguna (la tabla
  `_prisma_migrations` de la base es la verdad única, no un marcador).
  D.2 (sesión 13): **la decisión del orquestador quedó tomada — ARRANQUE
  VACÍO** — la base de cada territorio nace sin dato de producción y el
  PRIMER arranque siembra (capa de pegamento, sin tocar el original) al
  administrador inicial: credenciales generadas al vuelo
  (`sidecar/semilla.mjs`: contraseña legible + hash en el formato EXACTO
  del better-auth del pin — scrypt N=16384 r=16 p=1, «salt:clave» en hex),
  registro local por territorio (`semilla-<base>.json`, 0600, jamás en el
  repo) y entrega POR PANTALLA una sola vez (página de credenciales de la
  cáscara con copiado, que abre antes que la suite mientras haya entrega
  pendiente).
  **Criterio verificado en local (PG efímero + artefacto real del pin) CON
  CONTEOS Y CON EL INGRESO REAL: el primer arranque siembra (1 usuario
  admin + 1 cuenta credential en la línea del registro) y la prueba INICIA
  SESIÓN contra la suite del pin con esas credenciales (200 + cookie +
  panel que saluda al «Administrador») — el hash, demostrado de punta a
  punta; el segundo arranque no siembra nada (la base ya tenía usuarios:
  1) y conserva las credenciales; la contraseña barrida del registro de
  ambos arranques (directriz 2).** La CI reproduce el criterio en el job
  `build` (`--test semilla`).
- Repo público con licencia MIT: `Reidel-GodOfWar/construchub-suite-pc`.
- Pin sin cambios: `995a8e45…` de `suite.pin.json` (verificado contra el
  `main` del original el día de la sesión 13: sigue siendo el HEAD).

## ▶ PRÓXIMA SECCIÓN: PC-F-D.3 — Respaldo/restauración por territorio

**Qué hay que hacer** (criterio completo en el
[Plan Maestro §7](../planificacion/Plan-Maestro.md#7-fase-pc-f-d--persistencia-local-m4)):

1. Crear la rama `fase/pc-f-d-3-respaldo` desde `develop`.
2. Exportación por territorio a ARCHIVO con SHA-256 y restauración de
   prueba — el patrón F-0.3 del original (dump verificado + prueba de
   restauración). Ojo de diseño: la línea de binarios pineada de PG no
   trae `pg_dump` (verificado en el espique de B.3) — el respaldo será
   consulta+escritura por el `protocolo_pg` (tercer cliente del módulo
   extraído en D.2) o el formato que la sección decida documentar; el
   SHA-256 es del archivo resultante, verificado al restaurar.
3. Criterio de aceptación: **respaldo → restaurar → contar, 5/5 exitoso en
   pruebas**; bitácora con evidencia.
4. Cerrar: PR a `develop`, bitácora de sesión, `ESTADO-ACTUAL` apuntando
   a PC-F-D.4 y entrada en el `CHANGELOG`.

**Nota de dependencia:** D.3 depende de D.1 (cerrada) — la base del
territorio existe y está migrada; el respaldo puede contar con el
administrador sembrado de D.2 dentro (el conteo tras restaurar es la
verificación).

## Pendientes del orquestador (no bloquean PC-F-D)

| Pendiente | Sección donde se decide | Estado |
|---|---|---|
| Cableado del clúster embebido con el arranque de la app (quién llama a `pg-embebido.mjs --arrancar` y cómo persiste el puerto por territorio) | PC-F-D.1 / PC-F-F.1 | Abierto (puerta y clúster ya existen; con D.1 la URL del perfil puede nombrar una base inexistente y el arranque la crea — el cableado no exige cambios de código) |
| Recorte fino de `share/` del PG embebido (~25 MiB de locales) con la medición en frío ya publicada | PC-F-F.1 | Abierto |
| Firma de código del instalador | PC-F-F.3 | Abierto |
| Confirmar la cuenta titular del repo (`Reidel-GodOfWar`) como dueña definitiva | PC-F-A.3 | Abierto |
| Infra Neon del territorio `isla-juventud-db`: alta resuelta; quedan por PC-F-E.2 los esquemas y vistas puente equivalentes a producción (la API `api.neon.tech` sigue sin resolver DNS desde el entorno del agente; los endpoints Postgres `*.aws.neon.tech` SÍ son alcanzables — reverificado en la sesión 13) | PC-F-E.2 | Alta resuelta; esquema pendiente |
| Conectar el endpoint del proyecto Neon en la app por la UI de perfiles — la credencial la introduce el usuario; jamás al repo | PC-F-C.3 / PC-F-E.2 | Resuelto en su mitad local (C.3) |

## Decisiones del orquestador ya tomadas

| Decisión | Sección | Resolución |
|---|---|---|
| Semilla inicial: arranque vacío vs carga desde producción | PC-F-D.2 | **ARRANQUE VACÍO** (sesión 13, 2026-12-30) — los datos reales quedan para PC-F-E.5 si el orquestador los aprueba |

## Recordatorios de método (AGENTS.md)

- Commits: Conventional Commits **en español** + `--author="Reidel Alcántara
  Castellano <reidelalcantarac@gmail.com>"` + `Co-authored-by: ZCode <zcode@z.ai>`.
- Directriz 2: ningún secreto en el repo (el job `secretos` de la CI lo caza
  — hasta las URLs de prueba con clave se ensamblan por partes en el fuente).
- El original se consulta, no se modifica (ADR-0004).
