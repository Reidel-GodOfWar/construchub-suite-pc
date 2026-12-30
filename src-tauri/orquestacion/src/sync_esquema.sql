-- =============================================================================
-- ESQUEMA SYNC — la capa de captura del sync territorial (PC-F-E.1 §5, PC-F-E.2)
-- =============================================================================
-- QUÉ ES: el libro mayor del motor de sincronización territorial (ADR-0005):
-- un esquema «sync» con la captura de escrituras (outbox + tombstones), el
-- archivo de conflictos, la traza de corridas y la cola de réplica de
-- adjuntos. Se instala SOBRE una base ya migrada al linaje del pin (las
-- migraciones crean las tablas de negocio; este esquema las observa) — lo
-- hace el instalador del motor (Rust, base local del perfil) y el bootstrap
-- del territorio Neon (scripts/neon-bootstrap.mjs): el MISMO archivo, la
-- MISMA forma, en ambos extremos de la topología dual-primaria.
--
-- POR QUÉ TRIGGERS (la decisión de PC-F-E.1): la captura por columnas de la
-- aplicación es incompleta POR DISEÑO del pin — 13 de las 44 tablas de
-- gestión no traienen «updatedAt» y NINGUNA trae tombstones: un escaneo
-- perdería actualizaciones y todos los borrados (pérdida silenciosa, justo
-- lo que PC-F-E.4 veta). El disparador de la BASE captura toda escritura
-- con fila completa y marca — sin depender de que la aplicación coopere.
--
-- CONVENCIONES QUE RESPETA:
--   - ADR-0004: es pegamento sobre NUESTRA base (la runtime del escritorio,
--     o el Neon del territorio), JAMÁS un cambio al pin — el esquema del
--     original no se toca; este esquema vive aparte y lo observa.
--   - Idempotente al 100% (IF NOT EXISTS / OR REPLACE / DROP+CREATE): se
--     puede re-ejecutar sobre una base ya preparada sin efecto ni error.
--   - La UNIDAD de replicación es la FILA COMPLETA (JSONB): una fila es
--     autocontenida, sin ambigüedad de merge parcial de columnas.
--   - La identidad del escritor («equipo») se resuelve por capas: la
--     variable de sesión «sync.equipo» (la fija el MOTOR cuando escribe él)
--     o, si no, el valor ALMACENADO de esta instalación en sync.estado
--     (la fija el instalador: en la base local siempre es la identidad
--     local, porque la suite no conoce la variable).
--   - El MOTOR apaga la captura cuando aplica lo que llega del pull
--     («SET LOCAL sync.captura = 'off'»): sin eco, sin bucle infinito
--     (PC-F-E.1 §9). Las escrituras de la SUITE nunca la apagan.
--
-- LA SEMÁNTICA DE «LO PENDIENTE» (por qué el disparador BORRA antes de
-- escribir): el outbox guarda el ESTADO ACTUAL de cada fila cambiada y no
-- drenada, no el historial — un UPDATE reemplaza la fila pendiente previa
-- (la marca viaja con la última escritura: last-write-wins), un DELETE
-- retira su upsert pendiente y deja el tombstone (borrar algo que nunca
-- salió no necesita enviar el insert primero), y un INSERT con el id de un
-- tombstone lo retira (la fila volvió a la vida). El drenaje es entonces
-- trivial y el orden de eventos locales jamás puede resucitar un borrado.
-- =============================================================================

-- El esquema propio, aparte del negocio (nunca «public»: ni el pin ni la
-- suite lo confunden con tablas de dominio).
CREATE SCHEMA IF NOT EXISTS sync;

-- La secuencia de orden de los tombstones (existe ANTES que la tabla que
-- la usa como DEFAULT — y aparte del BIGSERIAL del outbox para que cada
-- familia tenga su contador propio).
CREATE SEQUENCE IF NOT EXISTS sync.tombstones_seq;

-- ---------------------------------------------------------------------------
-- ESTADO: llave/valor del motor — la identidad del equipo (la fija el
-- instalador), las marcas de agua y la ventana de compactación (las fijará
-- el motor en PC-F-E.3). Tabla diminuta, lectura barata por trigger.
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS sync.estado (
  clave  TEXT PRIMARY KEY,
  valor  TEXT NOT NULL
);

-- ---------------------------------------------------------------------------
-- OUTBOX: la captura de escrituras — la unidad de replicación. «seq» es el
-- orden de inserción EN ESTA base (la marca de agua del pull del motor:
-- monotónica localmente, inmune al sesgo de reloj entre PC — PC-F-E.1 §5);
-- «marca» es el reloj de pared de la ESCRITURA ORIGINAL (firma el PG que la
-- recibe) y viaja con la fila al otro extremo: la comparación LWW usa la
-- marca ORIGINAL, no la hora en que el dato aterrizó (el push diferido no
-- reordena la historia). «drenado» marca lo ya empujado (compactable).
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS sync.outbox (
  op_id   UUID        NOT NULL DEFAULT gen_random_uuid(),
  seq     BIGSERIAL   NOT NULL,
  tabla   TEXT        NOT NULL,
  id_fila TEXT        NOT NULL,
  datos   JSONB       NOT NULL,
  marca   TIMESTAMPTZ NOT NULL DEFAULT now(),
  equipo  TEXT        NOT NULL,
  drenado BOOLEAN     NOT NULL DEFAULT false,
  CONSTRAINT outbox_pkey PRIMARY KEY (op_id)
);
CREATE INDEX IF NOT EXISTS outbox_por_fila   ON sync.outbox (tabla, id_fila);
CREATE INDEX IF NOT EXISTS outbox_por_drenar ON sync.outbox (drenado, seq);

-- ---------------------------------------------------------------------------
-- TOMBSTONES: los borrados — sin ellos, un DELETE local es indistinguible
-- de «aún sin sincronizar». La fila (tabla, id_fila) es la llave: el
-- borrado MÁS RECIENTE gana (ON CONFLICT actualiza la fecha). El motor los
-- escribe también en el extremo remoto al propagar un borrado (con la
-- marca ORIGINAL), y un INSERT que llegue después con marca mayor los
-- retira (la fila resucitó — el LWW entre borrar y escribir es por marca).
-- «seq» ordena el PULL por marca de agua (la misma lógica del outbox:
-- cada réplica tira de lo que aún no ha visto — PC-F-E.3) y «drenado»
-- marca lo ya EMPUJADO por ESTA réplica (el push es por bandera).
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS sync.tombstones (
  tabla      TEXT        NOT NULL,
  id_fila    TEXT        NOT NULL,
  borrado_en TIMESTAMPTZ NOT NULL DEFAULT now(),
  equipo     TEXT        NOT NULL,
  seq        BIGINT      NOT NULL DEFAULT nextval('sync.tombstones_seq'),
  drenado    BOOLEAN     NOT NULL DEFAULT false,
  CONSTRAINT tombstones_pkey PRIMARY KEY (tabla, id_fila)
);
CREATE INDEX IF NOT EXISTS tombstones_por_fecha ON sync.tombstones (borrado_en);

-- ---------------------------------------------------------------------------
-- CONFLICTOS: el archivo donde el PERDEDOR de una fusión LWW queda a la
-- espera de decisión del usuario (PC-F-E.4: «nunca pierde datos
-- silenciosamente» — ADR-0005). Ambas filas completas: la que quedó
-- (ganadora) y la que llegó (perdedora); «resuelto» lo marca la decisión
-- asistida (recuperar al perdedor es reescribirlo como escritura nueva).
-- «uuid» da identidad ESTABLE al conflicto: el pull lo copia a las demás
-- réplicas del territorio (para que el usuario lo vea en SU PC) sin
-- duplicar (ON CONFLICT por uuid — PC-F-E.3).
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS sync.conflictos (
  id             BIGSERIAL   PRIMARY KEY,
  uuid           UUID        NOT NULL DEFAULT gen_random_uuid(),
  tabla          TEXT        NOT NULL,
  id_fila        TEXT        NOT NULL,
  fila_perdedora JSONB       NOT NULL,
  fila_ganadora  JSONB       NOT NULL,
  detectado_en   TIMESTAMPTZ NOT NULL DEFAULT now(),
  resuelto       BOOLEAN     NOT NULL DEFAULT false
);

-- ---------------------------------------------------------------------------
-- CORRIDAS: la traza auditable de cada corrida del motor (qué direcciones,
-- qué conteos por tabla, qué error si falló) — la tabla que la UI de sync
-- (PC-F-E.4) pinta y la bitácora del usuario consulta.
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS sync.corridas (
  id          BIGSERIAL   PRIMARY KEY,
  iniciada_en TIMESTAMPTZ NOT NULL DEFAULT now(),
  fin_en      TIMESTAMPTZ,
  direcciones TEXT        NOT NULL,
  conteos     JSONB       NOT NULL,
  error       TEXT
);

-- ---------------------------------------------------------------------------
-- ADJUNTOS PENDIENTES: la cola de réplica a la nube (PC-F-E.1 §6, la
-- decisión diferida de PC-F-D.4): filas del conjunto cuya URL es local
-- («/gestion/api/adjuntos/archivo/…») esperando subida a Cloudinary y
-- reescritura de URL. Con red y SOLO si el perfil lo pide; «intentos»
-- sigue el tope de PC-F-E.1 §7 (5) y «ultimo_error» deja el diagnóstico
-- visible para la UI.
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS sync.adjuntos_pendientes (
  tabla        TEXT        NOT NULL,
  id_fila      TEXT        NOT NULL,
  nombre_local TEXT        NOT NULL,
  intentos     INTEGER     NOT NULL DEFAULT 0,
  ultimo_error TEXT,
  encolado_en  TIMESTAMPTZ NOT NULL DEFAULT now(),
  CONSTRAINT adjuntos_pendientes_pkey PRIMARY KEY (tabla, id_fila)
);

-- ---------------------------------------------------------------------------
-- LA FUNCIÓN DE CAPTURA — un solo disparador por tabla (INSERT/UPDATE/
-- DELETE se distinguen por TG_OP). El nombre calificado de la tabla llega
-- por argumento (TG_ARGV[0]) en la forma canónica lista para usar:
-- esquema."Tabla" (la misma del respaldo de PC-F-D.3).
-- ---------------------------------------------------------------------------
CREATE OR REPLACE FUNCTION sync.capturar() RETURNS trigger
LANGUAGE plpgsql AS $capturar$
DECLARE
  v_tabla  text;
  v_id     text;
  v_equipo text;
  v_apagar text;
BEGIN
  v_tabla := TG_ARGV[0];

  -- El motor apaga la captura cuando aplica lo que llega del pull (eco) o
  -- cuando escribe el extremo remoto (la pareja fila+outbox la escribe ÉL,
  -- con la marca ORIGINAL). «missing_ok»: la variable no existe salvo que
  -- el motor la haya fijado en ESTA transacción.
  SELECT current_setting('sync.captura', true) INTO v_apagar;
  IF v_apagar = 'off' THEN
    RETURN NULL;  -- disparador AFTER: el retorno se ignora.
  END IF;

  -- La identidad del escritor: la variable de sesión (el motor) o la
  -- almacenada (la suite — que no conoce la variable). Sin identidad NO se
  -- captura a ciegas: una escritura sin «equipo» rompería el desempate LWW
  -- de arriba a abajo; el fallo señala que el bootstrap quedó a medias y
  -- se arregla re-ejecutando el instalador (fail-closed, mensaje claro).
  SELECT current_setting('sync.equipo', true) INTO v_equipo;
  IF v_equipo IS NULL OR v_equipo = '' THEN
    SELECT valor INTO v_equipo FROM sync.estado WHERE clave = 'equipo_id';
  END IF;
  IF v_equipo IS NULL OR v_equipo = '' THEN
    RAISE EXCEPTION
      'sync: la escritura no tiene identidad de equipo (falta sync.estado.equipo_id — re-ejecutar la preparación del territorio)';
  END IF;

  IF TG_OP = 'DELETE' THEN
    v_id := to_jsonb(OLD) ->> 'id';
    -- El upsert pendiente de esta fila sobra: el borrado lo sustituye.
    DELETE FROM sync.outbox
     WHERE tabla = v_tabla AND id_fila = v_id AND NOT drenado;
    -- El tombstone: el borrado MÁS RECIENTE gana (marca nueva) y su «seq»
    -- AVANZA (las demás réplicas tiran por marca de agua de seq — el
    -- borrado reiterado de la misma fila debe ser visible al pull).
    INSERT INTO sync.tombstones (tabla, id_fila, equipo)
    VALUES (v_tabla, v_id, v_equipo)
    ON CONFLICT (tabla, id_fila)
    DO UPDATE SET borrado_en = now(), equipo = EXCLUDED.equipo,
                  seq = nextval('sync.tombstones_seq');
    RETURN NULL;
  END IF;

  -- INSERT o UPDATE: la fila COMPLETA tal como quedó (NEW), la marca la
  -- firma ESTE servidor ahora, el equipo es quien escribió.
  v_id := to_jsonb(NEW) ->> 'id';
  -- El estado previo pendiente queda sustituido (semántica de «lo
  -- pendiente»: UNA fila por fila cambiada, la última escritura).
  DELETE FROM sync.outbox
   WHERE tabla = v_tabla AND id_fila = v_id AND NOT drenado;
  -- La fila volvió a la vida: el tombstone previo ya no cuenta.
  DELETE FROM sync.tombstones WHERE tabla = v_tabla AND id_fila = v_id;
  INSERT INTO sync.outbox (tabla, id_fila, datos, equipo)
  VALUES (v_tabla, v_id, to_jsonb(NEW), v_equipo);
  RETURN NULL;
END
$capturar$;

-- ---------------------------------------------------------------------------
-- LOS DISPARADORES — el conjunto de sincronización de PC-F-E.1 §2:
--   · 33 tablas de negocio del esquema «construchub» (gestión)
--   · 2 de identidad de plataforma del esquema «auth» (plataforma_user y
--     plataforma_account: la identidad es del TERRITORIO — el mismo ingreso
--     sirve en cualquier PC del territorio)
--   · NADA de: sesiones/notificaciones/auditoría local (estado del
--     dispositivo), controlobra (su sync es por rev/updated_at del propio
--     pin — sin captura), precons (catálogo de solo lectura) ni el propio
--     esquema sync (bookkeeping, no dato).
-- La lista de tablas existe UNA vez aquí (fuente única); DROP+CREATE los
-- hace idempotentes ante re-instalación.
-- ---------------------------------------------------------------------------
DROP TRIGGER IF EXISTS sync_captura ON construchub."Usuario";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."Usuario"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."Usuario"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."EjercicioContable";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."EjercicioContable"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."EjercicioContable"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."Obra";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."Obra"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."Obra"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."FotoObra";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."FotoObra"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."FotoObra"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."HabitacionFueraOrden";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."HabitacionFueraOrden"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."HabitacionFueraOrden"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."ObjetoObra";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."ObjetoObra"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."ObjetoObra"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."ActividadCronograma";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."ActividadCronograma"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."ActividadCronograma"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."DependenciaActividad";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."DependenciaActividad"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."DependenciaActividad"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."ImportacionCronograma";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."ImportacionCronograma"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."ImportacionCronograma"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."LineaBaseCronograma";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."LineaBaseCronograma"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."LineaBaseCronograma"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."CartaLimite";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."CartaLimite"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."CartaLimite"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."CartaLimiteItem";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."CartaLimiteItem"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."CartaLimiteItem"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."AreaEjecucion";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."AreaEjecucion"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."AreaEjecucion"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."AreaCantidad";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."AreaCantidad"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."AreaCantidad"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."InformeEjecucionInversion";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."InformeEjecucionInversion"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."InformeEjecucionInversion"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."Movimiento";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."Movimiento"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."Movimiento"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."ConfiguracionItem";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."ConfiguracionItem"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."ConfiguracionItem"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."AdjuntoDocumento";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."AdjuntoDocumento"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."AdjuntoDocumento"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."ValeSalida";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."ValeSalida"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."ValeSalida"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."MaterialVale";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."MaterialVale"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."MaterialVale"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."OfertaComercial";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."OfertaComercial"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."OfertaComercial"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."FacturaComercial";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."FacturaComercial"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."FacturaComercial"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."SolicitudOferta";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."SolicitudOferta"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."SolicitudOferta"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."FacturaServicio";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."FacturaServicio"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."FacturaServicio"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."PresupuestoObra";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."PresupuestoObra"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."PresupuestoObra"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."CertificacionObra";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."CertificacionObra"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."CertificacionObra"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."ExpedienteObra";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."ExpedienteObra"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."ExpedienteObra"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."DocumentoExpediente";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."DocumentoExpediente"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."DocumentoExpediente"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."BloqueoObra";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."BloqueoObra"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."BloqueoObra"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."RepresentanteDesignado";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."RepresentanteDesignado"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."RepresentanteDesignado"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."ModeloPrecons3";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."ModeloPrecons3"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."ModeloPrecons3"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."InventarioItem";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."InventarioItem"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."InventarioItem"');

DROP TRIGGER IF EXISTS sync_captura ON construchub."AnotacionLibroObra";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON construchub."AnotacionLibroObra"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('construchub."AnotacionLibroObra"');

DROP TRIGGER IF EXISTS sync_captura ON auth."plataforma_user";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON auth."plataforma_user"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('auth."plataforma_user"');

DROP TRIGGER IF EXISTS sync_captura ON auth."plataforma_account";
CREATE TRIGGER sync_captura AFTER INSERT OR UPDATE OR DELETE ON auth."plataforma_account"
  FOR EACH ROW EXECUTE FUNCTION sync.capturar('auth."plataforma_account"');

-- ---------------------------------------------------------------------------
-- ACTUALIZACIÓN DE BASES YA PREPARADAS (PC-F-E.3): las columnas del motor
-- multi-réplica llegan por ALTER idempotente — la base del territorio Neon
-- preparada por PC-F-E.2 las recibe re-ejecutando ESTE archivo (el
-- bootstrap es idempotente) sin perder dato ni identidad alguno.
-- ---------------------------------------------------------------------------
ALTER TABLE sync.tombstones ADD COLUMN IF NOT EXISTS seq BIGINT;
ALTER TABLE sync.tombstones ADD COLUMN IF NOT EXISTS drenado BOOLEAN NOT NULL DEFAULT false;
-- El DEFAULT de «seq» (el ADD COLUMN no lo trae y el INSERT del disparador
-- lo necesita en la vía de actualización, igual que en la de instalación).
ALTER TABLE sync.tombstones ALTER COLUMN seq SET DEFAULT nextval('sync.tombstones_seq');
-- Relleno de «seq» para filas viejas sin él (la secuencia ya vive arriba).
UPDATE sync.tombstones SET seq = nextval('sync.tombstones_seq') WHERE seq IS NULL;
ALTER TABLE sync.tombstones ALTER COLUMN seq SET NOT NULL;
ALTER TABLE sync.conflictos ADD COLUMN IF NOT EXISTS uuid UUID NOT NULL DEFAULT gen_random_uuid();
-- Los índices sobre las columnas nuevas van DESPUÉS de sus ALTER: en la vía
-- de actualización (una base E.2) las columnas nacen arriba — los índices
-- de la sección de creación todavía no las vería.
CREATE INDEX IF NOT EXISTS outbox_por_seq     ON sync.outbox (seq);
CREATE INDEX IF NOT EXISTS tombstones_por_seq ON sync.tombstones (seq);
CREATE UNIQUE INDEX IF NOT EXISTS conflictos_por_uuid ON sync.conflictos (uuid);
