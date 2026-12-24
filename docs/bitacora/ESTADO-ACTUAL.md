# ESTADO ACTUAL — dónde continuar

> Puntero vivo del proyecto (AGENTS.md §0). Se actualiza al cierre de CADA
> sesión. Si perdiste el contexto: lee `AGENTS.md`, este archivo, la bitácora
> de la última sesión y la sección indicada del Plan Maestro. Después
> continúa exactamente donde dice «PRÓXIMA SECCIÓN».

**Última actualización:** 2026-12-24 (sesión 1) · **Bitácora vigente:**
[`2026-12-24-sesion-1-pc-f-0.md`](2026-12-24-sesion-1-pc-f-0.md)

## Dónde estamos

- **Fase PC-F-0 (investigación y planificación): CERRADA** — M0 verificado.
- **Fase PC-F-A (fundaciones del repo): CERRADA** — M1 verificado:
  estructura, directrices, CI de higiene, dependabot, ramas y protección.
- Repo público con licencia MIT: `Reidel-GodOfWar/construchub-suite-pc`.
- Pin del original: `995a8e45…` (2026-12-20) en `suite.pin.json`.

## ▶ PRÓXIMA SECCIÓN: PC-F-B.1 — Vendor por pin

**Qué hay que hacer** (criterio completo en el
[Plan Maestro §5](../planificacion/Plan-Maestro.md#5-fase-pc-f-b--espique-del-runtime-local-m2)):

1. Crear la rama `fase/pc-f-b-1-vendor-pin` desde `develop`.
2. Escribir `scripts/vendor.mjs`: materializa en `.vendor/` (gitignored) el
   clon exacto del SHA de `suite.pin.json`; idempotente (si ya existe y el
   SHA coincide, no hace nada); verifica el SHA del clon; **jamás escribe en
   el original** (clon de solo-lectura).
3. Crear `overlays/` con el primer overlay documentado (build standalone de
   `apps/plataforma`, para PC-F-B.2).
4. Sumar a la CI un job `vendor` que corra el script y verifique el SHA.
5. Cerrar: PR a `develop`, bitácora de sesión, `ESTADO-ACTUAL` apuntando a
   PC-F-B.2 y entrada en el `CHANGELOG`.

**Orden natural después:** B.2 (build standalone) → B.3 (PG embebido) →
B.4 (sidecar) → B.5 (humo offline) — B.3 no depende de B.1/B.2 y puede
avanzar en paralelo si hay otra sesión disponible.

**Recordatorio de automatización:** al crear los manifiestos, restaurar los
ecosistemas de dependabot (npm en PC-F-B.1 con `package.json`, cargo en
PC-F-C.1 con `src-tauri/Cargo.toml`); ver el comentario de
`.github/dependabot.yml`.

## Pendientes del orquestador (no bloquean PC-F-B)

| Pendiente | Sección donde se decide | Estado |
|---|---|---|
| Semilla inicial: arranque vacío vs carga desde producción | PC-F-D.2 | Abierto |
| Firma de código del instalador | PC-F-F.3 | Abierto |
| Confirmar la cuenta titular del repo (`Reidel-GodOfWar`) como dueño definitiva | PC-F-A.3 | Abierto |
| Alta del proyecto Neon `isla-juventud-db`: el entorno del agente no resuelve `api.neon.tech` (DNS bloqueado, sin evasión). Procedimiento exacto entregado al propietario en `download/Procedimiento-Neon-Isla-de-la-Juventud.md`; también puede darlo de alta el agente en PC-F-E.2 si para entonces hay acceso | PC-F-E.2 | Abierto |
| Conectar el endpoint del proyecto Neon (una vez creado) en la app por la UI de perfiles — la credencial la introduce el usuario; jamás al repo | PC-F-C.3 / PC-F-E.2 | Abierto |

## Recordatorios de método (AGENTS.md)

- Commits: Conventional Commits **en español** + `--author="Reidel Alcántara
  Castellano <reidelalcantarac@gmail.com>"` + `Co-authored-by: ZCode <zcode@z.ai>`.
- Directriz 2: ningún secreto en el repo (el job `secretos` de la CI lo caza).
- El original se consulta, no se modifica (ADR-0004).
