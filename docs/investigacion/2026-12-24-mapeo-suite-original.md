# Mapeo completo de la suite original (construchub-suite) — PC-F-0

**Fecha:** 2026-12-24 · **Fase:** PC-F-0 (investigación y planificación)
**Fuente analizada:** clon de solo-lectura de
[`ReidelAlcantara/construchub-suite`](https://github.com/ReidelAlcantara/construchub-suite)
· `main` · SHA `995a8e4525db633e8fa5970b06bce48c6b44192c` (2026-12-20)
**Método:** el zip adjunto no llegó al canal; se trabajó sobre el clon del
repo público autorizado para consulta (el original permanece intocado en
producción, sin una sola escritura).

---

## 1. Resumen ejecutivo

La suite original es un **monorepo pnpm 12.28 + Turborepo** (Node 26) que ha
fusionado progresivamente tres aplicaciones del sector de la construcción en
Cuba dentro de **un solo servidor Next.js 16** (`apps/plataforma`, el «shell»),
desplegado como PWA en Vercel sobre **un único proyecto Neon** con un esquema
PostgreSQL por módulo. Los módulos se montan como paquetes de workspace
(`@suite/modulo-*`) con su UI y su dominio; la lógica de servidor (API routes,
repositorios sobre Prisma 7, sesión Better Auth) vive en el shell.

El requisito del envoltorio de escritorio — **100% offline, persistencia 100%
local, una base de datos por territorio con sync opcional a Neon, y lógica de
negocio intacta** — es hoy imposible porque la fuente de verdad es el
despliegue en la nube: sin red no hay escrituras (el envoltorio Tauri previo
de ConstrucHub las rechaza y las encola, y la lógica que las procesa vive en
el servidor). La salida, documentada en los ADR-0002/0003, es ejecutar **el
mismo servidor Next.js en local** contra un **PostgreSQL embebido** y añadir
una capa de sincronización territorial opcional.

## 2. Estructura del monorepo original

```
construchub-suite/  (pnpm + Turborepo · Node 26)
├── apps/
│   ├── plataforma/        # EL SHELL (Next.js 16.5.1): sesión, conmutador y módulos montados
│   ├── construchub/       # módulo de gestión (SPA MVVM + 103 rutas API + Prisma) — histórico
│   ├── preconsnav/        # módulo PRECONS III (offline-first, Dexie + diff-pull) — histórico
│   ├── control-obra/      # módulo del inversionista (offline-first, Dexie + cola LWW) — histórico
│   ├── calcmat/           # cuarto módulo (fase F-F.1, pendiente)
│   └── fichacosto/        # quinto módulo (propuesta F-G.1)
├── packages/              # lógica compartida extraída del código duplicado
│   ├── modulo-construchub/ # componentes UI del módulo gestión (extracción F-D.5(b) en curso)
│   ├── modulo-controlobra/ # módulo montable COMPLETO (vistas + dominio + servidor LWW)
│   ├── modulo-preconsnav/  # módulo montable COMPLETO (navegador + sync diff-pull)
│   ├── sync/               # motor unificado: catálogo (diff-pull) + transaccional (cola LWW)
│   ├── precons-datos/      # tipos y lectura del PRECONS III (16 847 renglones)
│   ├── auth/               # envoltorio Better Auth (fábrica con opciones)
│   ├── ui/                 # tokens glass/neón + componentes base
│   └── config/             # ESLint 9 + TS estricto + Prettier compartidos
└── docs/                   # investigacion · planificacion · bitacora · adr
```

**Los tres módulos montados hoy en el shell** (lo que el encargo llama «las
tres aplicaciones»):

| Módulo | Ruta en el shell | Qué hace | Almacenamiento cliente |
|---|---|---|---|
| ConstrucHub (gestión) | `/gestion` | Obras, cronogramas CPM, almacén, facturación, expedientes, certificaciones, informes | Sin almacén local: todo pasa por las rutas API del servidor |
| PreconsNav | `/precons` | Navegador del PRECONS III (Res. 173/2025 MICONS), 16 847 renglones | Dexie (IndexedDB) + **diff-pull** por `versionBase` |
| Control de Obra | `/obra` | Control de obra y certificaciones del inversionista | Dexie (IndexedDB) + **cola LWW** (`rev`/`deleted`, idempotencia `opId`) |

## 3. La capa de datos (hallazgo decisivo)

- **Prisma 7.10.1 con dos schemas** en `apps/plataforma/prisma/`:
  `schema.prisma` (identidad Better Auth, tablas `plataforma_*`) y
  `gestion.prisma` (38 modelos de negocio + 19 enums, `@@schema("construchub")`).
  Ambos `provider = "postgresql"`.
- **Neon consolidado** (sesión F-D.6): un solo proyecto («construchub suite
  db») con esquemas `construchub` / `precons` / `controlobra` / `auth` y **56
  vistas puente** en `public` refrescables por
  `SELECT public.refrescar_vistas_puente();`. El dueño único de migraciones es
  `apps/plataforma/prisma/migrations` (sesión 35): el build de producción del
  shell corre `prisma migrate deploy` guardado por `VERCEL_ENV`.
- **Selección de adaptador en `src/lib/db.ts`** — el hallazgo que habilita
  todo este proyecto:

  ```ts
  const adapter = url.includes('neon.tech')
    ? new PrismaNeonHttp(url, { … })      // HTTPS serverless en producción
    : new PrismaPg({ connectionString: url }) // TCP en dev/E2E
  ```

  **La suite ya corre contra PostgreSQL local por TCP** (es lo que hacen el
  dev y los e2e con PG efímero). Un PostgreSQL embebido en la PC no exige ni
  una línea nueva en la capa de datos: basta con `DATABASE_URL` local.

- **Motores de sincronización (`@suite/sync`):** agnósticos de almacenamiento
  y transporte (puertos inyectables). Dos modos ya probados en producción:
  - *Catálogo* (diff-pull, PreconsNav): `verificarYAplicar` con cinco estados,
    nunca lanza, validación `esDifValido`. Solo lectura: nunca empuja.
  - *Transaccional* (cola LWW, Control de Obra): `pushCola` con trabas, purga
    de muertas, lotes de 200, orden por jerarquía FK, idempotencia `opId`,
    red caída → `pending`; `fusionarCambios` decide LWW por `rev` con
    tombstones.

## 4. Autenticación y sesión

- **Pila dual** (F-D.1): Better Auth (identidad de plataforma, tablas
  `plataforma_*`) convive con el PIN+JWT histórico de ConstrucHub; el puente
  impone SEC-05 en la pila nueva. `/api/auth-plataforma` es fail-closed y la
  alta administrativa sale de `/api/usuarios/[id]`.
- En el escritorio la sesión se valida **contra el servidor local** — la
  misma pila, los mismos secretos inyectados al arrancar (nunca en el repo).

## 5. Envoltorios de escritorio previos (precedente técnico)

El original ya contiene dos cáscaras Tauri 2 que este repo hereda como
patrón, no como código:

| Envoltorio | Estado | Enfoque | Por qué no cumple el encargo |
|---|---|---|---|
| `apps/preconsnav/src-tauri` | Tauri 2, iconos NSIS/MSI | Cáscara del módulo PRECONS | Solo un módulo; no la suite |
| `apps/construchub/desktop` (v1.0.8, `ConstrucHub-Desktop`) | Tauri 2 + Vite, updater con `latest.json` de GitHub Releases, NSIS español | **Proxy online**: `fetch` interceptado → comando Rust `api_request` | GET online→proxy+caché SQLite / offline→caché con `x-construchub-cache: stale`; **escrituras online→proxy al servidor, offline→RECHAZO** y encolado en outbox SQLite (la lógica que las procesa vive en la nube). La fuente de verdad sigue siendo Vercel: **no es 100% offline** |

Lecciones que sí se heredan: interceptor global de `fetch` instalado antes de
montar React, CSP explícita, updater con `latest.json` en GitHub Releases,
NSIS en español, y outbox auditable en SQLite.

## 6. La brecha offline, superficie por superficie

| Superficie | Hoy (PWA/Vercel) | Brecha para 100% offline | Dónde se resuelve en este repo |
|---|---|---|---|
| Lógica de servidor (rutas API, repositorios, validaciones) | Corre en Vercel | Debe correr en la PC | ADR-0002: sidecar Next.js standalone |
| Base de datos | Neon (HTTPS serverless) | Debe ser local, mismo esquema y migraciones | ADR-0002: PostgreSQL embebido + `PrismaPg` TCP |
| Sesión (Better Auth + pila dual) | Tablas en Neon | Tablas en la base local | ADR-0002 (misma base, migración idempotente) |
| Sync de catálogos (PreconsNav) | `/api/sync` del shell | Igual, contra el servidor local; a Neon solo con red | ADR-0003 + PC-F-E |
| Sync transaccional (Control de Obra) | `/api/sync/push\|pull` | Igual | ADR-0003 + PC-F-E |
| Módulo gestión (ConstrucHub) | Servidor como fuente de verdad | Igual en local; sync territorial por diseñar | PC-F-E (diseño por módulo) |
| Adjuntos y fotos (Cloudinary) | Servicio externo obligatorio | Debe almacenar local y subir solo con red | PC-F-D.4: adaptador local de adjuntos |
| PWA / Service Workers / `/offline` | Instalación desde el navegador | Innecesarios en Tauri (inofensivos si quedan) | ADR-0002 (nota) |
| Instalación y actualización en Windows | PWA o instalador del envoltorio previo | Instalador nativo + updater | PC-F-F |
| Multi-territorio (IJ hoy, CL mañana) | Una sola base consolidada | Un perfil por territorio, bases aisladas | ADR-0003 |

## 7. Conclusiones y recomendación

1. **No reescribir.** La fidelidad exigida («mantén fielmente la lógica de
   negocio tal y como está») solo se garantiza ejecutando el mismo código del
   monorepo original: mismo servidor, mismas migraciones, misma sesión, mismo
   contrato de red. Cualquier reescritura (Rust, React Native, SQLite con
   esquema traducido) introduce deriva estructural o de negocio.
2. **El punto de apoyo ya existe.** La selección de adaptador por URL
   (`PrismaPg` TCP para todo lo que no sea `neon.tech`) significa que la suite
   ya fue probada contra PostgreSQL local; el escritorio solo tiene que
   ponerlo ahí de forma permanente y automática.
3. **La sincronización es un añadido, no un requisito.** Con la base local
   como fuente de verdad del territorio, el sync a Neon es opcional y por
   territorio (Isla de la Juventud hoy, `isla-juventud-db`; Cayo Largo mañana,
   sin cambios de código). El diseño fino por módulo (LWW para lo
   transaccional, diff-pull para catálogos, y el diferencial por diseñar para
   el módulo gestión) es la fase PC-F-E.
4. **Las adaptaciones permitidas son solo de pegamento** y viven en este
   repo: lanzadores de servicios, perfil territorial, adaptador local de
   adjuntos, empaquetado y actualización. Nada toca el monorepo original
   (ADR-0004).

---

*Bitácora de esta sesión: `docs/bitacora/2026-12-24-sesion-1-pc-f-0.md` ·
Continuidad: `docs/bitacora/ESTADO-ACTUAL.md`*
