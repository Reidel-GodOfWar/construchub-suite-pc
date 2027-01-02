# AGENTS.md — Directrices de desarrollo · ConstrucHub Suite PC

> **Suite de escritorio 100% offline para Windows** — envoltorio Tauri 2 de la suite
> ConstrucHub · PreconsNav · Control de Obra, con runtime local fiel (PostgreSQL
> embebido + Next.js standalone) y sincronización territorial opcional a Neon.
>
> Repo: `Reidel-GodOfWar/construchub-suite-pc` (público, MIT) ·
> Propietario: **Reidel Alcántara Castellano** ·
> Fuente de la lógica de negocio (intocable, solo-lectura):
> [`ReidelAlcantara/construchub-suite`](https://github.com/ReidelAlcantara/construchub-suite)

---

## ▶ 0. PARA CONTINUAR SIN PERDER EL HILO (leer primero)

Este documento es el **punto de entrada obligatorio** de cualquier agente o
desarrollador que retome el trabajo. Al perder el contexto, seguir
**exactamente** esta secuencia:

1. Leer este `AGENTS.md` completo (directrices + estructura + fases).
2. Abrir [`docs/bitacora/ESTADO-ACTUAL.md`](docs/bitacora/ESTADO-ACTUAL.md):
   dice **en qué sección se está, qué quedó pendiente y cuál es la siguiente**.
3. Leer la bitácora de la última sesión (`docs/bitacora/`) y la sección vigente
   del [`docs/planificacion/Plan-Maestro.md`](docs/planificacion/Plan-Maestro.md).
4. Continuar **en la rama de la fase indicada**, sin saltarse secciones ni
   criterios de aceptación, y cerrar la sesión actualizando
   `ESTADO-ACTUAL.md` + bitácora + `CHANGELOG.md`.

**Regla de oro:** nada se ejecuta fuera del plan sin una adenda aprobada por el
orquestador. El plan manda; la bitácora es la fuente de verdad del avance.

---

## 1. Qué es este repositorio

El **envoltorio de escritorio** de la suite de aplicaciones para el sector de la
construcción en Cuba: la misma suite que hoy vive como PWA en Vercel
(`construchub-suite`), empaquetada como **aplicación nativa de Windows 100%
offline** con persistencia 100% local.

Decisiones técnicas de fondo (documentadas como ADR, ver §5):

- **Tauri 2** como cáscara nativa (ADR-0001) — no React Native: la UI existente
  se reutiliza tal cual, la lógica de negocio no se reescribe.
- **Runtime local fiel** (ADR-0002): el mismo servidor Next.js (salida
  standalone) corre en local contra un **PostgreSQL embebido**; jamás se
  bifurca la lógica de negocio.
- **Datos territoriales** (ADR-0003): una base de datos local por territorio
  (hoy «Isla de la Juventud»; mañana «Cayo Largo del Sur» sin cambios de
  código) con sincronización opcional, solo cuando hay red, contra el proyecto
  Neon de ese territorio.
- **Fuente única de la lógica** (ADR-0004): el monorepo original se consume
  pineado por SHA (`suite.pin.json`); este repo solo contiene la capa de
  pegamento (lanzadores, orquestación, adaptadores, empaquetado).

## 2. Estructura

```
construchub-suite-pc/
├── AGENTS.md                 # este documento — directrices y continuidad
├── README.md                 # presentación y estado (siempre actualizado)
├── CHANGELOG.md              # historial de versiones (siempre actualizado)
├── LICENSE                   # MIT
├── suite.pin.json            # SHA del monorepo original que consume esta versión
├── sidecar/                  # runtime Node del escritorio (PC-F-B.4): arranca el
│                             # artefacto standalone con base local, secretos de
│                             # sesión del usuario, guarda de salud (API + CLI)
│                             # y almacén local de adjuntos por territorio
│                             # (D.4: CONSTRUHUB_ADJUNTOS_DIR); `semilla.mjs`
│                             # (D.2) genera las credenciales del administrador
│                             # inicial (arranque vacío)
├── src-tauri/                # cáscara Tauri 2 (andamio de PC-F-C.1)
│   ├── orquestacion/         # motor del runtime (PC-F-C.2): crate Rust con
│   │                         # UNA dependencia externa (rustls — ADR-0005)
│   │                         # con la secuencia PG → base del territorio →
│   │                         # semilla → esquema sync (E.3) → sidecar →
│   │                         # SIDECAR_LISTO, el apagado limpio por EOF de
│   │                         # stdin y los módulos `perfiles` (C.3,
│   │                         # perfiles.json — ADR-0003; v2 desde E.2:
│   │                         # identidad de equipo de la instalación y
│   │                         # adjuntos en la nube por perfil),
│   │                         # `diagnostico` (C.4, mapeo «fallo → página»),
│   │                         # `novedades` (C.5, CHANGELOG incrustado por
│   │                         # include_str!), `migraciones` (D.1: la base del
│   │                         # territorio nace si falta y las migraciones del
│   │                         # pin se aplican SOLO si falta alguna),
│   │                         # `semilla` (D.2: siembra el administrador
│   │                         # inicial si la base está vacía), `respaldo`
│   │                         # (D.3: volcado a archivo con SHA-256 y
│   │                         # restauración verificada en transacción,
│   │                         # sin captura de sync), `sync` (E.3: el motor
│   │                         # de sincronización territorial — los tres
│   │                         # canales del diseño + adjuntos, LWW con
│   │                         # archivo de conflictos) y `catalogo_esquema`
│   │                         # (E.5: el DDL del catálogo precons que las
│   │                         # migraciones del pin no traen — fuente única
│   │                         # con la primera carga del operador) — por el
│   │                         # `protocolo_pg` (cliente mínimo de PG con COPY
│   │                         # y TLS/SASL al extremo remoto), los
│   │                         # algoritmos congelados A MANO (`sha256`,
│   │                         # `sha1`, `scram` — FIPS/RFC con vectores
│   │                         # publicados) y la criptografía viva en
│   │                         # `rustls`/`tls`/`http`. `sync_esquema` (E.2:
│   │                         # el esquema sync territorial de ADR-0005 — el
│   │                         # SQL con sus 35 disparadores es fuente única
│   │                         # con el bootstrap de Neon)
│   ├── src/comandos.rs      # comandos IPC de las páginas locales (C.3–D.3):
│   │                         # perfiles, conmutación del runtime, diagnóstico,
│   │                         # novedades, credenciales iniciales, respaldo
│   │                         # (D.3) y sincronización (E.4: estado, cola,
│   │                         # conflictos con decisión asistida), con guarda
│   │                         # de origen local
│   └── paginas/              # arranque, asistente, territorios, estados de
│                             # fallo (C.4), novedades (C.5), credenciales
│                             # iniciales (D.2), respaldo (D.3) y
│                             # sincronización (E.4) — CSP 'self'
├── scripts/                  # scripts de build/CI: vendor del pin (B.1),
│                             # build standalone (B.2), PG embebido — pin en
│                             # scripts/pg.pin.json + materialización y
│                             # gobierno del clúster (B.3) —, humos (B.2/B.5),
│                             # bootstrap del territorio Neon (E.2), primera
│                             # carga del catálogo precons (E.5), staging
│                             # del paquete + prueba de instalación (F.1)
│                             # e higiene de la CI
├── overlays/                 # pegamento de build sobre el vendor (ADR-0004 §3):
│                             # `plataforma-standalone` (B.2: salida standalone)
│                             # y `adjuntos-locales` (D.4: el almacén local de
│                             # adjuntos del escritorio — despachador local/nube,
│                             # extremo de subida/servicio y sondeo del cliente)
├── docs/
│   ├── README.md             # índice de la documentación
│   ├── investigacion/        # informes de análisis (mapeo del original, espikes)
│   ├── planificacion/        # Plan Maestro de fases + adendas
│   ├── adr/                  # decisiones de arquitectura (inmutables una vez aprobadas)
│   └── bitacora/             # ESTADO-ACTUAL.md + una bitácora por sesión
└── .github/                  # workflows de CI/CD, dependabot, plantilla de PR
```

## 3. Directrices del propietario (obligatorias, en orden)

Estas directrices las fija el propietario del repo y **ninguna se negocia**:

1. **Comentarios en español, bien explícitos.** Todo comentario del código
   explica QUÉ hace, POR QUÉ lo hace y con qué convención de la suite se
   alinea. Nada de comentarios mudos (`// incrementa i`) ni de traducciones
   literales del inglés.
2. **La autoría de los tokens es del propietario del repo.** Ningún token,
   clave, connection string o secreto vive en el repositorio, en los logs, en
   la bitácora ni en ningún entregable. Los secretos del CI son *secrets* de
   GitHub; los del runtime, configuración local del usuario (`%APPDATA%`).
   Quien necesite un valor, se lo pide al propietario por canal privado.
3. **Cuantas pruebas y workflows sean necesarios.** La automatización no es
   opcional: CI obligatoria verde para fusionar (higiene de docs, secretos,
   estructura, commits; y desde PC-F-B, lint/typecheck/test/build de TS y
   Rust), CD con `release.yml` que produce instaladores de Windows y los
   publica en GitHub Releases. Cada fase agrega los jobs que su alcance pida.
4. **Documentación viva en `docs/`.** Cada avance se documenta el mismo día:
   la carpeta `docs/` se mantiene al día con el desarrollo (informes de
   investigación, ADRs, plan, bitácora por sesión).
5. **`README.md` y `CHANGELOG.md` siempre actualizados.** Cada cambio entra al
   `CHANGELOG.md` (formato Keep-a-Changelog, SemVer) y **se enlaza desde la
   app**: la vista «Novedades» de la suite lee este CHANGELOG (patrón
   `changelog.ts` del módulo Control de Obra).
6. **Todo el proceso de desarrollo documentado desde el inicio.** Formato
   elegido: **una bitácora por sesión** (`docs/bitacora/YYYY-MM-DD-sesion-N-*.md`)
   con qué / por qué / evidencia / desviación, más `ESTADO-ACTUAL.md` como
   puntero vivo. Las decisiones de fondo quedan como ADR numerados.
7. **Desarrollo organizado por fases.** El plan maestro
   (`docs/planificacion/Plan-Maestro.md`) define fases `PC-F-*` con secciones
   `PC-F-X.N`, esfuerzo (S/M/L), dependencias y **criterio de aceptación
   verificable**. Una fase no se cierra sin su hito (M0…M7) verificado.
8. **Todas las ramas necesarias.** Modelo: `main` (estable, protegida, solo
   PR), `develop` (integración), `fase/pc-f-X-N-descripcion` (trabajo por
   sección), `release/v*` (estabilización), `hotfix/*` (urgencias desde
   `main`). Nunca se empuja directo a `main`.
9. **Continuidad sin pérdida de hilo.** Al perder contexto: leer §0 arriba y
   `docs/bitacora/ESTADO-ACTUAL.md`; continuar exactamente donde indica.

## 4. Directivas operativas del agente (complementarias)

1. **El repo original es intocable.** `ReidelAlcantara/construchub-suite` se
   consulta en modo solo-lectura y se consume pineado por SHA; jamás se le
   empuja nada, jamás se bifurca su lógica. La producción web (Vercel) sigue
   viva durante todo el desarrollo de este repo.
2. **La lógica de negocio no se reescribe.** Si un cambio parece exigir
   tocar la lógica del original, primero se plantea como adenda al
   orquestador; por defecto se resuelve en la capa de pegamento de este repo.
3. **Commits.** Conventional Commits **en español** (`feat:`, `fix:`, `docs:`,
   `test:`, `chore:`, `refactor:`, `build:`, `ci:`), con autoría del
   propietario y coautoría del agente:
   ```bash
   git commit --author="Reidel Alcántara Castellano <reidelalcantarac@gmail.com>" \
     -m "feat: descripción" \
     -m "Co-authored-by: ZCode <zcode@z.ai>"
   ```
4. **Español de Cuba** en todo lo visible al usuario, en la documentación y en
   los comentarios. La normativa cubana del dominio (PRECONS III, Res.
   173/2025, Res. 148/2023, Decreto 327/2014, Res. 742/2000) no se toca sin
   el orquestador: es normativa, no preferencia.
5. **Secretos.** Ver directriz 2. Los patrones sospechosos (`ghp_`, `napi_`,
   `vcp_`, `postgres://`, `-----BEGIN`) los busca el job `secretos` de la CI
   en cada push.
6. **Versionado.** SemVer para el repo (` vX.Y.Z`); el `CHANGELOG.md` se
   actualiza en el mismo commit del cambio; las etiquetas `v*` en `main`
   disparan el empaquetado (PC-F-F).
7. **Calidad.** CI verde obligatoria para fusionar cualquier PR. TypeScript
   estricto y `clippy`/`rustfmt` desde que exista código TS/Rust (PC-F-B).

## 5. Decisiones de arquitectura (ADR)

| ADR | Decisión | Estado |
|---|---|---|
| [ADR-0001](docs/adr/ADR-0001-stack-tauri.md) | Tauri 2 como cáscara nativa (frente a React Native/Electron) | Aprobada |
| [ADR-0002](docs/adr/ADR-0002-runtime-local-fiel.md) | Runtime local fiel: Next.js standalone + PostgreSQL embebido | Aprobada |
| [ADR-0003](docs/adr/ADR-0003-datos-territoriales.md) | Una base local por territorio; sync opcional a su Neon | Aprobada |
| [ADR-0004](docs/adr/ADR-0004-fuente-unica-logica.md) | Consumo del monorepo original pineado por SHA | Aprobada |
| [ADR-0005](docs/adr/ADR-0005-motor-sync-territorial.md) | Motor de sync territorial en la orquestación Rust, con los contratos de `@suite/sync` (dual-primaria LWW; rustls como única dependencia nueva) | Aprobada |

## 6. Fases e hitos (resumen)

`PC-F-0` investigación y plan (M0) → `PC-F-A` fundaciones del repo (M1) →
`PC-F-B` espique del runtime local (M2) → `PC-F-C` cáscara Tauri + perfiles
territoriales (M3) → `PC-F-D` persistencia y datos locales (M4) → `PC-F-E`
sincronización territorial con Neon (M5) → `PC-F-F` empaquetado y
distribución (M6) → `PC-F-G` endurecimiento y guía final (M7).

El cuadro de mando completo, con secciones, esfuerzos y criterios de
aceptación, vive en [`docs/planificacion/Plan-Maestro.md`](docs/planificacion/Plan-Maestro.md).

## 7. Plataformas

- **GitHub** (`Reidel-GodOfWar/construchub-suite-pc`): código, CI/CD,
  Releases con instaladores de Windows.
- **Neon**: un proyecto por territorio para la sincronización opcional cuando
  haya red. Hoy: `isla-juventud-db` («Isla de la Juventud DB», ya en el
  linaje del pin desde E.2 — migraciones + esquema sync + identidad, y el
  motor de E.3 corre contra él por rustls + SCRAM). Mañana, sin cambios de
  código: `cayo-largo-db` («Cayo Largo del Sur DB»).
- **Vercel**: la producción web de la suite original **no se toca**; este repo
  no despliega en Vercel (la app es offline). El token de Vercel queda
  reservado al propietario para infraestructura futura (landing/docs), nunca
  para el funcionamiento de la app de escritorio.
