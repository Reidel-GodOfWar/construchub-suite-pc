# ESTADO ACTUAL — dónde continuar

> Puntero vivo del proyecto (AGENTS.md §0). Se actualiza al cierre de CADA
> sesión. Si perdiste el contexto: lee `AGENTS.md`, este archivo, la bitácora
> de la última sesión y la sección indicada del Plan Maestro. Después
> continúa exactamente donde dice «PRÓXIMA SECCIÓN».

**Última actualización:** 2026-12-30 (sesión 16) · **Bitácora vigente:**
[`2026-12-30-sesion-16-pc-f-e-1.md`](2026-12-30-sesion-16-pc-f-e-1.md)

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
- **Fase PC-F-E (sincronización territorial): ABIERTA — E.1 CERRADA**
  (sesión 16). El diseño fino por módulo, **aprobado por el orquestador**
  (las tres decisiones con sus recomendaciones): motor Rust en la
  orquestación con los contratos de `@suite/sync` espejados (ADR-0005);
  topología dual-primaria por territorio con LWW. Por módulo: **precons**
  diff-pull (los cinco estados del paquete, sin conflictos — el escritorio
  jamás escribe el catálogo); **controlobra** con CERO piezas nuevas (el
  esquema del pin ya trae `rev`/`deleted`/`sync_log`: marca de agua + LWW
  por `rev`); **gestión** — la pieza nueva — por diferencial capturado por
  TRIGGER (esquema `sync` con outbox/tombstones/conflictos/corridas,
  pegamento en la base local, jamás en el pin) con LWW por (marca, equipo)
  y archivo de conflictos (el perdedor jamás se descarta en silencio —
  E.4); **adjuntos** por réplica en segundo plano a Cloudinary con
  reescritura de URL idempotente (cierra la decisión diferida de D.4).
  Excepción consciente a «std puro»: `rustls` como ÚNICA dependencia nueva
  (TLS exigido por Neon; TLS no se escribe a mano). El documento:
  [`docs/planificacion/diseno-sync-territorial.md`](../planificacion/diseno-sync-territorial.md).
- Repo público con licencia MIT: `Reidel-GodOfWar/construchub-suite-pc`.
- Pin sin cambios: `995a8e45…` de `suite.pin.json`.

## ▶ PRÓXIMA SECCIÓN: PC-F-E.2 — Infra Neon del territorio

**Qué hay que hacer** (criterio completo en el
[Plan Maestro §8](../planificacion/Plan-Maestro.md#8-fase-pc-f-e--sincronizacin-territorial-con-neon-m5)
y el diseño aprobado en
[`diseno-sync-territorial.md §11`](../planificacion/diseno-sync-territorial.md)):

1. Crear la rama `fase/pc-f-e-2-infra-neon` desde `develop`.
2. El proyecto Neon del territorio (`isla-juventud-db`) en el LINAJE del
   pin: migraciones + vistas puente equivalentes a producción + el esquema
   `sync` bootstrap del diseño (E.1 §5). La extensión del `Perfil` con
   credenciales y la bandera de adjuntos (config local del usuario, jamás
   el repo).
3. Criterio de aceptación: **esquema verificado contra el diseño; sin
   secretos en repo (job `secretos` verde)**.
4. Cerrar: PR a `develop`, bitácora de sesión, `ESTADO-ACTUAL` apuntando
   a PC-F-E.3 y entrada en el `CHANGELOG`.

**Nota de entorno:** la API `api.neon.tech` sigue sin resolver DNS desde el
entorno del agente (verificado sesiones 2 y 13; los endpoints Postgres
`*.aws.neon.tech` SÍ son alcanzables) — el bootstrap del esquema puede
correr por el protocolo PG directo (el `protocolo_pg` del motor ya habla
con Neon por TCP+TLS con `rustls`) o por el procedimiento manual del
propietario; la sección lo documenta al ejecutarlo.

## Pendientes del orquestador (no bloquean PC-F-E.2)

| Pendiente | Sección donde se decide | Estado |
|---|---|---|
| Cableado del clúster embebido con el arranque de la app (quién llama a `pg-embebido.mjs --arrancar` y cómo persiste el puerto por territorio) | PC-F-D.1 / PC-F-F.1 | Abierto (puerta y clúster ya existen; con D.1 la URL del perfil puede nombrar una base inexistente y el arranque la crea — el cableado no exige cambios de código) |
| Carpeta de respaldos única vs una por territorio (hoy: única, archivos con el nombre del suyo — cambio de una línea si se prefiere) | PC-F-D.3 | Abierto (no bloquea) |
| Recorte fino de `share/` del PG embebido (~25 MiB de locales) con la medición en frío ya publicada | PC-F-F.1 | Abierto |
| Firma de código del instalador | PC-F-F.3 | Abierto |
| Confirmar la cuenta titular del repo (`Reidel-GodOfWar`) como dueña definitiva | PC-F-A.3 | Abierto |
| Infra Neon del territorio `isla-juventud-db`: alta resuelta; E.2 deja el esquema en el linaje del pin (migraciones + vistas puente + esquema `sync`) | PC-F-E.2 | Alta resuelta; esquema pendiente |
| Conectar el endpoint del proyecto Neon en la app por la UI de perfiles — la credencial la introduce el usuario; jamás al repo | PC-F-C.3 / PC-F-E.2 | Resuelto en su mitad local (C.3) |

## Decisiones del orquestador ya tomadas

| Decisión | Sección | Resolución |
|---|---|---|
| Motor del sync local↔Neon: ¿worker Node con `@suite/sync` literal o Rust en la orquestación con los contratos espejados? | PC-F-E.1 | **RUST EN LA ORQUESTACIÓN, CONTRATOS DE `@suite/sync` ESPEJADOS** (sesión 16, 2026-12-30) — los adaptadores del paquete son navegador-shaped (Dexie/fetch): para un sync servidor-a-servidor habría que escribirlos nuevos igual; el motor Rust ya tiene el cliente PG con COPY (D.3) y el arnés de pruebas. ADR-0005 |
| Semántica de sync del módulo gestión (la pieza «por definir» del plan) | PC-F-E.1 | **DIFERENCIAL CAPTURADO POR TRIGGER + LWW POR (MARCA, EQUIPO) + TOMBSTONES** (sesión 16, 2026-12-30) — esquema `sync` como pegamento en la base local (jamás en el pin); el perdedor de un conflicto se archiva, jamás se descarta en silencio |
| Subida opcional de adjuntos a Cloudinary (la mitad diferida de D.4) | PC-F-E.1 | **RÉPLICA EN SEGUNDO PLANO CON REESCRITURA DE URL** (sesión 16, 2026-12-30) — la escritura no cambia (siempre local); con red y solo si el perfil lo pide, el motor sube el binario y reescribe la URL en ambos lados, idempotente por `public_id`; credenciales en la config local |
| Semilla inicial: arranque vacío vs carga desde producción | PC-F-D.2 | **ARRANQUE VACÍO** (sesión 13, 2026-12-30) — los datos reales quedan para PC-F-E.5 si el orquestador los aprueba |

## Recordatorios de método (AGENTS.md)

- Commits: Conventional Commits **en español** + `--author="Reidel Alcántara
  Castellano <reidelalcantarac@gmail.com>"` + `Co-authored-by: ZCode <zcode@z.ai>`.
- Directriz 2: ningún secreto en el repo (el job `secretos` de la CI lo caza
  — hasta las URLs de prueba con clave se ensamblan por partes en el fuente).
- El original se consulta, no se modifica (ADR-0004).
- rustfmt directo sobre TODO el workspace (la cáscara incluida) ANTES del
  push: no necesita compilar — lección de las sesiones 13/14.
