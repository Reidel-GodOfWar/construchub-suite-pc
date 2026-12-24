# Changelog

Todas las versiones notables de este proyecto se documentan aquí.
Formato basado en [Keep a Changelog](https://keepachangelog.com/es/1.1.0/);
el versionado sigue [SemVer](https://semver.org/lang/es/). Cada entrada se
refleja en la vista «Novedades» de la app (directriz 5 de AGENTS.md).

## [Sin publicar]

### Agregado
- **PC-F-B.1 (vendor por pin) cerrada:**
  - `scripts/vendor.mjs`: materializa en `.vendor/` (gitignored) el clon
    exacto del SHA de `suite.pin.json` — idempotente (si ya existe y el SHA
    coincide, no hace nada), con verificación carácter a carácter del SHA y
    de solo-lectura hacia el original (ADR-0004). Autenticación de red
    opcional por `GITHUB_TOKEN` en cabecera HTTP: jamás en la URL del clon
    ni en disco, y los mensajes de fallo se redactan (directriz 2).
  - Job `vendor` en la CI: reproduce el vendor en cada push y verifica el
    SHA contra `suite.pin.json`; la segunda corrida del job demuestra la
    idempotencia (no re-clona nada).
  - `overlays/` con el índice de reglas de pegamento (ADR-0004 §3) y el
    primer overlay documentado: `plataforma-standalone` (añade
    `output: 'standalone'` al `next.config.ts` del vendor durante el build;
    lo aplicará PC-F-B.2 con reversión, dejando el pin prístino).
  - `package.json` de los scripts de pegamento (sin dependencias externas a
    propósito, como `higiene.mjs`) y ecosistema npm de dependabot restaurado
    (recordatorio de PC-F-A: se activa cuando existe el manifiesto).

### Planificado (siguientes hitos del Plan Maestro)
- PC-F-B: espique del runtime local (vendor pineado, build standalone,
  PostgreSQL embebido, sidecar Node, humo offline end-to-end).
- PC-F-C: cáscara Tauri 2, orquestación de servicios, perfiles territoriales.
- PC-F-D: persistencia local (migraciones al primer arranque, respaldos,
  adaptador local de adjuntos).
- PC-F-E: sincronización territorial opcional con Neon.
- PC-F-F: instaladores NSIS/MSI + auto-actualización + `release.yml`.

## [0.1.0] — 2026-12-24

### Corregido
- Dependabot limitado a ecosistemas con manifiestos reales (solo
  `github-actions`): con npm/cargo declarados sin `package.json`/`Cargo.toml`
  registraba runs fallidos cada semana. Se restauran cuando sus fases creen
  los manifiestos (npm en PC-F-B.1, cargo en PC-F-C.1).

### Cambiado
- Acciones de CI actualizadas a sus mayores vigentes (PR #1: setup-node
  4→7; PR #2: checkout 4→7), propuestas por dependabot y validadas por sus
  propios runs verdes.

### Agregado
- **Fase PC-F-0 (investigación y planificación) cerrada:**
  - Informe de mapeo completo de la suite original
    (`docs/investigacion/2026-12-24-mapeo-suite-original.md`): arquitectura,
    módulos montados, capa de datos (Prisma 7 + Neon), motores de sincronización
    (`@suite/sync`: diff-pull y cola LWW), autenticación Better Auth, envoltorios
    Tauri previos y la brecha que impide hoy el 100% offline.
  - Plan Maestro de fases PC-F-0…PC-F-G con secciones, esfuerzos, dependencias,
    criterios de aceptación e hitos M0…M7 (`docs/planificacion/Plan-Maestro.md`).
  - ADR-0001 (Tauri 2), ADR-0002 (runtime local fiel: Next.js standalone +
    PostgreSQL embebido), ADR-0003 (datos territoriales) y ADR-0004 (fuente
    única de la lógica, pin por SHA) en `docs/adr/`.
- **Fase PC-F-A (fundaciones) cerrada:**
  - Repo público con licencia MIT bajo `Reidel-GodOfWar/construchub-suite-pc`.
  - `AGENTS.md` con las 9 directrices del propietario, las operativas del
    agente y el mecanismo de continuidad sin pérdida de hilo (§0 +
    `ESTADO-ACTUAL.md`).
  - CI de higiene (`ci.yml`): validación de documentación, estructura,
    escaneo de secretos y lint de commits; dependabot y plantilla de PR.
  - Modelo de ramas `main`/`develop`/`fase/*` con `main` protegida.
  - `suite.pin.json`: pin del monorepo original consumido
    (`995a8e45…` de `ReidelAlcantara/construchub-suite`).
  - Bitácora de la sesión 1 y `ESTADO-ACTUAL.md` apuntando a PC-F-B.1.

[0.1.0]: https://github.com/Reidel-GodOfWar/construchub-suite-pc/releases/tag/v0.1.0
