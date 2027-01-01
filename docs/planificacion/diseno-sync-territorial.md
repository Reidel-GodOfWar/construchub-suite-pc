# Diseño del sync territorial — PC-F-E.1

**Estado:** aprobado por el orquestador (2026-12-30) · **Fase:** PC-F-E ·
**Alimenta:** E.2 (infra), E.3 (motor), E.4 (UI), E.5 (primera carga) ·
**Decisión de fondo:** [ADR-0005](../adr/ADR-0005-motor-sync-territorial.md)

> Criterio de la sección: «diseño aprobado por el orquestador antes de
> escribir el motor». Las tres decisiones de fondo se presentaron y
> resolvió con las recomendaciones: **(1)** motor Rust en la orquestación
> con los contratos de `@suite/sync` espejados; **(2)** gestión por
> diferencial capturado por trigger + LWW; **(3)** adjuntos por réplica en
> segundo plano a Cloudinary. Este documento es el diseño fino que las
> desarrolla por módulo.

---

## 1. Topología: dos réplicas por territorio

```
                     TERRITORIO (p. ej. «Isla de la Juventud»)
 ┌─────────────────────────┐                ┌──────────────────────────┐
 │  PC del escritorio 1    │                │   PC del escritorio 2    │
 │  WebView ⇄ servidor     │                │  WebView ⇄ servidor      │
 │  local (el pin, intacto)│                │  local (el pin, intacto) │
 │         ⇅ PG LOCAL      │                │         ⇅ PG LOCAL       │
 └───────────┬─────────────┘                └────────────┬─────────────┘
             │        MOTOR DE SYNC (Rust, este repo)    │
             └──────────────────┬────────────────────────┘
                                ⇅ TLS (sslmode=require)
                     ┌──────────▼──────────┐
                     │  NEON del territorio│  ← también puede escribirse
                     │  (isla-juventud-db) │    (otros PC; nunca Vercel)
                     └─────────────────────┘
```

- **Dos réplicas del mismo linaje de esquema** — la base local del perfil
  (nace con las migraciones del pin, PC-F-D.1) y el proyecto Neon del
  territorio (E.2 lo deja en el MISMO linaje). Ambas aceptan escrituras:
  **dual-primaria**. Con un solo PC, Neon queda como espejo de respaldo; con
  varios, es el punto de encuentro.
- **Dos capas de sync que NO se mezclan**: la capa cliente↔servidor local es
  del pin y no se toca (la WebView sincroniza con el servidor local por sus
  propios endpoints: la cola Dexie de Control de Obra contra
  `/obra/api/sync/push|pull`, el catálogo IndexedDB de Precons contra
  `/precons/api/sync`). El motor de este diseño solo añade el tramo
  **servidor-a-servidor: PG local ↔ Neon**.
- **La identidad del escritor**: cada instalación tiene un `equipo_id` (UUID
  generado una vez, en la configuración del usuario). Sirve para el desempate
  LWW, las trazas y el `device_id` del `sync_log` de Control de Obra.
- **Nada de secretos en el repo** (directriz 2): la URL de Neon y las
  credenciales Cloudinary viven en la configuración local del usuario. El
  `Perfil` ya trae la puerta (`endpoint_neon: Option<String>` desde PC-F-C.3);
  E.2 la completa con credenciales y la bandera de adjuntos.

## 2. El conjunto de sincronización

Qué se sincroniza y qué no, con el porqué. La regla: **dato del territorio**
(su negocio y su identidad de territorio) sincroniza; **estado del
dispositivo** no.

| Esquema | Tablas | ¿Sincroniza? | Por qué |
|---|---|---|---|
| `construchub` (gestión) | ~33 de negocio: Usuario, EjercicioContable, Obra, FotoObra, HabitacionFueraOrden, ObjetoObra, cronogramas (Actividad, Dependencia, Importacion, LineaBase), CartaLimite(+Item), Area(Ejecucion/Cantidad), InformeEjecucionInversion, Movimiento, ConfiguracionItem, AdjuntoDocumento, ValeSalida, MaterialVale, OfertaComercial, FacturaComercial, SolicitudOferta, FacturaServicio, PresupuestoObra, CertificacionObra, ExpedienteObra, DocumentoExpediente, BloqueoObra, RepresentanteDesignado, ModeloPrecons3, InventarioItem, AnotacionLibroObra | **SÍ** (canal gestión, §5) | El negocio del territorio: varias PC deben ver lo mismo |
| `construchub` (gestión) | Sesion, IntentoLogin, Notificacion, NotificacionLeida, AppVersion | **NO** | Estado del dispositivo: sesiones de pantalla, auditoría local de intentos, centro de notificaciones por equipo — sincronizarlos cruza dispositivos sin beneficio y filtra ruido |
| `auth` | plataforma_user, plataforma_account | **SÍ** (canal gestión) | La identidad de plataforma es del territorio: el mismo ingreso debe servir en cualquier PC del territorio |
| `auth` | plataforma_session, plataforma_verification, plataforma_two_factor | **NO** | Sesión y 2FA son por dispositivo por diseño (Better Auth) |
| `controlobra` | obras, suplementos, partidas, certificaciones, lineas_cert, conceptos_normativa, config_items, sync_log | **SÍ** (canal controlobra, §4) | El control de obra del territorio; `sync_log` viaja como traza auditable |
| precons (públicas) | SobreGrupo, Grupo, SubGrupo, Renglon, VersionBase | **SÍ, solo lectura** (canal catálogo, §3) | El catálogo normativo territorial: se CONSUME, jamás se escribe desde el escritorio |
| — | `_prisma_migrations` | **NO** | Infraestructura de esquema, no dato (mismo criterio que el respaldo D.3) |
| — | esquema `sync` (este diseño) | Parcial | Outbox/tombstones/marcas son LOCALES de cada réplica (no se replican); `conflictos` es local del que decide (E.4) |

**Exclusión deliberada de `lineas_cert` en la fusión remota:** el pin la trata
como `SIN_REV` (purga física, sin tombstone). El motor replica su contenido
por marca de agua como al resto, pero los BORRADOS llegan por la fila
`deleted=1` de su certificación (el pull del pin ya lo hace así: «líneas solo
de certificaciones vivas modificadas»).

## 3. Módulo PRECONS — catálogo (diff-pull)

**Qué existe en el pin (verificado):** las tablas de catálogo versionan cada
fila por `versionBase` con `activo` como baja (tombstone de catálogo); la
tabla `VersionBase` publica las versiones; `/precons/api/sync?desde=N` devuelve
el delta (upserts activos + borrados por código) y el cliente lo aplica en una
transacción atómica de IndexedDB. `@suite/sync` lo generaliza como
`verificarYAplicar` + `PuertoCatalogo` con cinco estados: sin-base, al-dia,
actualizada, sin-conexion, invalida.

**El diseño (local ↔ Neon):** el mismo ciclo, con el motor como cliente y Neon
como fuente:

1. `versionLocal()` → la versión del catálogo en la base local (máximo de
   `VersionBase.version`, o null si vacía → estado **sin-base**: la carga
   inicial del catálogo es de E.2/E.5, no del ciclo).
2. `obtenerMeta()` → la versión vigente en Neon (consulta diminuta).
3. Si Neon va por delante → traer el delta desde la versión local
   (`versionBase > N`: upserts activos, borrados por código con
   `activo = false`).
4. `aplicarDif()` → en UNA transacción: borrados hijos→padres (renglón →
   subgrupo → grupo → sobregrupo), upserts padres→hijos (el orden FK del
   propio catálogo), registrar la nueva versión. Un diff a medias jamás
   corrompe la base local.
5. **Nunca lanza:** sin red o respuesta corrupta → `sin-conexion` /
   `invalida`, sin tocar nada. Offline es el estado normal del escritorio.

**Sin conflictos por construcción:** el escritorio jamás escribe el catálogo
(es de solo lectura territorial). La dirección es una sola: Neon → local.
Quien publique versiones nuevas al Neon del territorio es el operador (por la
carga inicial de E.5 o por la herramienta de publicación que E.2 documente);
el diseño no exige nada más de esa pieza.

> **Hallazgo de PC-F-E.3, concretado por E.5:** las migraciones del pin NO
> crean las tablas del catálogo. E.5 las hizo nacer con DDL de **fuente
> única** (`catalogo_esquema.sql`): el arranque del motor lo instala VACÍO
> en la base local (paso 2c) y `scripts/primera-carga.mjs` — la herramienta
> del operador — lo aplica y siembra la semilla empaquetada del pin en el
> Neon del territorio, con verificación por contrato de conteos y SHA-256.
> El estado **sin-base** del contrato quedó así: tablas presentes,
> `VersionBase` vacía; la primera corrida con el origen poblado trae TODO
> desde el epoch (§5) — y el 42P01 sigue tolerado para las bases viejas.

## 4. Módulo CONTROLOBRA — transaccional LWW

**Qué existe en el pin (verificado):** cada tabla trae `rev BIGINT` y
`deleted SMALLINT` (tombstone) **ya en el esquema**; `sync_log` es el ledger
(`op_id` PK); el push del navegador es idempotente por `op_id`, ordenado por
jerarquía FK, con LWW por `rev` (rev del servidor ≥ rev entrante → skip) y
descarte de huérfanos; el pull es marca de agua `updated_at > since`
**incluyendo las borradas** (así el borrado se propaga) con LIMIT de
protección (partidas 5000, líneas 20000); el soft-delete hace
`deleted=1, rev+1, updated_at=now()`.

**El diseño (local ↔ Neon) — cero piezas nuevas en la base:** el esquema del
pin YA trae todo lo que el tramo servidor-a-servidor necesita. Ni triggers ni
outbox: Control de Obra se sincroniza por **marca de agua sobre `updated_at`
con fusión LWW por `rev`**, que es exactamente la semántica de
`fusionarCambios`/`decisionLWW` del paquete:

- **Push (local → Neon):** filas con `updated_at > marca_agua_push` (incluidas
  `deleted=1`) → upsert en Neon con la guarda LWW del pin (`rev` entrante ≤
  `rev` de Neon → skip idempotente), en orden topológico FK (el Kahn de D.3
  sobre el catálogo de Neon, mismos rangos que `FK_RANK`: deletes
  hijos→padres, upserts padres→hijos). Cada fila aplicada se registra en el
  `sync_log` de Neon con el `equipo_id` como `device_id` — la traza auditable
  que E.4 enseña, en la MISMA tabla que el pin usa para sus navegadores.
- **Pull (Neon → local):** filas con `updated_at > marca_agua_pull` →
  `decisionLWW` contra la fila local (`rev` mayor gana; `deleted` → aplicar el
  borrado suave local, que el navegador del territorio verá en su próximo pull
  al servidor local). Misma transacción, mismo orden FK.
- **Idempotencia sin `op_id`:** la comparación por `rev` hace el apply
  idempotente de por sí — reintentar un lote caído a mitad reevalúa cada fila
  y las ya aplicadas salen por skip. El `op_id` del navegador resuelve un
  problema (reenvío de ops) que el tramo PG↔PG no tiene.
- **Lotes y continuación:** LIMIT por tabla (los del pin como techo) con
  continuación por marca — un territorio con años de obra no exige una
  transacción infinita.
- **`lineas_cert` (SIN_REV):** contenido por marca de agua; los borrados
  llegan por la certificación padre (`deleted=1`), y el motor purga las líneas
  huérfanas igual que el pin (`purgarLineasPorObra/PorCertificacion`).

**Conflicto concurrente (dos PC certifican la misma obra offline):** gana la
`rev` mayor — la fila completa, semántica de fila del pin. La `rev` la
incrementa el cliente del pin en cada edición, así que la contienda ya está
resuelta por el propio módulo; el motor no inventa nada encima.

## 5. Módulo GESTIÓN — diferencial capturado por trigger + LWW

**El problema (verificado contra el pin):** gestión no tiene motor; 13 de sus
44 tablas NO tienen `updatedAt` (FotoObra, AdjuntoDocumento, MaterialVale,
DependenciaActividad, ImportacionCronograma, LineaBaseCronograma, BloqueoObra,
…); ninguna tiene `rev` ni tombstones; las escrituras van directas por
Prisma. Un escaneo por columnas de la app pierde actualizaciones y todos los
borrados — pérdida silenciosa, justo lo que E.4 veta.

**El diseño — el esquema `sync` (pegamento en NUESTRA base, jamás en el
pin):** el motor lo instala sobre la base local del perfil (y E.2 sobre el
Neon del territorio) DESPUÉS de las migraciones, como D.1 crea la base y D.2
siembra: la lógica del original no cambia; su base de datos local es nuestra
runtime.

> **Concreción de PC-F-E.2:** el SQL DEFINITIVO vive en
> `src-tauri/orquestacion/src/sync_esquema.sql` (fuente única — el mismo
> archivo lo instala el motor Rust por `include_str!` y el bootstrap del
> territorio Neon desde `scripts/neon-bootstrap.mjs`). Tres refinamientos
> que la concreción añadió a este diseño:
>
> 1. **`seq BIGSERIAL` en el outbox**: la marca de agua del PULL es el orden
>    de inserción EN LA BASE FUENTE (monotónico localmente), no la `marca`
>    de reloj de pared — inmune al sesgo entre PC (una marca «futura» jamás
>    hace re-pull eterno). La `marca` viaja con la fila y sigue mandando
>    para el LWW.
> 2. **Semántica de «lo pendiente» en el disparador**: el outbox guarda el
>    ESTADO ACTUAL por fila (un UPDATE sustituye el pendiente previa; un
>    DELETE retira su upsert y deja el tombstone; un re-INSERT retira el
>    tombstone) — el drenaje es trivial y el orden local de eventos jamás
>    resucita un borrado.
> 3. **`sync.adjuntos_pendientes`** (§6) y la resolución por capas del
>    `equipo` (variable de sesión del motor → valor almacenado de la
>    instalación; sin identidad, RAISE — fail-closed con mensaje claro).

> **Concreción de PC-F-E.3** (el motor, `src-tauri/orquestacion/src/sync.rs`):
> dos decisiones de implementación que este diseño deja fijadas:
>
> 1. **El PULL es por marca de agua de `seq` POR RÉPLICA y el push por
>    `drenado`**: con TRES PC por territorio, marcar la copia del extremo
>    remoto como «drenada» dejaría CIEGO al tercer PC — la copia ya servida
>    para A es la que C aún no ha visto. Cada réplica guarda SUS marcas de
>    agua (`pull_outbox_seq`/`pull_tombstones_seq` en `sync.estado`) y tira
>    por `seq` (monotónico en la fuente); el push empuja lo `drenado=false`
>    de ESTA réplica. Consecuencia: los marcadores del EXTREMO son la
>    historia que las demás réplicas aún no han tirado — la compactación del
>    outbox (ventana de corte) es LOCAL solamente.
> 2. **La restauración del respaldo (D.3) no es escritura del territorio**:
>    corre con `SET LOCAL sync.captura='off'` — lo restaurado viene del
>    respaldo del propio territorio, no queda «pendiente de sincronizar»
>    (y en una base sin esquema sync la variable es un GUC huérfano que
>    nadie lee).

```sql
-- La forma esquemática (el SQL completo y comentado: sync_esquema.sql)
CREATE SCHEMA IF NOT EXISTS sync;

-- La captura: toda escritura de la suite queda registrada con fila completa
CREATE TABLE sync.outbox (
  op_id   UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  seq     BIGSERIAL   NOT NULL,        -- marca de agua del pull (orden local)
  tabla   TEXT        NOT NULL,        -- «construchub."Obra"»
  id_fila TEXT        NOT NULL,        -- PK de la fila (texto: los ids lo son)
  datos   JSONB       NOT NULL,        -- fila COMPLETA (la unidad de replicación)
  marca   TIMESTAMPTZ NOT NULL,        -- la firma el PG que recibe la escritura
  equipo  TEXT        NOT NULL,        -- equipo_id de la instalación
  drenado BOOLEAN     NOT NULL DEFAULT false  -- ya empujado (traza compactable)
);
CREATE INDEX ON sync.outbox (tabla, id_fila);
CREATE INDEX ON sync.outbox (drenado, seq);

-- Los deletes: sin ellos, un borrado local es indistinguible de «aún sin sincronizar»
CREATE TABLE sync.tombstones (
  tabla     TEXT        NOT NULL,
  id_fila   TEXT        NOT NULL,
  borrado_en TIMESTAMPTZ NOT NULL,
  equipo    TEXT        NOT NULL,
  PRIMARY KEY (tabla, id_fila)
);

-- El archivo de conflictos: el perdedor NUNCA se descarta en silencio (E.4)
CREATE TABLE sync.conflictos (
  id             BIGSERIAL PRIMARY KEY,
  tabla          TEXT        NOT NULL,
  id_fila        TEXT        NOT NULL,
  fila_perdedora JSONB       NOT NULL,     -- lo que había aquí (o lo que vino)
  fila_ganadora  JSONB       NOT NULL,     -- lo que quedó
  detectado_en   TIMESTAMPTZ NOT NULL,
  resuelto       BOOLEAN     NOT NULL DEFAULT false
);

-- Las marcas de agua y el registro de corridas (traza auditable, E.4)
CREATE TABLE sync.estado (clave TEXT PRIMARY KEY, valor TEXT NOT NULL);
CREATE TABLE sync.corridas (
  id          BIGSERIAL PRIMARY KEY,
  iniciada_en TIMESTAMPTZ NOT NULL,
  fin_en      TIMESTAMPTZ,
  direcciones TEXT        NOT NULL,        -- «push|pull|catalogo|adjuntos»
  conteos     JSONB       NOT NULL,        -- por tabla: enviadas/aplicadas/skips/conflictos
  error       TEXT
);

-- La cola de réplica de adjuntos (§6)
CREATE TABLE sync.adjuntos_pendientes (
  tabla        TEXT        NOT NULL,
  id_fila      TEXT        NOT NULL,
  nombre_local TEXT        NOT NULL,
  intentos     INTEGER     NOT NULL DEFAULT 0,   -- tope de §7 (5)
  ultimo_error TEXT,
  encolado_en  TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (tabla, id_fila)
);
```

**Los triggers** (AFTER INSERT/UPDATE/DELETE, por tabla del conjunto): el
AFTER I/U escribe la fila COMPLETA al outbox (el pull aplica filas, no diffs
de columnas — una fila es siempre autocontenida y sin ambigüedad de merge
parcial); el AFTER DELETE escribe el tombstone. El `marca` lo firma el
servidor PG que recibe la escritura (`now()`). El `equipo` se resuelve por
capas: `current_setting('sync.equipo', true)` si la sesión lo fijó (lo hace
el MOTOR cuando escribe él — p. ej. la reescritura de URL de adjuntos), y si
no — las escrituras de la suite, que no conocen la variable — el valor
ALMACENADO de esta instalación (`sync.estado`: el `equipo_id` que el motor
deja al bootstrap; en la base local siempre es la identidad local, porque
nadie más escribe ahí).

**La fusión (pull desde Neon):** para cada fila del outbox remoto (en orden
de `marca`, lotes con continuación):

1. ¿Tiene tombstone local o remoto más nuevo? → aplicar el borrado
   (DELETE local + tombstone local si vino de allá).
2. Fila local vs entrante por **LWW (marca, equipo)**: gana la marca mayor; a
   marca igual, el `equipo_id` mayor (desempate determinista y estable —
   mismo resultado en cualquier réplica, sin orden de llegada).
3. ¿Gana la entrante? → UPDATE/INSERT local (transacción, orden FK por Kahn
   sobre el catálogo — las FK de gestión ya las recorre el respaldo D.3).
4. ¿Gana la local? → **la entrante se archiva en `sync.conflictos`** con ambas
   filas. Nada se pierde; E.4 la pinta y la decisión es del usuario
   (recuperar al perdedor es aplicarla como escritura NUEVA — el camino
   normal, sin botsón de «deshacer»).

**El push:** drena el outbox local (filas completas + tombstones) hacia Neon
con la MISMA fusión espejada (la guarda LWW corre en Neon: si allá gana, se
aplica; si gana lo de allá, la nuestra viaja al archivo de conflictos DE
NEON — que el próximo pull trae y pinta aquí). El drenaje marca `drenado` y
compacta por ventana (los `drenado=true` más viejos que la ventana de corte
se purgan: el outbox es captura, no archivo histórico — el histórico son las
`corridas`).

**Sesgo de reloj (honesto):** la `marca` es reloj de pared del PG que recibe
la escritura; PCs territoriales sin NTP pueden desviarse. Mitigaciones: (a)
el desempate por `equipo` hace el orden total estable aunque las marcas
coincidan; (b) las filas con marca futura (> `now() + 1 h`) se rechazan y se
reportan en la corrida (sesgo VISIBLE, jamás silencioso); (c) el archivo de
conflictos es la red de seguridad final: un LWW torcido deja el perdedor a un
clic de recuperar, no destruido. Un reloj lógico distribuido (HLC) queda
descartado por ahora: la complejidad no se paga con el archivo de conflictos
ya en el diseño.

**Arranque de las marcas:** primera corrida con la base local recién nacida y
Neon poblado (E.5) → pull desde el epoch (todo); local poblado y Neon vacío
(primer PC del territorio) → push desde el epoch. El diferencial lo resuelve
solo: las marcas nacen en cero y cada lado escanea todo. Las filas con el
mismo PK y contenido distinto (p. ej. el admin sembrado por D.2 contra el
admin de producción cargado por E.5: PKs distintos, coexisten; mismo PK,
gana LWW y el perdedor queda archivado).

## 6. Adjuntos — el canal de réplica (cierra la decisión de D.4)

**El problema:** un adjunto escrito SIN red queda como fila con URL local
(`/gestion/api/adjuntos/archivo/<nombre>`) y binario en el almacén del
equipo. Sincronizar solo la fila deja a los demás PC del territorio con una
URL que no pueden resolver.

**El diseño (réplica en segundo plano, aprobado):**

1. **La escritura no cambia jamás:** siempre al almacén local (offline-first,
   el comportamiento verificado de D.4 intacto).
2. **La cola de réplica:** el motor detecta filas del conjunto con URL local
   en las tablas de adjuntos (FotoObra, AdjuntoDocumento,
   DocumentoExpediente, …) y las encola en `sync.adjuntos_pendientes`
   (tabla, id_fila, nombre_local).
3. **Con red Y solo si el perfil lo pide** (bandera por perfil +
   credenciales Cloudinary en la configuración local — `cloud_name`,
   `api_key`, `api_secret`, jamás en el repo): el motor sube el binario a
   Cloudinary por su API firmada (upload firmado con SHA-1, el algoritmo que
   esa API exige — a mano, familia FIPS, misma disciplina de vectores que el
   SHA-256 de D.3) y obtiene `secure_url` + `public_id`.
4. **La reescritura, idempotente por `public_id`:** el motor actualiza la URL
   de la fila (local→nube) **en ambos lados** — como una escritura más del
   canal de gestión (con su marca y equipo), de modo que la reescritura
   viaja, gana por LWW (es la más nueva) y todos los PC terminan viendo la
   URL de la nube. El archivo local queda como caché (no se borra: offline
   sigue sirviendo por el almacén).
5. **Perfil sin la bandera:** 100 % local, el canal queda desconectado (las
   filas sincronizan igual; sus URLs locales no se reescriben). La decisión
   es del perfil, no del código.

**Conflicto imposible por construcción:** el binario es inmutable una vez
escrito; la URL reescrita es la misma para todos los réplicas (la que
Cloudinary devolvió). Dos equipos que replican el mismo adjunto (uno lo
subió, el otro aún no drena) convergen: el que llega segundo ve el
`public_id` ya en la fila (por el pull) y su cola se limpia sin subir dos
veces — la unicidad la da el nombre canónico `<32hex>.<ext>` del almacén
local, que viaja en la fila y actúa de llave de réplica.

## 7. Semántica transversal

| Preocupación | Regla del diseño |
|---|---|
| **Idempotencia** | El apply es idempotente por comparación LWW en TODOS los canales: reintentar reevalúa y las ya aplicadas salen por skip. Un lote caído a mitad no deja nada a medias (transacción por lote, nunca por fila suelta) |
| **Reintentos** | Backoff por corrida (la corrida registra el error); el outbox/control por marca de agua reencierra lo no confirmado. Tope de intentos solo en el canal de adjuntos (binario: 5 intentos, luego queda visible como pendiente con su error — E.4) |
| **Ventanas de corte** | Las marcas de agua NUNCA retroceden. Ventana de seguridad anti-reloj: filas con marca futura (> 1 h) se rechazan y se reportan en la corrida. Compactación del outbox y de tombstones más viejos que la ventana (90 días por defecto, configurable) — con una EXCEPCIÓN: los tombstones de la primera carga nunca se compactan hasta una segunda corrida exitosa |
| **Trazas auditable** | Cada corrida deja `sync.corridas` (direcciones, conteos por tabla, error); cada fila controlobra aplicada deja `sync_log` en el destino con el `equipo_id`. E.4 pinta ambas |
| **Conflictos** | LWW por fila (controlobra: `rev` del pin; gestión: (marca, equipo)); el perdedor SIEMPRE archivado (`sync.conflictos`) con ambas filas; la resolución es acción del usuario en E.4 (recuperar = reescribir al perdedor como escritura nueva) |
| **Orden FK** | Kahn sobre el catálogo del DESTINO (el patrón del respaldo D.3, ya probado con las FK reales de los tres esquemas): deletes hijos→padres, upserts padres→hijos |
| **Seguridad** | URL/credenciales Neon y Cloudinary en la configuración local del usuario (perfil), jamás en repo ni logs (el registro de la URL usa la forma sin contraseña de `urlParaLog`). TLS obligatorio a Neon (sslmode=require — Neon no acepta menos) |
| **Corte limpio** | Perder la red a mitad de corrida: el lote en vuelo se descarta por transacción, las marcas no avanzan, la corrida queda con su error. Nada de escrituras parciales |

## 8. La dependencia nueva: `rustls`

El crate de orquestación se declaró std puro (PC-F-C.1). El sync exige TLS —
Neon no acepta conexiones sin él y la réplica de adjuntos es HTTPS — y TLS no
se escribe a mano (la categoría que el SHA-256 de D.3 no es: protocolo
criptográfico vivo con auditoría continua). **`rustls`** (TLS 1.2/1.3, Rust
puro, sin dependencias del sistema, compila limpio en Windows/MSVC — la
plataforma del producto) es la ÚNICA dependencia nueva del crate, para: el
transporte del protocolo PG sobre TLS (el `protocolo_pg` de D.3 queda intacto
por debajo) y el cliente HTTPS mínimo del canal de adjuntos (un solo host,
endpoints fijos — el mismo estilo del HTTP a mano de las pruebas). El ADR-0005
registra la excepción consciente.

## 9. Disparadores y ciclo de vida

- **Manual:** el botón «Sincronizar ahora» de E.4 (la acción explícita del
  usuario manda).
- **Automático:** al detectar red, con espera posterior a `SIDECAR_LISTO`
  (jamás durante el arranque crítico) y backoff entre corridas; la corrida
  automática jamás arranca otra mientras una vive (mutex por perfil).
- **Nunca en cascada:** una corrida que aplica cambios del pull NO dispara
  otra (el motor escribe directo por PG, no por la suite — las escrituras del
  MOTOR no pasan por los triggers de captura de gestión: el motor desactiva
  la captura en su transacción (`SET LOCAL sync.captura = off`) para no
  rebotar lo que acaba de llegar — eco del pull, no bucle infinito).

> **Concreción de PC-F-E.4:** el disparador existe como
> `DisparadorSync` en el motor (todo el bucle: esperas, backoff y llave —
> la cáscara solo lo arma, lo tumba en la conmutación y lo detiene en el
> cierre). Sus valores: primera espera **30 s** tras SIDECAR_LISTO,
> intervalo de éxito **5 min**, backoff de fallo **60 s doblando hasta
> 15 min** (pruebas inyectables por `ConfigDisparador`). El «mutex por
> perfil» es un **try_lock compartido** entre el manual y el automático:
> si una corrida vive, el manual se lo dice al usuario («ya hay una
> sincronización en curso») y el automático se salta ESA vuelta sin error
> y retoma al soltar — sin esperas ni colas. La cancelación es
> **cooperativa** (el bucle consulta la bandera entre tramos de sueño de
> 100 ms y antes de cada corrida: una corrida en vuelo termina con sus
> propios topes, jamás se aborta a mitad). Y el disparador solo se arma
> si el perfil trae extremo remoto: un territorio 100 % local no tiene
> nada que sincronizar automáticamente.

## 10. Trazabilidad con `@suite/sync` (los puertos, espejados)

| Pieza de `@suite/sync` (pin) | Espejo en el motor Rust | Dónde |
|---|---|---|
| `PuertoCatalogo` (versionLocal/obtenerMeta/obtenerDif/aplicarDif) + `verificarYAplicar` (5 estados) | Trait `Catalogo` + ciclo idéntico con los mismos cinco estados | §3 |
| `decisionLWW` / `fusionarCambios` (rev, deleted) | `decision_lww` / `fusionar` para el canal controlobra (rev del pin) | §4 |
| `PuertoCola` (trabadas/reencolar/pendientes/marcarSincronizando/borrar/purgarMuertas) | El outbox por marca de agua cubre el mismo contrato sin estados intermedios (una fila drenada o no está; no hay «syncing» que recuperar — la transacción por lote lo hace atómico) | §5 |
| `pushCola` (lote acotado, orden FK, recuperación, purga) | `drenar_outbox` (lotes con continuación, Kahn FK, transacción por lote) | §5 |
| `ordenarOps` / `FK_RANK` | Kahn sobre el catálogo del destino (D.3) — mismos rangos para controlobra | §4/§5 |
| `MAX_INTENTOS` (5) / `LIMITE_LOTE` (200) | Tope de intentos del canal adjuntos (5) / LIMIT por tabla con continuación (los del pin como techo) | §6/§7 |
| `crearEstadoSync` / `iniciarAutoSync` | `sync.corridas` + el disparador automático de §9 | §7/§9 |

El paquete del pin NO se importa (sus adaptadores son navegador-shaped; la
decisión aprobada es contratos, no worker Node): esta tabla ES el reuso que
el Plan Maestro pide — cada regla del paquete probado tiene su espejo
nombrado, y la prueba de E.3 ejercita los mismos escenarios que los tests
del paquete (lote caído, idempotencia, orden FK, LWW, tombstones).

## 11. Qué construye cada sección siguiente

| Sección | Construye sobre este diseño |
|---|---|
| **E.2 (infra Neon)** | El proyecto Neon del territorio en el linaje del pin (migraciones + vistas puente) + el esquema `sync` bootstrap + la extensión del perfil (credenciales, bandera de adjuntos). Criterio: esquema verificado, sin secretos en repo |
| **E.3 (el motor)** | `orquestacion/src/sync.rs` (+ `rustls`): los tres canales + adjuntos, corridas, trazas. Criterio: **prueba de ida y vuelta con dos réplicas y red simulada intermitente** |
| **E.4 (la UI)** | Página de sync (estado por territorio, cola visible, conflictos con decisión asistida) sobre `sync.corridas`/`conflictos`/outbox y comandos IPC. Criterio: escenarios de conflicto resueltos con evidencia |
| **E.5 (primera carga)** | **CONSTRUIDA** con las decisiones del orquestador (sesión 20): arranque **limpio** de datos de producción (lo decidido en D.2 se mantiene — no se toca la base de Vercel) y catálogo desde la **semilla empaquetada del pin** (la v39 del PRECONS III). El DDL del catálogo como fuente única (`catalogo_esquema.sql` — el arranque lo instala vacío; `scripts/primera-carga.mjs` lo siembra en el territorio con conteos y SHA-256 verificados por contrato), y la primera corrida del motor en modo «todo desde el epoch» que lo trae entero a cada PC — verificado contra el Neon real (18 797 filas, rustls + SCRAM) |

## 12. La prueba del criterio E.3 (diseño de la prueba)

Contra el arnés ya probado de D.1–D.4, SIN red verdadera ni Neon real:

- **Dos clústeres efímeros de PG** (A = «local», B = «Neon del territorio» —
  el motor toma la URL del perfil; en la prueba es un PG local sin TLS, como
  las migraciones y el respaldo ya hacen; la capa TLS se prueba aparte con su
  propio certificado de prueba).
- **Ida y vuelta:** escribir en A vía la suite real (flujo HTTP de la prueba
  de adjuntos D.4 reusado) → correr el sync → verificar en B (conteos +
  contenido por el protocolo del motor) → escribir en B (SQL directo por el
  protocolo, simulando otro PC) → correr el sync → verificar en A.
- **Red intermitente:** parar el clúster B a mitad de corrida (pg_ctl stop) →
  la corrida queda con error, nada a medias (transacción por lote) →
  reanimar B → reintentar → convergencia completa. Repetido en ciclo.
- **Conflicto LWW real:** la misma fila editada en A y en B con marcas
  distintas → gana la mayor, el perdedor está en `sync.conflictos` con ambas
  filas → recuperar (reescribir al perdedor) → verla ganar por ser la más
  nueva.
- **Tombstone:** borrar en A → el sync → la fila desaparece en B Y el
  tombstone viaja → borrar en B → converge.
- **Catálogo:** publicar versión N+1 en B → el ciclo del catálogo la trae a
  A (estado `actualizada` con conteo de novedades).
- **Adjuntos (canal):** con el extremo Cloudinary apuntando (por
  configuración de la prueba) a un servidor local que responde la forma de
  Cloudinary (`secure_url`, `public_id`) → la fila reescrita, idempotente en
  la segunda corrida.

> **Concreción de PC-F-E.3:** esta prueba existe como
> `src-tauri/orquestacion/tests/sync.rs` (S1–S9, un verificador por viñeta)
> y corre en la CI (`--test sync`, `--test-threads=1`). La capa TLS +
> autenticación SASL/SCRAM contra el territorio REAL se verificó aparte con
> la corrida operativa contra el Neon del territorio (prueba ignorada
> `neon_real`, credencial por entorno — directriz 2).

---

*La lógica de negocio no se reescribe (ADR-0004): este diseño añade la capa
de pegamento del tramo servidor-a-servidor — el pin sigue siendo la única
fuente de la lógica, y su capa cliente↔servidor local sigue intacta.*
