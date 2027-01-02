# ESTADO ACTUAL — dónde continuar

> Puntero vivo del proyecto (AGENTS.md §0). Se actualiza al cierre de CADA
> sesión. Si perdiste el contexto: lee `AGENTS.md`, este archivo, la bitácora
> de la última sesión y la sección indicada del Plan Maestro. Después
> continúa exactamente donde dice «PRÓXIMA SECCIÓN».

**Última actualización:** 2027-01-03 (sesión 21) · **Bitácora vigente:**
[`2027-01-03-sesion-21-pc-f-f-1.md`](2027-01-03-sesion-21-pc-f-f-1.md)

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
  del pin intacto. **Criterio verificado en local (PG efímero + artefacto
  real del pin con el overlay, flujo real: login de gestión → alta de
  obra → foto): con la red fuera del juego, la foto sube por el almacén
  local, sirve byte a byte y queda en la carpeta del territorio — y el
  flujo directo del cliente (anexos del expediente) tiene su extremo
  local con la forma de respuesta de Cloudinary.** La CI reproduce el
  criterio en el job `build` (`--test adjuntos`).
- **Fase PC-F-E (sincronización territorial): CERRADA — E.1–E.5 · M5
  verificado.** E.1 (sesión 16): el diseño fino por módulo, **aprobado por
  el orquestador** (motor Rust con los contratos de `@suite/sync`
  espejados — ADR-0005; gestión por diferencial capturado por trigger +
  LWW por (marca, equipo) + archivo de conflictos; adjuntos por réplica en
  segundo plano; `rustls` como única dependencia nueva) — el documento:
  [`diseno-sync-territorial.md`](../planificacion/diseno-sync-territorial.md).
  E.2 (sesión 17): el territorio Neon en el linaje del pin (el SQL
  concreto del esquema `sync` como fuente única, el bootstrap del
  operador, la corrida real idempotente). E.3 (sesión 18): **el motor**
  — los TRES canales del diseño + adjuntos, LWW por (marca, equipo),
  corridas trazadas, `rustls`, arranque instalando el esquema sync y
  restauración apagando la captura; criterio verificado S1–S9 y contra el
  Neon real. E.4 (sesión 19): **la UI** — la página «Sincronización…»
  (estado, cola, conflictos con decisión asistida) y el disparador
  automático §9 con su llave try_lock; criterio U1–U8.
  E.5 (sesión 20): **LA PRIMERA CARGA DEL CATÁLOGO — el criterio
  «conteos y SHA-256 coinciden» verificado en dos planos**: el DDL del
  catálogo precons que las migraciones del pin NO traen (hallazgo de
  E.3) nace con **fuente única** (`catalogo_esquema.sql`: el arranque lo
  instala VACÍO en la base local — paso 2c — y
  `scripts/primera-carga.mjs`, la herramienta del operador, lo aplica y
  siembra en el Neon del territorio); la siembra es la **semilla
  empaquetada del pin** (v39 del PRECONS III: 39 secciones, 328 grupos,
  1 583 subgrupos, **16 847 renglones**) con verificación por contrato
  (conteos, VersionBase con el SHA-256 del archivo y el hash canónico del
  contenido — la forma exacta del `to_jsonb::text` renderizada igual en
  SQL y en JS); y **el epoch del motor** (diseño §5): la primera corrida
  de un PC nuevo con el origen poblado trae el catálogo ENTERO — estado
  nuevo «cargada» visible en la corrida y en la página. **El territorio
  Neon NACIÓ DE NUEVO** (decisión del orquestador): `isla-juventud-db`
  (id `dawn-truth-34797663`, us-east-2, PG 17) creado por la API con el
  token del propietario (la API vive hoy en `console.neon.tech/api/v2` —
  `api.neon.tech` desapareció del DNS), bootstrap 11/11 + primera carga
  v39 + **corrida operativa real: 18 797 filas por rustls + SCRAM,
  conteos y hash canónico idénticos al origen real, segunda corrida «al
  día»** (C1–C5 la reproduce con la semilla real en la CI; la operativa
  es la prueba ignorada `neon_real` de `tests/catalogo.rs`). Las
  decisiones de la sesión: **arranque limpio** de datos de producción
  (D.2 se mantiene), catálogo desde la **semilla empaquetada**, proyecto
  nuevo con borrado del viejo por el propietario.
- **Fase PC-F-F (empaquetado y distribución): ABIERTA — F.1 CERRADA.**
  F.1 (sesión 21): **el paquete instalable existe y se prueba limpio en las
  dos generaciones de Windows** — el instalador NSIS en español (por
  usuario, sin UAC) y el MSI (es-ES) tienden junto al exe la FORMA DE RAÍZ
  del producto: pin + sidecar + artefacto standalone del pin + **el KIT de
  migraciones** (el prisma CLI de la versión del pin + las migraciones
  copiadas verbatim del vendor — `migrate deploy` sin pnpm ni vendor en la
  máquina del usuario, verificado: 11/11 contra un PG real) + **el PG
  embebido RECORTADO** (share/locale fuera: 77,3 MiB contra los 100,3 de
  B.3) + **el Node pineado** (`node.pin.json`: v26.15.1 win-x64 con
  SHA-256 oficial). **El cableado del clúster embebido aterrizó** (el
  pendiente de D.1/F.1): la cáscara asegura el clúster del paquete antes
  de cada arranque local, refresca la URL del perfil con el puerto real de
  la sesión y la PERSISTE en perfiles.json (`fijar_url_activa` del motor,
  con SU unitaria — el sync releerá el disco, no la memoria; solo si el
  puerto cambió) y
  lo BAJA al cerrar (sin huérfanos); el asistente ya no exige URLs (vacío
  = la base de la app, compuesta desde el nombre del territorio) y
  `pg-embebido.mjs --arrancar` es idempotente contra el clúster residente.
  **Criterio «instalación limpia en un Windows 10 y un 11 vírgenes»**: el
  job `empaquetado` de la CI (matriz windows-2022/windows-2025) instala
  silencioso, corre el PRIMER ARRANQUE REAL de la cadena completa contra
  el paquete, verifica la salida limpia y el segundo arranque, desinstala
  y MIDE el peso (el desglose: ~404 MiB lógicos tendidos; el kit de prisma
  es el más pesado — podada la familia Studio, −45 MiB). La CI instala el
  runtime de WebView2 ANTES de la prueba: las imágenes de runner traen el
  navegador Edge pero NO el runtime (una máquina de usuario real sí) — sin
  él, el instalador NSIS corre el bootstrapper embebido y ABORTA en
  silencio sin tender nada (lección cobrada en las corridas de F.1). Los
  instaladores quedan como artefactos del flujo hasta F.4.
- Repo público con licencia MIT: `Reidel-GodOfWar/construchub-suite-pc`.
- Pin sin cambios: `995a8e45…` de `suite.pin.json`.

## ▶ PRÓXIMA SECCIÓN: PC-F-F.2 — Auto-actualización

**Qué hay que hacer** (criterio completo en el
[Plan Maestro §9](../planificacion/Plan-Maestro.md#9-fase-pc-f-f--empaquetado-y-distribucin-m6)):

1. Crear la rama `fase/pc-f-f-2-auto-actualizacion` desde `develop`.
2. La auto-actualización de la app instalada: las **claves del updater**
   de Tauri (firma de artefactos — GENERARLAS y guardar la privada por
   canal seguro, jamás en el repo), el `latest.json` publicado en GitHub
   Releases (el patrón del envoltorio previo de PreconsNav, que ya hizo
   esto) y la configuración `plugins.updater` de la cáscara.
3. Criterio: **actualización de prueba de una versión a la siguiente** —
   instalar la versión N (los artefactos del job `empaquetado` de la CI
   ya existen), publicar la N+1 y verificar que la app instalada la
   detecta, descarga e instala.
4. OJO: F.4 (`release.yml`) publica en Releases con etiquetas `v*` — F.2
   define el FORMATO (`latest.json` + claves) que F.4 consume; conviene
   coordinar ambas en el diseño de la sesión.
5. Cerrar: PR a `develop`, bitácora de sesión, `ESTADO-ACTUAL` apuntando
   a F.3 (firma de código, decisión del orquestador) y entrada en el
   `CHANGELOG`.

**Nota de entorno:** la clave PRIVADA del updater la genera esta sección
(canal privado al orquestador — directriz 2); la prueba de «actualizar de
N a N+1» necesita dos versiones publicadas: se puede simular con dos
corridas locales del bundler (endpoint de `latest.json` apuntando a un
servidor local — la prueba de F.2 lo diseña así).

## Pendientes del orquestador (no bloquean PC-F-F.1)

| Pendiente | Sección donde se decide | Estado |
|---|---|---|
| **⚠️ BORRAR el proyecto Neon VIEJO del territorio** (la contraseña real quedó como vector de prueba en los commits de E.3, ya en `develop` de GitHub y en los PRs cerrados) — el proyecto fue RECREADO en la sesión 20 (id `dawn-truth-34797663`, credencial nueva entregada por el chat); la fuga solo muere cuando el VIEJO se borra desde la consola de la cuenta donde vive | PC-F-E.5 | **URGENTE** (sesión 20): borrar `isla-juventud-db` viejo desde la consola de Neon de la cuenta original |
| Cableado del clúster embebido con el arranque de la app (quién llama a `pg-embebido.mjs --arrancar` y cómo persiste el puerto por territorio) | PC-F-D.1 / PC-F-F.1 | **RESUELTO** (sesión 21): la CÁSCARA asegura el clúster del paquete antes de cada arranque local (gobierno por el Node del paquete, idempotente contra el residente), refresca la URL del perfil con el puerto real en CADA arranque (la URL de perfiles.json ES la persistencia) y lo baja al cerrar — sin huérfanos |
| Recorte fino de `share/` del PG embebido (~25 MiB de locales) con la medición en frío ya publicada | PC-F-F.1 | **RESUELTO** (sesión 21): `share/locale` recortado en el staging del paquete (−23 MiB: 77,3 MiB contra 100,3 de B.3); el resto de share/ queda íntegro (postgres.bki, timezoneset) |
| Carpeta de respaldos única vs una por territorio (hoy: única, archivos con el nombre del suyo — cambio de una línea si se prefiere) | PC-F-D.3 | Abierto (no bloquea) |
| Firma de código del instalador — y de propina: el WebView2 **offlineInstaller** completo (+~127 MiB fijos, instalación sin red alguna) vs el `embedBootstrapper` que F.1 dejó puesto | PC-F-F.3 | Abierto (decisión orquestador) |
| Confirmar la cuenta titular del repo (`Reidel-GodOfWar`) como dueña definitiva | PC-F-A.3 | Abierto |
| Infra Neon del territorio `isla-juventud-db` | PC-F-E.2 | **RESUELTO Y RECREADO** (sesiones 17 y 20): la base del territorio quedó en el linaje del pin con el esquema sync, la identidad y DESDE E.5 el catálogo v39 completo (bootstrap + primera carga + corrida real en verde; la credencial vive solo en el canal privado) |
| Conectar el endpoint del proyecto Neon en la app por la UI de perfiles — la credencial la introduce el usuario; jamás al repo | PC-F-C.3 / PC-F-E.2 | Resuelto en su mitad local (C.3) |

## Decisiones del orquestador ya tomadas

| Decisión | Sección | Resolución |
|---|---|---|
| Motor del sync local↔Neon: ¿worker Node con `@suite/sync` literal o Rust en la orquestación con los contratos espejados? | PC-F-E.1 | **RUST EN LA ORQUESTACIÓN, CONTRATOS DE `@suite/sync` ESPEJADOS** (sesión 16, 2026-12-30) — ADR-0005 |
| Semántica de sync del módulo gestión (la pieza «por definir» del plan) | PC-F-E.1 | **DIFERENCIAL CAPTURADO POR TRIGGER + LWW POR (MARCA, EQUIPO) + TOMBSTONES** (sesión 16, 2026-12-30) — el perdedor SIEMPRE archivado |
| Subida opcional de adjuntos a Cloudinary (la mitad diferida de D.4) | PC-F-E.1 | **RÉPLICA EN SEGUNDO PLANO CON REESCRITURA DE URL** (sesión 16, 2026-12-30) — idempotente por `public_id`; credenciales en la config local |
| Semilla inicial: arranque vacío vs carga desde producción | PC-F-D.2 | **ARRANQUE VACÍO** (sesión 13, 2026-12-30) — los datos reales quedan para PC-F-E.5 si el orquestador los aprueba |
| Primera carga de datos de producción en el territorio (la decisión que D.2 dejó para E.5) | PC-F-E.5 | **ARRANQUE LIMPIO** (sesión 20, 2027-01-02) — el territorio entra datos desde cero; la base de producción (Vercel) no se toca; los datos reales pueden llegar después por adenda si hiciera falta |
| Fuente del catálogo precons de la primera carga | PC-F-E.5 | **LA SEMILLA EMPAQUETADA DEL PIN** (sesión 20, 2027-01-02) — `precons.json` v39 del PRECONS III, ya en el vendor; el historial de versiones no viaja (el epoch lo hace innecesario) |
| El proyecto Neon del territorio no aparecía en la cuenta del token entregado | PC-F-E.5 | **PROYECTO NUEVO CREADO CON EL TOKEN** (sesión 20, 2027-01-02) — `isla-juventud-db` (id `dawn-truth-34797663`) en la org «Reidel Alcantara»; el VIEJO se borra desde su consola (cierra la fuga de E.3) |

## Recordatorios de método (AGENTS.md)

- Commits: Conventional Commits **en español** + `--author="Reidel Alcántara
  Castellano <reidelalcantarac@gmail.com>"` + `Co-authored-by: ZCode <zcode@z.ai>`.
- Directriz 2: ningún secreto en el repo (el job `secretos` de la CI lo caza
  — hasta las URLs de prueba con clave se ensamblan por partes en el fuente).
- El original se consulta, no se modifica (ADR-0004).
- rustfmt directo sobre TODO el workspace (la cáscara incluida) ANTES del
  push: no necesita compilar — lección de las sesiones 13/14.
