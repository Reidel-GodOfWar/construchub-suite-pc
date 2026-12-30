# ADR-0005 — Motor de sincronización territorial en la orquestación Rust, con los contratos de `@suite/sync`

**Estado:** aprobada · **Fecha:** 2026-12-30 · **Fase:** PC-F-E.1
**Suplanta a:** — · **Relacionados:**
[ADR-0002](ADR-0002-runtime-local-fiel.md),
[ADR-0003](ADR-0003-datos-territoriales.md),
[ADR-0004](ADR-0004-fuente-unica-logica.md)

## Contexto

ADR-0003 prometió la sincronización opcional del territorio contra su proyecto
Neon. El pin trae `@suite/sync`, un paquete con DOS motores probados en
producción y desacoplados por puertos inyectables: **catálogo** (diff-pull
versionado, patrón de PreconsNav) y **transaccional** (cola LWW con push
idempotente y fusión por `rev`, patrón de Control de Obra). El módulo
**gestión** no tiene motor alguno (Plan Maestro PC-F-E.1: «diferencial/LWW por
definir»), 13 de sus 44 tablas carecen de `updatedAt` y ninguna tiene
tombstones: la captura por columnas de la aplicación es incompleta.

PC-F-E.1 exige un diseño fino por módulo **aprobado por el orquestador antes
de escribir el motor**. Las tres decisiones de fondo se le presentaron el
2026-12-30 y resolvió con las recomendaciones.

## Decisión

1. **El motor vive en el crate de orquestación (Rust), con los CONTRATOS de
   `@suite/sync` espejados 1:1** — no un worker Node que importe el paquete.
   El reuso que manda es el de SEMÁNTICA e INTERFAZ: los puertos del paquete
   (`PuertoCola`, `PuertoPush`, `PuertoCatalogo` y las reglas de
   `pushCola`/`fusionarCambios`/`verificarYAplicar`) se documentan como traits
   Rust con tabla de trazabilidad regla por regla
   ([diseño §10](../planificacion/diseno-sync-territorial.md)). Los
   adaptadores del original son navegador-shaped (Dexie/fetch): para un sync
   servidor-a-servidor habría que escribirlos nuevos de todos modos; el motor
   Rust ya tiene el cliente PG con COPY (PC-F-D.3), el orden topológico FK y
   el arnés de pruebas contra clústeres reales.
2. **Topología dual-primaria por territorio con resolución LWW.** Cada
   territorio son DOS réplicas del mismo linaje de esquema — la base local del
   perfil y el proyecto Neon del territorio — y ambas aceptan escrituras
   (varios PC por territorio es el caso real; es la razón por la que los
   conflictos importan). El motor sincroniza en ambas direcciones con
   semántica por módulo; el perdedor de un conflicto JAMÁS se descarta en
   silencio (archivo de conflictos, decisión asistida en PC-F-E.4).
3. **Gestión: diferencial capturado por trigger + LWW + tombstones.** El motor
   instala, como capa de pegamento sobre NUESTRA base (jamás sobre el pin), un
   esquema `sync` con outbox, tombstones, conflictos y marcas de agua, y
   triggers AFTER INSERT/UPDATE/DELETE sobre el conjunto de tablas
   territoriales: toda escritura de la suite queda capturada con fila completa
   y marca — sin depender de que el pin mantenga `updatedAt`. La fusión es LWW
   por (marca, equipo) con desempate determinista.
4. **Adjuntos: réplica en segundo plano hacia Cloudinary con reescritura de
   URL** (cierra la decisión diferida de PC-F-D.4). La escritura no cambia
   (siempre local, 100 % offline); con red y solo si el perfil lo pide, el
   motor sube el binario a Cloudinary y reescribe la URL de la fila
   (local→nube) en ambos lados, idempotente por `public_id`. Credenciales en
   la configuración local del usuario, jamás en el repo (directriz 2).

## Excepción consciente a «std puro»

El crate de orquestación se declaró std puro en PC-F-C.1. El sync territorial
exige **TLS** (Neon no acepta conexiones sin él; la subida a Cloudinary es
HTTPS) y TLS no se escribe a mano: es un protocolo criptográfico vivo con
auditoría continua — la categoría exacta que el SHA-256 a mano de PC-F-D.3 NO
es. El motor suma **`rustls`** (TLS 1.2/1.3 en Rust puro, sin dependencias del
sistema, compila limpio en Windows/MSVC) como ÚNICA dependencia nueva del
crate, para el transporte del protocolo PG sobre TLS y el cliente HTTPS de la
réplica de adjuntos. La firma de subida de Cloudinary usa SHA-1 (el algoritmo
que SU API exige): a mano, misma familia FIPS y misma disciplina de vectores
que el SHA-256 de D.3.

## Consecuencias

- La capa cliente↔servidor local del pin NO se toca: la WebView sigue
  sincronizando con el servidor local por los endpoints propios del original
  (Dexie, `/api/sync`). El motor solo añade el tramo servidor-a-servidor
  (local ↔ Neon).
- El sidecar sigue siendo Node pelado, cero dependencias (convención de
  PC-F-B.4 intacta).
- El grafo de Rust del crate gana una dependencia documentada y acotada
  (rustls); todo lo demás del motor reusa `protocolo_pg`, el Kahn de D.3 y los
  patrones de prueba de D.1–D.4.
- Las secciones siguientes construyen sobre esto: E.2 (infra Neon + esquema
  `sync` en la nube), E.3 (el motor y su prueba de ida y vuelta con red
  intermitente), E.4 (la UI: estado, cola, conflictos con decisión asistida),
  E.5 (primera carga desde producción).
