# Plan Maestro — ConstrucHub Suite PC

**Proyecto:** suite de escritorio 100% offline (Windows) de ConstrucHub ·
PreconsNav · Control de Obra
**Orquestador:** Reidel Alcántara Castellano · **Agente de desarrollo:** GLM (z.ai)
**Aprobado:** 2026-12-24 (junto con los ADR-0001…0004) · **Estado:** PC-F-0 y
PC-F-A cerradas; el puntero vivo vive en
[`docs/bitacora/ESTADO-ACTUAL.md`](../bitacora/ESTADO-ACTUAL.md)

> Este plan despliega el encargo del propietario en **ocho fases ejecutables**
> (PC-F-0 más PC-F-A a PC-F-G) y **31 secciones verificables**, cada una con
> identificador, esfuerzo, dependencias y criterio de aceptación. Sigue el
> mismo método del plan de fusión del monorepo original (`construchub-suite`,
> Fase 2): secciones como unidad mínima de trabajo, hitos como salida de fase,
> bitácora como fuente de verdad. Nada fuera del plan se ejecuta sin adenda
> aprobada por el orquestador.

---

## 1. Resumen ejecutivo

| Fase | Objetivo | Hito | Estado |
|---|---|---|---|
| **PC-F-0** | Investigación y planificación: mapeo del original, ADRs, este plan | **M0** | ✅ Cerrada |
| **PC-F-A** | Fundaciones del repo: directrices, docs, CI, ramas, licencia | **M1** | ✅ Cerrada |
| **PC-F-B** | Espique del runtime local: vendor por pin, standalone, PG embebido, sidecar, humo offline | **M2** | Pendiente |
| **PC-F-C** | Cáscara Tauri 2: ventana, orquestación de servicios, perfiles territoriales, estado y diagnóstico | **M3** | Pendiente |
| **PC-F-D** | Persistencia local: migraciones al primer arranque, semilla, respaldos, adjuntos locales | **M4** | Pendiente |
| **PC-F-E** | Sincronización territorial opcional con Neon (diseño fino por módulo + motor + UI) | **M5** | Pendiente |
| **PC-F-F** | Empaquetado y distribución: NSIS/MSI, updater, `release.yml` | **M6** | Pendiente |
| **PC-F-G** | Endurecimiento: e2e offline en CI, suite de pruebas, guía final, ventana de actualización del pin | **M7** | Pendiente |

**Estimación central: ~31 sesiones (rango 27–42)**, con un camino crítico que
pasa por PC-F-B → PC-F-C → PC-F-D → PC-F-E (PC-F-F sale de PC-F-C; PC-F-G
cierra). A 4–6 sesiones/semana, el escenario central es de **6–7 semanas**
(rango 5–10).

**Regla de producción:** el repo original (`ReidelAlcantara/construchub-suite`)
y su despliegue en Vercel **permanecen intactos durante todo el proyecto**:
este repo solo lo lee (ADR-0004). Ningún paso de este plan es destructivo:
todo se revierte por PR.

## 2. Convenciones del plan

| Convención | Definición |
|---|---|
| Sección (PC-F-X.N) | Unidad mínima de trabajo con criterio de aceptación verificable; una sesión ejecuta una sección completa o una parte documentada |
| Esfuerzo S | ≤ 1 sesión de trabajo del agente |
| Esfuerzo M | 1–2 sesiones |
| Esfuerzo L | 2–4 sesiones |
| Sesión | Jornada que termina con revisión del orquestador, bitácora y actualización de `ESTADO-ACTUAL.md` + `CHANGELOG.md` |
| Hito (M0–M7) | Criterio de salida de una fase; una fase no se cierra sin su hito verificado |
| Rama | Cada fase trabaja en `fase/pc-f-X-*` fusionando por PR a `develop`; `main` solo recibe `release/v*` y `hotfix/*` (AGENTS.md §3-8) |

## 3. Fase PC-F-0 — Investigación y planificación (M0) ✅

**Cerrada en la sesión 1 (2026-12-24).** Productos: informe de mapeo
(`docs/investigacion/2026-12-24-mapeo-suite-original.md`), ADR-0001…0004,
este plan, `suite.pin.json` (SHA `995a8e45…`). Criterio de aceptación
verificado: el informe cubre estructura, datos, sync, sesión, envoltorios
previos y brecha offline superficie por superficie; cada ADR deja constancia
de alternativas descartadas.

## 4. Fase PC-F-A — Fundaciones del repo (M1) ✅

**Cerrada en la sesión 1 (2026-12-24).**

| Sección | Trabajo | Esfuerzo | Criterio de aceptación |
|---|---|---|---|
| PC-F-A.1 | Estructura base: `AGENTS.md` (9 directrices del propietario + operativas + mecanismo §0), `README.md`, `CHANGELOG.md`, `LICENSE` MIT, `docs/` completa, `suite.pin.json` | S | CI de higiene verde; docs sin links rotos |
| PC-F-A.2 | Automatización: `ci.yml` (jobs `higiene` + `commits`), `dependabot.yml`, plantilla de PR | S | Primer run de CI verde en GitHub |
| PC-F-A.3 | Ramas y protección: `develop` desde `main`; `main` protegida (PR obligatorio, checks exigidos, sin force-push) | S | Protección activa verificada por API |

## 5. Fase PC-F-B — Espique del runtime local (M2)

**Objetivo:** demostrar el ADR-0002 de extremo a extremo **sin cáscara aún**:
la suite completa sirviéndose a sí misma desde `127.0.0.1` con la red cortada.
Entra el primer código ejecutable del repo (scripts de build/vendor).

| Sección | Trabajo | Esfuerzo | Depende de | Criterio de aceptación |
|---|---|---|---|---|
| PC-F-B.1 | `scripts/vendor.mjs`: materializa el clon del pin en `.vendor/` (idempotente, verifica SHA, jamás escribe en el original) + `overlays/` iniciales | M | — | Vendor reproducible en local y CI; el SHA concuerda con `suite.pin.json` byte a byte |
| PC-F-B.2 | Build standalone de `apps/plataforma` desde el vendor (overlay `output: 'standalone'` + env inyectadas); artefacto versionado con el SHA del pin | M | B.1 | `node .next/standalone/server.js` sirve el panel en `127.0.0.1` con PG efímero local |
| PC-F-B.3 | PostgreSQL embebido para Windows: elección de binarios portables (línea embedded-postgres), init del clúster en `%APPDATA%`, arranque/parada limpios sin servicios ni permisos elevados | L | — | PG local acepta conexiones TCP; medición de tamaño y arranque en frío documentada |
| PC-F-B.4 | Sidecar Node: `DATABASE_URL` local → rama `PrismaPg` ya existente del original; secretos de sesión generados al primer arranque y guardados en `%APPDATA%` (jamás en repo) | M | B.2, B.3 | La suite conecta a la base local; `/gestion/api/health` responde 200 |
| PC-F-B.5 | Humo offline end-to-end: ingresar → panel → `/gestion`, `/precons`, `/obra` con la red cortada | S | B.4 | Flujo completo offline; evidencia en bitácora con capturas/registro |

## 6. Fase PC-F-C — Cáscara Tauri 2 + perfiles territoriales (M3)

**Objetivo:** convertir el espique en aplicación: ventana nativa, orquestación
de procesos desde Rust y el modelo territorial de ADR-0003 en manos del
usuario.

| Sección | Trabajo | Esfuerzo | Depende de | Criterio de aceptación |
|---|---|---|---|---|
| PC-F-C.1 | Andamio `src-tauri/`: ventana (1440×900, mín 1024×700), CSP apretada a `127.0.0.1` + assets locales, iconos, `identifier` propio | M | B.5 | App nativa abre la suite local; `cargo fmt`/`clippy` verdes en CI |
| PC-F-C.2 | Orquestación Rust del runtime: secuencia PG → `migrate deploy` → servidor → webview; puertos dinámicos; apagado limpio al cerrar la ventana; guardas de salud con reintentos | L | C.1 | Ciclo de vida completo estable en 20 arranques consecutivos |
| PC-F-C.3 | Perfiles territoriales (ADR-0003): `perfiles.json`, asistente de primer uso, alta/activación de territorios, conmutación con reinicio de runtime; perfil «Isla de la Juventud» al día uno | M | C.2 | Alta de un segundo territorio de prueba sin cambios de código; conmutación documentada |
| PC-F-C.4 | Páginas de estado y diagnóstico: arranque, error de base, restauración de respaldo, puertos ocupados | M | C.2 | Cada fallo inyectado en pruebas muestra su página correcta |
| PC-F-C.5 | Vista «Novedades» enlazada al `CHANGELOG.md` (directriz 5, patrón `changelog.ts` del original) | S | C.1 | El CHANGELOG del repo se muestra dentro de la app |

## 7. Fase PC-F-D — Persistencia local (M4)

| Sección | Trabajo | Esfuerzo | Depende de | Criterio de aceptación |
|---|---|---|---|---|
| PC-F-D.1 | Primer arranque por perfil: creación de la base del territorio + `prisma migrate deploy` idempotente (dueño único de migraciones del original) | M | C.3 | Segundo arranque no re-aplica nada; bitácora con evidencia |
| PC-F-D.2 | Semilla inicial: **decisión del orquestador** — (a) arranque vacío o (b) carga inicial desde las bases de producción; si (b), procedimiento verificable con SHA-256 (patrón F-0.3 del original) | M | D.1 | La opción elegida ejecuta y se verifica con conteos |
| PC-F-D.3 | Respaldo/restauración por territorio: exportación a archivo con SHA-256 y restauración de prueba | M | D.1 | Respaldo → restaurar → contar, 5/5 exitoso en pruebas |
| PC-F-D.4 | Adaptador local de adjuntos: los adjuntos/fotos se guardan en `%APPDATA%/…/adjuntos` cuando no hay red; solo si el perfil lo pide y hay red se suben a Cloudinary; overlay documentado | L | C.3 | Con red cortada: alta de obra con foto funciona y el adjunto queda local |

## 8. Fase PC-F-E — Sincronización territorial con Neon (M5)

**Objetivo:** el sync opcional del ADR-0003: cada territorio, con su propio
Neon (`isla-juventud-db` ya existe; `cayo-largo-db` cuando toque), sin que la
app dependa de él para funcionar.

| Sección | Trabajo | Esfuerzo | Depende de | Criterio de aceptación |
|---|---|---|---|---|
| PC-F-E.1 | Documento de diseño fino por módulo: gestión (diferencial/LWW por definir — hoy no tiene motor), precons (diff-pull existente), controlobra (cola LWW existente); semántica de conflictos y tombstones | L | D.1 | Diseño aprobado por el orquestador antes de escribir el motor |
| PC-F-E.2 | Infra Neon del territorio: alta del proyecto `isla-juventud-db` (quedó pendiente en PC-F-0 — ver bitácora sesión 1; procedimiento ya entregado al propietario), esquemas y vistas puente equivalentes a las de producción; credenciales solo en la config local del usuario | M | E.1 | Esquema verificado contra el diseño; sin secretos en repo (job `secretos` verde) |
| PC-F-E.3 | Motor de sync local↔Neon: cola con reintentos, idempotencia, ventanas de corte, trazas auditable; se reutilizan los puertos de `@suite/sync` | L | E.1, E.2 | Prueba de ida y vuelta con dos réplicas y red simulada intermitente |
| PC-F-E.4 | UI de sync en la app: estado por territorio, cola visible, conflictos con decisión asistida (patrón de la suite: nunca pierde datos silenciosamente) | M | E.3 | Escenarios de conflicto resueltos con evidencia |
| PC-F-E.5 | Primera carga desde producción si el orquestador lo aprueba (vive junto a D.2) | S | E.2 | Conteos y SHA-256 coinciden |

## 9. Fase PC-F-F — Empaquetado y distribución (M6)

| Sección | Trabajo | Esfuerzo | Depende de | Criterio de aceptación |
|---|---|---|---|---|
| PC-F-F.1 | Instaladores NSIS (español) + MSI; bootstraper de WebView2; medición de peso del paquete | M | C.5 | Instalación limpia en un Windows 10 y un 11 vírgenes |
| PC-F-F.2 | Auto-actualización: claves del updater, `latest.json` publicado en GitHub Releases (patrón del envoltorio previo) | M | F.1 | Actualización de prueba de una versión a la siguiente |
| PC-F-F.3 | Firma de código: **decisión del orquestador** (certificado o distribución sin firma con aviso documentado) | S | F.1 | La decisión queda plasmada en la bitácora y el README |
| PC-F-F.4 | `release.yml`: etiquetas `v*` → build en `windows-latest`, artefactos + notas desde el CHANGELOG | M | F.1 | Primer release automático con instaladores adjuntos |

## 10. Fase PC-F-G — Endurecimiento y cierre (M7)

| Sección | Trabajo | Esfuerzo | Depende de | Criterio de aceptación |
|---|---|---|---|---|
| PC-F-G.1 | E2E offline en CI: runner Windows con la red deshabilitada ejecutando los flujos críticos (sesión, alta de obra, adjunto, sync rehusado con gracia) | M | F.4 | Run verde reproducible |
| PC-F-G.2 | Suite de pruebas del pegamento: scripts de build/vendor, orquestación Rust, perfiles y respaldos (la suite del original llega por el vendor) | M | C.4 | Cobertura declarada y verde en CI |
| PC-F-G.3 | Documentación final: guía de instalación, guía de usuario, FAQ de sync y territorios; README y CHANGELOG al día | S | F.4 | Docs completas, CI de higiene verde |
| PC-F-G.4 | Ventana de actualización del pin: procedimiento documentado y ensayado (diff de SHAs, CI completa, CHANGELOG) | S | G.2 | Ensayo de actualización con un SHA posterior real |

## 11. Riesgos y mitigaciones

| Riesgo | Prob. | Impacto | Mitigación |
|---|---|---|---|
| Binarios PG portables en Windows (peso/permisos) | Media | Alto | Espique PC-F-B.3 dedicado y temprano; medición publicada antes de seguir |
| Diseño del sync del módulo gestión (no tiene motor hoy) | Media | Alto | PC-F-E.1 es diseño puro aprobado por el orquestador antes de codificar; admite adenda |
| Peso del instalador (Node + PG + standalone) | Alta | Medio | Se mide en PC-F-B.3 y F.1; se publica; decisión informada del orquestador |
| Deriva del pin del original | Baja | Alto | ADR-0004: ventanas deliberadas, diff revisado, CI completa |
| Cloudinary obliga red para adjuntos | Media | Medio | PC-F-D.4: adaptador local primero, subida solo opcional |
| El original pasa a privado | Baja | Alto | ADR-0004: snapshot autorizable del punto pineado |
| WebView2 ausente (Windows viejos) | Baja | Medio | F.1: bootstraper del instalador; requisitos publicados |
| Secretos de sesión en el equipo del usuario | Media | Medio | Generados al primer arranque en `%APPDATA%`, permisos de usuario; jamás en repo (job `secretos`) |

## 12. Anexo — Cuadro de mando (31 secciones)

| Sección | Fase | Esfuerzo | Depende de | Estado |
|---|---|---|---|---|
| PC-F-0 | 0 | S | — | ✅ |
| PC-F-A.1 / A.2 / A.3 | A | S/S/S | 0 | ✅/✅/✅ |
| PC-F-B.1 | B | M | A | Pendiente |
| PC-F-B.2 | B | M | B.1 | Pendiente |
| PC-F-B.3 | B | L | — | Pendiente |
| PC-F-B.4 | B | M | B.2, B.3 | Pendiente |
| PC-F-B.5 | B | S | B.4 | Pendiente |
| PC-F-C.1 | C | M | B.5 | Pendiente |
| PC-F-C.2 | C | L | C.1 | Pendiente |
| PC-F-C.3 | C | M | C.2 | Pendiente |
| PC-F-C.4 | C | M | C.2 | Pendiente |
| PC-F-C.5 | C | S | C.1 | Pendiente |
| PC-F-D.1 | D | M | C.3 | Pendiente |
| PC-F-D.2 | D | M | D.1 | Pendiente (decisión orquestador) |
| PC-F-D.3 | D | M | D.1 | Pendiente |
| PC-F-D.4 | D | L | C.3 | Pendiente |
| PC-F-E.1 | E | L | D.1 | Pendiente |
| PC-F-E.2 | E | M | E.1 | Pendiente |
| PC-F-E.3 | E | L | E.1, E.2 | Pendiente |
| PC-F-E.4 | E | M | E.3 | Pendiente |
| PC-F-E.5 | E | S | E.2 | Pendiente |
| PC-F-F.1 | F | M | C.5 | Pendiente |
| PC-F-F.2 | F | M | F.1 | Pendiente |
| PC-F-F.3 | F | S | F.1 | Pendiente (decisión orquestador) |
| PC-F-F.4 | F | M | F.1 | Pendiente |
| PC-F-G.1 | G | M | F.4 | Pendiente |
| PC-F-G.2 | G | M | C.4 | Pendiente |
| PC-F-G.3 | G | S | F.4 | Pendiente |
| PC-F-G.4 | G | S | G.2 | Pendiente |

---

*El estado vivo de «dónde continuar» está en
[`docs/bitacora/ESTADO-ACTUAL.md`](../bitacora/ESTADO-ACTUAL.md). Cualquier
cambio de alcance a este plan requiere adenda aprobada por el orquestador
(AGENTS.md §3-1).*
