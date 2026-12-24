# ADR-0002 — Runtime local fiel: Next.js standalone + PostgreSQL embebido

**Estado:** aprobada · **Fecha:** 2026-12-24 · **Fase:** PC-F-0
**Suplanta a:** — · **Relacionados:** [ADR-0001](ADR-0001-stack-tauri.md), [ADR-0003](ADR-0003-datos-territoriales.md), [ADR-0004](ADR-0004-fuente-unica-logica.md)

## Contexto

La suite original es una **aplicación de servidor** (Next.js 16) cuya fuente
de verdad es una base PostgreSQL en Neon, con 38 modelos de negocio, 19
enums, esquemas por módulo, 56 vistas puente, sesión Better Auth y más de un
centenar de rutas API. El encargo exige **100% offline** con **persistencia
100% local** y **lógica de negocio intacta**. El envoltorio Tauri previo
(`ConstrucHub-Desktop`) fracasó en ese objetivo porque solo cacheaba lecturas
y encolaba escrituras: la lógica que las procesa vive en el servidor de la
nube.

Hallazgo habilitante (informe §3): `apps/plataforma/src/lib/db.ts` selecciona
el adaptador de Prisma por URL — `PrismaNeonHttp` solo si la URL contiene
`neon.tech`; **`PrismaPg` por TCP en cualquier otro caso**, que es como ya
corren el dev y los e2e del original. La suite ya fue probada contra
PostgreSQL local.

## Decisión

El escritorio ejecuta **el mismo servidor de la suite, sin modificar, en la
propia PC**:

```
WebView (Tauri 2, ADR-0001)
   │  http://127.0.0.1:<puerto dinámico>        ← nunca sale de localhost
   ▼
Servidor Next.js standalone (sidecar Node 26)   ← el MISMO build de apps/plataforma
   │  Prisma 7 · PrismaPg (TCP)                ← rama ya existente del original
   ▼
PostgreSQL embebido (binarios portables)       ← datos en %APPDATA%, una base
   │                                              por territorio (ADR-0003)
   └─ (opcional, solo con red) sync → Neon del territorio activo
```

- El build standalone de Next.js (`output: 'standalone'`) es soporte oficial
  del framework: `server.js` autocontenido que el host Rust levanta como
  proceso hijo con `DATABASE_URL` local y secretos de sesión inyectados.
- El PostgreSQL embebido se materializa con binarios portables (línea
  `embedded-postgres`/zonky, emvolvable en Rust; la vía exacta de empaquetado
  se decide con el espique PC-F-B.3). Nada de servicios de Windows ni
  permisos elevados: un `postgres` por usuario, en `%APPDATA%`.
- **Migraciones idempotentes al primer arranque**: el dueño único de
  migraciones del original (`apps/plataforma/prisma/migrations`) se aplica
  con `prisma migrate deploy` contra la base local — mismo DDL, cero
  divergencia (PC-F-D.1).
- Los Service Workers y la página `/offline` de la PWA quedan inofensivos en
  el webview: no se eliminan (no se toca el original), simplemente dejan de
  ser necesarios.

## Alternativas consideradas

| Alternativa | Veredicto | Razón principal |
|---|---|---|
| **SQLite local** (`tauri-plugin-sql`/`rusqlite`) | Descartada como base principal | Prisma 7 no soporta `enum` ni `@@schema` en SQLite: traducir el esquema de 38 modelos + 19 enums y las migraciones sería **reescribir la capa de datos** — deriva estructural garantizada y doble mantenimiento eterno. (SQLite sí se usa donde ya se usaba: cachés/outbox de pegamento) |
| **PGlite (Postgres WASM en el webview)** | Descartada | Postgres de verdad, pero el adaptador Prisma→PGlite en el servidor no existe de forma estable, y la persistencia en el almacenamiento del webview es frágil para datos de obra |
| **Reescribir la lógica de servidor en Rust** | Descartada | Más de un centenar de rutas API y repositorios reescritos: la peor deriva de negocio posible |
| **Depender de la nube con caché** (lo que hace el envoltorio previo) | Descartada | Es exactamente el estado actual que el encargo pide superar: sin red no hay escrituras |

## Consecuencias

**Positivas**
- Fidelidad estructural: mismo código, mismas migraciones, misma sesión, mismo
  contrato de red — el servidor local es **indistinguible** del de producción
  para la UI.
- 100% offline real: la única comunicación de red existente es el sync
  opcional por territorio (ADR-0003).
- Los e2e del original ya corren contra PG efímero: la CI de este repo puede
  probar el runtime local igual (PC-F-B.5, PC-F-G.1).

**Negativas / mitigaciones**
- Peso de la instalación (Node + standalone + binarios PG): ~200–350 MB
  instalados. Aceptado: es el costo de ejecutar la suite completa sin tocar
  su código; se mide y se documenta en PC-F-F.
- Arranque con orquestación (PG → migraciones → servidor → webview): el host
  Rust lo secuencia con página de estado y guardas de salud (PC-F-C.2/C.4);
  el arranque en frío se mide en PC-F-G.
- Actualizaciones de la lógica = actualizar el pin del original (ADR-0004),
  deliberado y por fases, nunca silencioso.
