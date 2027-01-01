# ESTADO ACTUAL — dónde continuar

> Puntero vivo del proyecto (AGENTS.md §0). Se actualiza al cierre de CADA
> sesión. Si perdiste el contexto: lee `AGENTS.md`, este archivo, la bitácora
> de la última sesión y la sección indicada del Plan Maestro. Después
> continúa exactamente donde dice «PRÓXIMA SECCIÓN».

**Última actualización:** 2027-01-02 (sesión 19) · **Bitácora vigente:**
[`2027-01-02-sesion-19-pc-f-e-4.md`](2027-01-02-sesion-19-pc-f-e-4.md)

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
- **Fase PC-F-E (sincronización territorial): ABIERTA — E.1–E.4 CERRADAS.**
  E.1 (sesión 16): el diseño fino por módulo, **aprobado por el
  orquestador** (motor Rust con los contratos de `@suite/sync` espejados —
  ADR-0005; gestión por diferencial capturado por trigger + LWW por
  (marca, equipo) + archivo de conflictos; adjuntos por réplica en segundo
  plano; `rustls` como única dependencia nueva) — el documento:
  [`diseno-sync-territorial.md`](../planificacion/diseno-sync-territorial.md).
  E.2 (sesión 17): **el territorio Neon ya existe en el linaje del pin** —
  el SQL concreto del esquema `sync` (`sync_esquema.sql`: fuente única
  entre el motor Rust y el bootstrap de Neon), el instalador, la prueba
  V1–V9, el bootstrap del operador y la **corrida REAL contra
  `isla-juventud-db`** (idempotente). El perfil creció a formato v2:
  identidad de EQUIPO y opciones de adjuntos en la nube.
  E.3 (sesión 18): **EL MOTOR DE SYNC EXISTE Y CORRE** — los TRES canales
  del diseño + adjuntos, LWW por (marca, equipo) con pull por marca de
  agua de `seq` por réplica, la corrida trazada en `sync.corridas`,
  `rustls` como única dependencia externa, el arranque instala el esquema
  sync y la restauración apaga la captura. **Criterio verificado en dos
  planos**: la prueba S1–S9 (dos clústeres efímeros, suite real arriba,
  red intermitente con `pg_ctl stop`) Y la **corrida operativa REAL contra
  el Neon del territorio** (rustls + SCRAM-SHA-256, ida y vuelta con
  limpieza — prueba ignorada `neon_real`, credencial por entorno).
  E.4 (sesión 19): **LA SINCRONIZACIÓN SE VE Y SE DECIDE** — la página
  «Sincronización…» del menú (hermana de respaldo) con el retrato del
  territorio, «Sincronizar ahora», la última corrida, la cola pendiente
  visible y los **conflictos con decisión asistida** (ambas filas lado a
  lado; «mantener la ganadora» archiva sin escribir, «restaurar la
  perdedora» la devuelve como escritura nueva del usuario — visible en la
  cola — y GANA en todo el territorio en la próxima corrida; el borrado
  perdedor se aplica como borrado). Las puertas `estado()` y
  `resolver_conflicto()` en el motor (la página y la prueba usan las
  mismas), el **disparador automático §9** (todo el bucle en el motor:
  primera espera 30 s tras SIDECAR_LISTO, intervalo 5 min, backoff de
  fallo hasta 15 min, cancelación cooperativa; la LLAVE try_lock compartida
  entre el manual y el automático — jamás dos corridas vivas), armado solo
  si el perfil trae extremo remoto, tumbado en la conmutación y en el
  cierre. **Criterio verificado: U1–U8** (dos réplicas reales; U3 es la
  evidencia completa: decisión → corrida → convergencia al valor ELEGIDO;
  U4 el borrado perdedor aplicado y viajando; U6 el disparador con su
  llave). La prueba destapó y corrigió un bug REAL de E.3 (el JSON del
  perdedor-borrado con comillas escapadas — camino nunca ejercitado).
  Regresión 105/105, clippy 0, rustfmt limpio.
- Repo público con licencia MIT: `Reidel-GodOfWar/construchub-suite-pc`.
- Pin sin cambios: `995a8e45…` de `suite.pin.json`.

## ▶ PRÓXIMA SECCIÓN: PC-F-E.5 — Primera carga del catálogo y datos

**Qué hay que hacer** (criterio completo en el
[Plan Maestro §8](../planificacion/Plan-Maestro.md#8-fase-pc-f-e--sincronizacin-territorial-con-neon-m5)
y el diseño aprobado en
[`diseno-sync-territorial.md`](../planificacion/diseno-sync-territorial.md)):

1. Crear la rama `fase/pc-f-e-5-primera-carga` desde `develop`.
2. La primera carga del **catálogo precons** al Neon del territorio: las
   tablas del catálogo NO existen en las migraciones del pin (hallazgo de
   E.3 — el canal del motor ya reporta «sin-base» esperándolas). El
   diseño §11 la define como «una corrida del motor en modo todo desde el
   epoch con verificación de conteos y SHA-256 (el patrón del respaldo
   D.3 aplicado al origen)». La fuente del catálogo: los datos del
   territorio (si el orquestador aprueba la carga de producción) o la
   carga inicial del operador.
3. **DECISIÓN DEL ORQUESTADOR PENDIENTE**: la primera carga de datos de
   producción (D.2 dejó el arranque vacío; E.5 es donde se decide si los
   datos reales llegan por sync o el territorio arranca limpio). Pedir la
   decisión al orquestador ANTES de construir.
4. Cerrar: PR a `develop`, bitácora de sesión, `ESTADO-ACTUAL` apuntando
   al cierre de la fase (M5) y entrada en el `CHANGELOG`.

**Nota de entorno:** todo corre contra clústeres efímeros locales; la
credencial Neon (si se quiere probar el disparador contra el territorio
real) se pide al orquestador por sesión — directriz 2.

## Pendientes del orquestador (no bloquean PC-F-E.3)

| Pendiente | Sección donde se decide | Estado |
|---|---|---|
| **⚠️ ROTAR la credencial de Neon del territorio** (la contraseña real quedó como vector de prueba en los commits de E.3, ya en `develop` de GitHub; el árbol quedó limpio en E.4 con vector sintético, pero el HISTORIAL la conserva hasta la rotación — y los PRs cerrados muestran el diff) | PC-F-E.3/E.4 | **URGENTE** (sesión 19): regenerar la contraseña en la consola de Neon y compartir la nueva por canal privado — directriz 2 |
| Cableado del clúster embebido con el arranque de la app (quién llama a `pg-embebido.mjs --arrancar` y cómo persiste el puerto por territorio) | PC-F-D.1 / PC-F-F.1 | Abierto (puerta y clúster ya existen; con D.1 la URL del perfil puede nombrar una base inexistente y el arranque la crea — el cableado no exige cambios de código) |
| Carpeta de respaldos única vs una por territorio (hoy: única, archivos con el nombre del suyo — cambio de una línea si se prefiere) | PC-F-D.3 | Abierto (no bloquea) |
| Recorte fino de `share/` del PG embebido (~25 MiB de locales) con la medición en frío ya publicada | PC-F-F.1 | Abierto |
| Firma de código del instalador | PC-F-F.3 | Abierto |
| Confirmar la cuenta titular del repo (`Reidel-GodOfWar`) como dueña definitiva | PC-F-A.3 | Abierto |
| Infra Neon del territorio `isla-juventud-db` | PC-F-E.2 | **RESUELTO** (sesión 17): la base del territorio quedó en el linaje del pin con el esquema sync y la identidad (bootstrap corrido contra la nube real, idempotente; la credencial vive solo en el canal privado) |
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
