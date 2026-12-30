# ESTADO ACTUAL — dónde continuar

> Puntero vivo del proyecto (AGENTS.md §0). Se actualiza al cierre de CADA
> sesión. Si perdiste el contexto: lee `AGENTS.md`, este archivo, la bitácora
> de la última sesión y la sección indicada del Plan Maestro. Después
> continúa exactamente donde dice «PRÓXIMA SECCIÓN».

**Última actualización:** 2026-12-30 (sesión 15) · **Bitácora vigente:**
[`2026-12-30-sesion-15-pc-f-d-4.md`](2026-12-30-sesion-15-pc-f-d-4.md)

## Dónde estamos

- **Fase PC-F-0 (investigación y planificación): CERRADA** — M0 verificado.
- **Fase PC-F-A (fundaciones del repo): CERRADA** — M1 verificado.
- **Fase PC-F-B (espique del runtime local): CERRADA** — M2 verificado
  (cierre en la sesión 11 con B.3: el clúster embebido de Windows).
- **Fase PC-F-C (cáscara Tauri 2): CERRADA** — C.1–C.5 · M3 verificado
  (cierre y detalle por sección en la bitácora de la sesión 10).
- **Fase PC-F-D (persistencia local): CERRADA — D.1–D.4 · M4 verificado.**
  D.1 (sesión 12): la base del TERRITORIO nace en el propio arranque y las
  migraciones del original se aplican SOLO si falta alguna (la tabla
  `_prisma_migrations` de la base es la verdad única, no un marcador).
  D.2 (sesión 13): ARRANQUE VACÍO (decisión del orquestador) — el primer
  arranque siembra al administrador inicial con credenciales aleatorias
  (hash en el formato exacto del better-auth del pin) y entrega POR
  PANTALLA una sola vez (página de credenciales). D.3 (sesión 14): **el
  dato del territorio tiene su seguro — respaldo con SHA-256 y
  restauración verificada** (volcado por COPY del propio protocolo del
  motor a un archivo atómico 0600, restauración en UNA TRANSACCIÓN con
  orden topológico de FK y conteo cruzado; página «Respaldo…» en el menú).
  D.4 (sesión 15): **los adjuntos viven locales** — el overlay
  «adjuntos-locales» (el segundo del repo, el primero que AÑADE archivos)
  despacha el almacén por modo: en el escritorio, TODO adjunto (fotos de
  obra y anexos de expedientes) va a
  `<config>/adjuntos/<territorio>/` (la carpeta la fija el sidecar por
  perfil — el aislamiento de ADR-0003 aplicado a los archivos) con URL
  relativa servida por el propio runtime; en la web, el comportamiento
  del pin intacto. La subida opcional a Cloudinary («solo si el perfil lo
  pide y hay red») queda como decisión del orquestador (tabla de
  pendientes). **Criterio verificado en local (PG efímero + artefacto
  real del pin con el overlay, flujo real: login de gestión → alta de
  obra → foto): con la red fuera del juego, la foto sube por el almacén
  local, sirve byte a byte y queda en la carpeta del territorio — y el
  flujo directo del cliente (anexos del expediente) tiene su extremo
  local con la forma de respuesta de Cloudinary.** La CI reproduce el
  criterio en el job `build` (`--test adjuntos`).
- Repo público con licencia MIT: `Reidel-GodOfWar/construchub-suite-pc`.
- Pin sin cambios: `995a8e45…` de `suite.pin.json`.

## ▶ PRÓXIMA SECCIÓN: PC-F-E.1 — Diseño fino de sincronización por módulo

**Qué hay que hacer** (criterio completo en el
[Plan Maestro §8](../planificacion/Plan-Maestro.md#8-fase-pc-f-e--sincronizacin-territorial-con-neon-m5)):

1. Crear la rama `fase/pc-f-e-1-diseno-sync` desde `develop`.
2. Documento de diseño fino por módulo: gestión (diferencial/LWW por
   definir — hoy no tiene motor), precons (diff-pull existente), controlobra
   (cola LWW existente); semántica de conflictos y tombstones (estimada
   **L**).
3. Criterio de aceptación: **diseño aprobado por el orquestador antes de
   escribir el motor** — la sección produce un documento en
   `docs/planificacion/` (o `docs/investigacion/`), no código.
4. Cerrar: PR a `develop`, bitácora de sesión, `ESTADO-ACTUAL` apuntando
   a PC-F-E.2 y entrada en el `CHANGELOG`.

**Nota de diseño:** el diseño de sync de ADJUNTOS (la subida opcional a
Cloudinary diferida de D.4) interlocka aquí — cuando hay red, ¿qué sube y
cuándo? Ver la tabla de pendientes de abajo: las tres formas posibles y
lo que cada una deja listo.

## Pendientes del orquestador (no bloquean PC-F-E.1)

| Pendiente | Sección donde se decide | Estado |
|---|---|---|
| **Subida opcional de adjuntos a Cloudinary** (la mitad diferida de D.4: «solo si el perfil lo pide y hay red»): elegir la forma — (a) replicación local→nube en segundo plano (la URL queda local, la nube es respaldo), (b) modo dual por perfil (nube con red, local sin ella; URLs mixtas — el validador dual del overlay ya las acepta) o (c) solo local. Las tres interlockan con el diseño de sync de E.1; el modo remoto del pin está íntegro y despachable (`cloudinary-remoto.ts`) | PC-F-E.1 | Abierto (el criterio de D.4 está verificado; las credenciales de la nube, si se piden, viven en la config local del usuario — jamás en el repo) |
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
