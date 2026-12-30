# ESTADO ACTUAL — dónde continuar

> Puntero vivo del proyecto (AGENTS.md §0). Se actualiza al cierre de CADA
> sesión. Si perdiste el contexto: lee `AGENTS.md`, este archivo, la bitácora
> de la última sesión y la sección indicada del Plan Maestro. Después
> continúa exactamente donde dice «PRÓXIMA SECCIÓN».

**Última actualización:** 2026-12-30 (sesión 14) · **Bitácora vigente:**
[`2026-12-30-sesion-14-pc-f-d-3.md`](2026-12-30-sesion-14-pc-f-d-3.md)

## Dónde estamos

- **Fase PC-F-0 (investigación y planificación): CERRADA** — M0 verificado.
- **Fase PC-F-A (fundaciones del repo): CERRADA** — M1 verificado.
- **Fase PC-F-B (espique del runtime local): CERRADA** — M2 verificado
  (cierre en la sesión 11 con B.3: el clúster embebido de Windows).
- **Fase PC-F-C (cáscara Tauri 2): CERRADA** — C.1–C.5 · M3 verificado
  (cierre y detalle por sección en la bitácora de la sesión 10).
- **Fase PC-F-D (persistencia local): ABIERTA — D.1, D.2 y D.3 CERRADAS.**
  D.1 (sesión 12): la base del TERRITORIO nace en el propio arranque y las
  migraciones del original se aplican SOLO si falta alguna (la tabla
  `_prisma_migrations` de la base es la verdad única, no un marcador).
  D.2 (sesión 13): ARRANQUE VACÍO (decisión del orquestador) — el primer
  arranque siembra al administrador inicial con credenciales aleatorias
  (hash en el formato exacto del better-auth del pin) y entrega POR
  PANTALLA una sola vez (página de credenciales). D.3 (sesión 14): **el
  dato del territorio tiene su seguro — respaldo con SHA-256 y
  restauración verificada** (el patrón F-0.3 del original aplicado a la
  base local): volcado por COPY del propio protocolo del motor (la línea
  de binarios pineada de PG no trae pg_dump) a un archivo atómico 0600 en
  `respaldos/` de la configuración del usuario, restauración en UNA
  TRANSACCIÓN (SHA verificado antes de tocar la base, TRUNCATE del
  conjunto, COPY en orden topológico de FK, conteo cruzado por tabla),
  página «Respaldo…» en el menú (crear, listar, restaurar con
  confirmación de dos clics; los corruptos se pintan y no se restauran).
  **Criterio verificado en local (PG efímero + artefacto real del pin):
  respaldo → restaurar → contar, 5/5 ciclos — cada ciclo restaura SOBRE
  el dato del ciclo anterior (reemplazo probado con dato real), conteos
  idénticos tabla por tabla e inicio de sesión 200 con la contraseña
  aleatoria del ciclo (fidelidad del hash, firmada por el servidor real
  del pin).** La CI reproduce el criterio en el job `build`
  (`--test respaldo`).
- Repo público con licencia MIT: `Reidel-GodOfWar/construchub-suite-pc`.
- Pin sin cambios: `995a8e45…` de `suite.pin.json`.

## ▶ PRÓXIMA SECCIÓN: PC-F-D.4 — Adaptador local de adjuntos

**Qué hay que hacer** (criterio completo en el
[Plan Maestro §7](../planificacion/Plan-Maestro.md#7-fase-pc-f-d--persistencia-local-m4)):

1. Crear la rama `fase/pc-f-d-4-adjuntos` desde `develop`.
2. Los adjuntos/fotos se guardan en `%APPDATA%/…/adjuntos` cuando no hay
   red; SOLO si el perfil lo pide y hay red se suben a Cloudinary; el
   overlay que lo adapta queda documentado (estimada **L** — 2–4
   sesiones: es la primera sección que toca cómo la SUITE consume un
   servicio externo, con overlay sobre el vendor y no una línea del
   original).
3. Criterio de aceptación: **con red cortada, el alta de obra con foto
   funciona y el adjunto queda local**.
4. Cerrar: PR a `develop`, bitácora de sesión, `ESTADO-ACTUAL` apuntando
   a PC-F-E.1 y entrada en el `CHANGELOG`.

**Nota de diseño:** la sección exige overlay documentado (el patrón de
B.2: aplicar sobre el vendor, revertir tras el build — ver
`overlays/plataforma-standalone`). Investigar primero DÓNDE vive la subida
a Cloudinary en el original (rutas API del shell, probablemente bajo
`/gestion/api/…`) y qué devuelve, antes de decidir la forma del adaptador.

## Pendientes del orquestador (no bloquean PC-F-D)

| Pendiente | Sección donde se decide | Estado |
|---|---|---|
| Cableado del clúster embebido con el arranque de la app (quién llama a `pg-embebido.mjs --arrancar` y cómo persiste el puerto por territorio) | PC-F-D.1 / PC-F-F.1 | Abierto (puerta y clúster ya existen; con D.1 la URL del perfil puede nombrar una base inexistente y el arranque la crea — el cableado no exige cambios de código) |
| Carpeta de respaldos única vs una por territorio (hoy: única, archivos con el nombre del suyo — cambio de una línea si se prefiere) | PC-F-D.3 | Abierto (no bloquea) |
| Recorte fino de `share/` del PG embebido (~25 MiB de locales) con la medición en frío ya publicada | PC-F-F.1 | Abierto |
| Firma de código del instalador | PC-F-F.3 | Abierto |
| Confirmar la cuenta titular del repo (`Reidel-GodOfWar`) como dueña definitiva | PC-F-A.3 | Abierto |
| Infra Neon del territorio `isla-juventud-db`: alta resuelta; quedan por PC-F-E.2 los esquemas y vistas puente equivalentes a producción (la API `api.neon.tech` sigue sin resolver DNS desde el entorno del agente; los endpoints Postgres `*.aws.neon.tech` SÍ son alcanzables — verificado en las sesiones 2 y 13) | PC-F-E.2 | Alta resuelta; esquema pendiente |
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
- rustfmt directo sobre TODO el workspace (la cáscara incluida) ANTES del
  push: no necesita compilar — lección de las sesiones 13/14.
