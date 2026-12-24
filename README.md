# ConstrucHub Suite PC

**La suite de la construcción en Cuba, como aplicación de escritorio 100% offline para Windows.**

> Monorepo satélite de [`construchub-suite`](https://github.com/ReidelAlcantara/construchub-suite):
> el mismo shell y los mismos módulos de la PWA en producción — ConstrucHub
> (gestión de la inversión), PreconsNav (PRECONS III) y Control de Obra
> (certificaciones del inversionista) — empaquetados como app nativa que
> **funciona sin ninguna conexión a internet**, con persistencia 100% local y
> sincronización opcional contra la base de datos Neon del territorio.

## Por qué existe

Hoy la suite se instala en las PC como PWA y **depende del despliegue en
Vercel**: sin red no hay escrituras y el servidor en la nube es la fuente de
verdad. Este repo la convierte en app de escritorio real:

| Requisito | Cómo se cumple |
|---|---|
| 100% offline | El servidor Next.js de la suite corre **en local** (salida standalone) dentro de la app; ninguna función pide red |
| Persistencia 100% local | **PostgreSQL embebido** en el equipo, con las mismas migraciones y el mismo esquema de la producción |
| Lógica de negocio intacta | No se reescribe nada: el monorepo original se consume pineado por SHA ([ADR-0004](docs/adr/ADR-0004-fuente-unica-logica.md)) |
| Una base de datos por territorio | Perfil territorial: «Isla de la Juventud» hoy; «Cayo Largo del Sur» mañana, sin cambios de código ([ADR-0003](docs/adr/ADR-0003-datos-territoriales.md)) |
| Sync cuando haya red | Opcional y por territorio, contra su proyecto Neon (hoy `isla-juventud-db`) |

## Arquitectura (resumen)

```
┌──────────────────────── ConstrucHub Suite PC (Windows) ────────────────────────┐
│                                                                               │
│  ┌────────────── WebView2 (Tauri 2) ──────────────┐                           │
│  │  La suite tal cual: /ingresar /panel /gestion  │   cáscara nativa (ADR-0001)
│  │  /precons /obra — UI y lógica INTACTAS         │                           │
│  └──────────────────┬─────────────────────────────┘                           │
│                     │ http://127.0.0.1:<puerto dinámico>                      │
│  ┌──────────────────▼─────────────────────────────┐                           │
│  │  Servidor Next.js standalone (sidecar Node)    │  runtime local fiel       │
│  │  Mismas rutas API, misma sesión, mismo código  │  (ADR-0002)               │
│  └──────────────────┬─────────────────────────────┘                           │
│                     │ Prisma 7 · adaptador TCP (PrismaPg)                     │
│  ┌──────────────────▼─────────────────────────────┐  ┌─────────────────────┐  │
│  │  PostgreSQL embebido · datos en %APPDATA%      │  │  (opcional, con red)│  │
│  │  una base de datos por territorio:             │  │  Sync → Neon del     │  │
│  │  territorio_isla_juventud … territorio_cayo_largo  │  │  territorio (ADR-0003)
│  └────────────────────────────────────────────────┘  └─────────────────────┘  │
└───────────────────────────────────────────────────────────────────────────────┘
```

El detalle técnico completo está en los
[ADRs](docs/adr) y el avance en la [bitácora](docs/bitacora/ESTADO-ACTUAL.md).

## Estado del desarrollo

**Fase PC-F-0 y PC-F-A cerradas; PC-F-B (espique del runtime local) en
curso: PC-F-B.1 cerrada** — `scripts/vendor.mjs` materializa el clon del
monorepo original en el SHA exacto de `suite.pin.json` (idempotente,
verificado en local y en la CI, solo-lectura hacia el original) y el primer
overlay de build queda documentado (`overlays/`). El build standalone del
shell (PC-F-B.2), el PostgreSQL embebido (B.3), el sidecar Node (B.4) y el
humo offline (B.5) siguen según el
[Plan Maestro](docs/planificacion/Plan-Maestro.md). El puntero vivo de
«dónde continuar» está en
[`docs/bitacora/ESTADO-ACTUAL.md`](docs/bitacora/ESTADO-ACTUAL.md).

## Documentación

- [`docs/investigacion/`](docs/investigacion) — mapeo completo de la suite original
- [`docs/planificacion/`](docs/planificacion) — Plan Maestro de fases (secciones con criterio de aceptación)
- [`docs/adr/`](docs/adr) — decisiones de arquitectura
- [`docs/bitacora/`](docs/bitacora) — `ESTADO-ACTUAL.md` + bitácora por sesión
- [`CHANGELOG.md`](CHANGELOG.md) — historial de versiones (enlazado a la app)
- [`AGENTS.md`](AGENTS.md) — directrices de trabajo y continuidad

## Ramas

`main` (estable, protegida, solo PR) · `develop` (integración) ·
`fase/pc-f-X-N-*` (trabajo por sección) · `release/v*` · `hotfix/*`.
Ver [`AGENTS.md`](AGENTS.md) §3-8.

## Licencia

[MIT](LICENSE) © 2026 Reidel Alcántara Castellano.

---

*Orquestador: Reidel Alcántara Castellano · Agente de desarrollo: GLM (z.ai)*
