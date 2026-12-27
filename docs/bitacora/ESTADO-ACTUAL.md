# ESTADO ACTUAL — dónde continuar

> Puntero vivo del proyecto (AGENTS.md §0). Se actualiza al cierre de CADA
> sesión. Si perdiste el contexto: lee `AGENTS.md`, este archivo, la bitácora
> de la última sesión y la sección indicada del Plan Maestro. Después
> continúa exactamente donde dice «PRÓXIMA SECCIÓN».

**Última actualización:** 2026-12-27 (sesión 10) · **Bitácora vigente:**
[`2026-12-27-sesion-10-pc-f-c-5.md`](2026-12-27-sesion-10-pc-f-c-5.md)

## Dónde estamos

- **Fase PC-F-0 (investigación y planificación): CERRADA** — M0 verificado.
- **Fase PC-F-A (fundaciones del repo): CERRADA** — M1 verificado.
- **Fase PC-F-B (espique del runtime local): EN CURSO** — B.1, B.2, B.4 y
  B.5 cerradas; **solo falta B.3** (PostgreSQL embebido para Windows,
  sección L independiente que corre en paralelo) para el hito M2 — con la
  elección de binarios y la medición de tamaño YA publicadas (informe del
  espique de la sesión 10).
- **Fase PC-F-C (cáscara Tauri 2): CERRADA** — C.1–C.5 · **M3 verificado:**
  - C.5: **la vista «Novedades» ya enlaza el CHANGELOG desde la app**
    (directriz 5) — el MENÚ nativo «Novedades…» (junto a «Territorios…»)
    abre la página local `paginas/novedades/` que pinta el historial del
    repo sección a sección (Keep-a-Changelog, la más reciente primero —
    patrón `changelog.ts` del módulo Control de Obra del original, como
    referencia de forma). **El CHANGELOG llega al binario incrustado por
    `include_str!`** (la decisión de empaquetado de la sección, documentada
    en `orquestacion/src/novedades.rs`): una sola fuente de la verdad, sin
    leer disco a tiempo de ejecución. El comando IPC `novedades_leer`
    lleva la guarda de origen local de C.3; **criterio verificado: el
    CHANGELOG del repo se muestra dentro de la app** (prueba
    `tests/novedades.rs` N1–N5 — la cadena binario→motor→comando→página→
    menú, 5/5 en local y en el job `rust` de la CI).
- Repo público con licencia MIT: `Reidel-GodOfWar/construchub-suite-pc`.
- Pin sin cambios: `995a8e45…` de `suite.pin.json`.

## ▶ PRÓXIMA SECCIÓN: PC-F-D.1 — Primer arranque por perfil con migraciones idempotentes

**Qué hay que hacer** (criterio completo en el
[Plan Maestro §7](../planificacion/Plan-Maestro.md#7-fase-pc-f-d--persistencia-local-m4)):

1. Crear la rama `fase/pc-f-d-1-migraciones` desde `develop`.
2. La creación de la base del territorio + `prisma migrate deploy`
   IDEMPOTENTE por perfil (el original sigue siendo el dueño único de las
   migraciones — hoy la orquestación de C.2 ya corre `migrate deploy` en
   cada arranque: D.1 convierte esa corrida en la del PRIMER arranque por
   perfil y la hace no-repetida en los siguientes).
3. Criterio de aceptación: **el segundo arranque no re-aplica nada**;
   bitácora con evidencia.
4. Ojo (decisión de PC-F-D.2, NO prejuzgarla aquí): la semilla inicial
   (arranque vacío vs carga desde producción) es decisión del
   orquestador — el humo de B.5 usa el seed e2e del original como
   FIXTURE de prueba, nada más.
5. Cerrar: PR a `develop`, bitácora de sesión, `ESTADO-ACTUAL` apuntando
   a PC-F-D.2 (o a B.3 si el orquestador prioriza el cierre de M2) y
   entrada en el `CHANGELOG`.

**Nota de dependencia:** la URL de la base por perfil ya existe (C.3,
`perfiles.json`); el clúster embebido de B.3 entrará por la misma puerta
de la guarda de PG del motor cuando aterrice — D.1 no lo espera.

## Pendientes del orquestador (no bloquean PC-F-D)

| Pendiente | Sección donde se decide | Estado |
|---|---|---|
| Semilla inicial: arranque vacío vs carga desde producción (el humo de B.5 usa el seed e2e del original como fixture de prueba — NO prejuzga la decisión) | PC-F-D.2 | Abierto |
| Firma de código del instalador | PC-F-F.3 | Abierto |
| Confirmar la cuenta titular del repo (`Reidel-GodOfWar`) como dueña definitiva | PC-F-A.3 | Abierto |
| Infra Neon del territorio `isla-juventud-db`: la alta ya existe y el endpoint Postgres es alcanzable desde el entorno del agente (sesión 2); la API `api.neon.tech` sigue sin resolver DNS desde ese entorno. Quedan por PC-F-E.2: esquemas y vistas puente equivalentes a producción. La UI de perfiles ya guarda el endpoint Neon por perfil (perfiles.json, solo configuración local del usuario — directriz 2) | PC-F-E.2 | Alta resuelta; esquema pendiente |
| Conectar el endpoint del proyecto Neon en la app por la UI de perfiles — la credencial la introduce el usuario; jamás al repo | PC-F-C.3 / PC-F-E.2 | Resuelto en su mitad local (C.3) |
| B.3 (PostgreSQL embebido para Windows): **elección de binarios y medición de tamaño PUBLICADAS** (informe `docs/investigacion/2026-12-27-b3-espique-binarios-pg-embebidos.md` — línea zonky embedded-postgres por Maven Central, 17.12.0, URL + SHA-256; 22,8 MiB de descarga → 100,3 MiB en disco). Falta: el clúster en `%APPDATA%`, arranque/parada sin servicios, la corrida en `windows-latest` con el arranque en frío medido y la integración con la guarda de PG del motor (misma puerta) — el hito M2 no cierra hasta que aterrice; mientras tanto la página «fallo-base» (C.4) es la guía del usuario cuya base no responde | PC-F-B.3 | Espique hecho; sección abierta |

## Recordatorios de método (AGENTS.md)

- Commits: Conventional Commits **en español** + `--author="Reidel Alcántara
  Castellano <reidelalcantarac@gmail.com>"` + `Co-authored-by: ZCode <zcode@z.ai>`.
- Directriz 2: ningún secreto en el repo (el job `secretos` de la CI lo caza
  — hasta las URLs de prueba con clave se ensamblan por partes en el fuente).
- El original se consulta, no se modifica (ADR-0004).
