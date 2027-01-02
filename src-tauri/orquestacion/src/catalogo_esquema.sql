-- =============================================================================
-- CATÁLOGO PRECONS — el DDL que las migraciones del pin NO traen (PC-F-E.5)
-- =============================================================================
-- QUÉ ES: las cinco tablas del catálogo normativo territorial (ADR-0003:
-- PRECONS III, Res. 173/2025 — el catálogo se CONSUME desde el escritorio,
-- jamás se escribe): SobreGrupo → Grupo → SubGrupo → Renglon, versionadas
-- por «versionBase» con «activo» como baja (el tombstone de catálogo del
-- contrato @suite/sync), y VersionBase publicando las versiones.
--
-- POR QUÉ existe este archivo: HALLAZGO de PC-F-E.3 — las migraciones del
-- pin NO crean estas tablas (el prisma del original las modela, pero su
-- carga vive en la semilla, no en el esquema); el canal del catálogo del
-- motor reportaba «sin-base» (42P01) esperándolas. PC-F-E.5 las hace nacer
-- con FUENTE ÚNICA: este archivo es el MISMO SQL que instala el arranque
-- en la base local del perfil (include_str! del módulo catalogo_esquema)
-- y que aplica la primera carga del operador en el Neon del territorio
-- (scripts/primera-carga.mjs) — una sola verdad, dos vías de aplicación,
-- el patrón de sync_esquema.sql.
--
-- LA DATA no viene aquí: el DDL nace VACÍO en ambos extremos. La carga
-- inicial es la corrida del motor en modo «todo desde el epoch» (diseño
-- §5 «Arranque de las marcas»): el operador siembra la semilla empaquetada
-- del pin en el Neon del territorio (primera-carga.mjs) y la primera
-- corrida de cada PC del territorio la trae entera — el canal del
-- catálogo es diff-pull: la dirección es UNA sola, Neon → local.
--
-- CONVENCIONES DE LA SUITE que respeta:
--   - La forma es EXACTA a los modelos del schema.prisma del pin (app
--     preconsnav): mismas columnas, mismos tipos (Decimal(12,4) para los
--     costos del renglón), mismos índices — para el prisma del pin que
--     corre dentro del runtime local estas tablas son indistinguibles de
--     las que su propio esquema describiría (ADR-0004: nada de formas
--     propias donde el pin ya fijó una).
--   - Identificadores camelCase entrecomillados, la convención del prisma
--     del pin en PostgreSQL.
--   - Idempotencia real: TODO es CREATE ... IF NOT EXISTS — re-ejecutar
--     sobre una base ya preparada no toca nada (la disciplina del
--     esquema sync y de las migraciones de D.1).
--   - El nombre de las FK sigue la convención de prisma (<Tabla>_<campo>_fkey)
--     para que un futura migración del pin que traiga estas tablas pueda
--     reconocerlas — si eso algún día pasa, la ventana de actualización
--     del pin (PC-F-G.4) es donde se reconcilian, no aquí.
-- =============================================================================

-- Sobre Grupo (2 dígitos): la sección del listado oficial.
CREATE TABLE IF NOT EXISTS public."SobreGrupo" (
    "codigo" TEXT PRIMARY KEY,
    "descripcion" TEXT NOT NULL,
    "orden" INTEGER NOT NULL,
    "versionBase" INTEGER NOT NULL,
    "activo" BOOLEAN NOT NULL DEFAULT true
);
CREATE INDEX IF NOT EXISTS "SobreGrupo_versionBase_idx"
    ON public."SobreGrupo" ("versionBase");

-- Grupo (3 dígitos): hereda el prefijo de su Sobre Grupo.
CREATE TABLE IF NOT EXISTS public."Grupo" (
    "codigo" TEXT PRIMARY KEY,
    "descripcion" TEXT NOT NULL,
    "sobreGrupoId" TEXT NOT NULL,
    "versionBase" INTEGER NOT NULL,
    "activo" BOOLEAN NOT NULL DEFAULT true,
    CONSTRAINT "Grupo_sobreGrupoId_fkey" FOREIGN KEY ("sobreGrupoId")
        REFERENCES public."SobreGrupo" ("codigo")
);
CREATE INDEX IF NOT EXISTS "Grupo_versionBase_idx"
    ON public."Grupo" ("versionBase");
CREATE INDEX IF NOT EXISTS "Grupo_sobreGrupoId_idx"
    ON public."Grupo" ("sobreGrupoId");

-- Sub Grupo (4 dígitos): hereda el prefijo de su Grupo.
CREATE TABLE IF NOT EXISTS public."SubGrupo" (
    "codigo" TEXT PRIMARY KEY,
    "descripcion" TEXT NOT NULL,
    "grupoId" TEXT NOT NULL,
    "versionBase" INTEGER NOT NULL,
    "activo" BOOLEAN NOT NULL DEFAULT true,
    CONSTRAINT "SubGrupo_grupoId_fkey" FOREIGN KEY ("grupoId")
        REFERENCES public."Grupo" ("codigo")
);
CREATE INDEX IF NOT EXISTS "SubGrupo_versionBase_idx"
    ON public."SubGrupo" ("versionBase");
CREATE INDEX IF NOT EXISTS "SubGrupo_grupoId_idx"
    ON public."SubGrupo" ("grupoId");

-- Renglón constructivo (5–7 dígitos): los costos por componente en CUP,
-- Decimal(12,4) — la precisión del listado oficial.
CREATE TABLE IF NOT EXISTS public."Renglon" (
    "codigo" TEXT PRIMARY KEY,
    "descripcion" TEXT NOT NULL,
    "unidad" TEXT,
    "total" DECIMAL(12,4),
    "sinMat" DECIMAL(12,4),
    "mat" DECIMAL(12,4),
    "mo" DECIMAL(12,4),
    "eq" DECIMAL(12,4),
    "peso" DECIMAL(12,4),
    "subGrupoId" TEXT NOT NULL,
    "versionBase" INTEGER NOT NULL,
    "activo" BOOLEAN NOT NULL DEFAULT true,
    CONSTRAINT "Renglon_subGrupoId_fkey" FOREIGN KEY ("subGrupoId")
        REFERENCES public."SubGrupo" ("codigo")
);
CREATE INDEX IF NOT EXISTS "Renglon_versionBase_idx"
    ON public."Renglon" ("versionBase");
CREATE INDEX IF NOT EXISTS "Renglon_subGrupoId_idx"
    ON public."Renglon" ("subGrupoId");
CREATE INDEX IF NOT EXISTS "Renglon_descripcion_idx"
    ON public."Renglon" ("descripcion");

-- El registro de cada versión publicada de la base (para /api/meta del
-- pin y la auditoría de la carga): fecha de publicación y SHA-256 del
-- paquete completo (precons.json) — el patrón del sembrar-neon original.
CREATE TABLE IF NOT EXISTS public."VersionBase" (
    "version" INTEGER PRIMARY KEY,
    "fecha" TIMESTAMP(3) NOT NULL,
    "descripcion" TEXT NOT NULL,
    "sha256" TEXT NOT NULL UNIQUE
);
CREATE INDEX IF NOT EXISTS "VersionBase_fecha_idx"
    ON public."VersionBase" ("fecha");
