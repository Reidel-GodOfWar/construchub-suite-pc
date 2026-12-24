# ESTADO ACTUAL — dónde continuar

> Puntero vivo del proyecto (AGENTS.md §0). Se actualiza al cierre de CADA
> sesión. Si perdiste el contexto: lee `AGENTS.md`, este archivo, la bitácora
> de la última sesión y la sección indicada del Plan Maestro. Después
> continúa exactamente donde dice «PRÓXIMA SECCIÓN».

**Última actualización:** 2026-12-25 (sesión 7) · **Bitácora vigente:**
[`2026-12-25-sesion-7-pc-f-c-2.md`](2026-12-25-sesion-7-pc-f-c-2.md)

## Dónde estamos

- **Fase PC-F-0 (investigación y planificación): CERRADA** — M0 verificado.
- **Fase PC-F-A (fundaciones del repo): CERRADA** — M1 verificado.
- **Fase PC-F-B (espique del runtime local): EN CURSO** — B.1, B.2, B.4 y
  B.5 cerradas; **solo falta B.3** (PostgreSQL embebido para Windows,
  sección L independiente que corre en paralelo) para el hito M2.
- **Fase PC-F-C (cáscara Tauri 2): EN CURSO** — C.1 y C.2 cerradas:
  - C.1: cáscara andamiada (ADR-0001): ventana 1440×900, CSP apretada,
    identifier propio, página de arranque, iconos, CI de Rust (ubuntu +
    windows-latest).
  - C.2: **la orquestación del runtime vive en Rust** — el motor
    `src-tauri/orquestacion/` (crate std puro, cero dependencias) ejecuta
    la secuencia PostgreSQL → `migrate deploy` (vendor, idempotente) →
    sidecar → línea `SIDECAR_LISTO <url>`; la cáscara navega la WebView a
    esa URL y al cerrar la ventana apaga limpio (cierre de stdin → código
    0; kill solo como último recurso). El contrato del sidecar se extendió
    con el apagado por EOF de stdin (la señal para Windows, donde no hay
    señales POSIX, y la red de seguridad contra padres muertos). **Criterio
    verificado: ciclo de vida completo estable en 20 arranques consecutivos
    (20/20, 34,1 s — bitácora sesión 7), reproducido por la CI** (job
    `build`: prueba de ciclo de vida contra el artefacto real; job `rust`:
    prueba de contrato contra el sidecar real + artefacto falso).
  - Puertas interinas documentadas en el pegamento: `CONSTRUHUB_RAIZ`
    (raíz del repo) y `CONSTRUHUB_PG_URL` (base local por TCP) — las
    sustituyen C.3 (perfiles) y B.3 (clúster embebido).
- Repo público con licencia MIT: `Reidel-GodOfWar/construchub-suite-pc`.
- Pin sin cambios: `995a8e45…` de `suite.pin.json`.

## ▶ PRÓXIMA SECCIÓN: PC-F-C.3 — Perfiles territoriales (ADR-0003)

**Qué hay que hacer** (criterio completo en el
[Plan Maestro §6](../planificacion/Plan-Maestro.md#6-fase-pc-f-c--cáscara-tauri-2--perfiles-territoriales-m3)):

1. Crear la rama `fase/pc-f-c-3-perfiles-territoriales` desde `develop`.
2. `perfiles.json` junto a `secretos.json` en el directorio de configuración
   del usuario (`configuracion.mjs` del sidecar ya crea el directorio con
   permisos 0700): alta/activación de territorios con su nombre y su URL de
   base local — sustituye la puerta interina `CONSTRUHUB_PG_URL` de la
   cáscara (el orquestador de C.2 ya recibe la URL por configuración).
3. Asistente de primer uso y conmutación de territorio con reinicio del
   runtime (parar el Manejable actual → arrancar con la URL del perfil
   activo — el motor de C.2 ya expone `detener()`/`arrancar()`); perfil
   «Isla de la Juventud» al día uno.
4. Criterio de aceptación: **alta de un segundo territorio de prueba sin
   cambios de código** (p. ej. «Cayo Largo del Sur») y conmutación
   documentada en la bitácora.
5. Cerrar: PR a `develop`, bitácora de sesión, `ESTADO-ACTUAL` apuntando a
   PC-F-C.4 (páginas de estado y diagnóstico — el motor ya expone la puerta
   `esperar_muerte()` para el diagnóstico del runtime muerto) y entrada en
   el `CHANGELOG`.

**Nota de dependencias:** C.3 depende de C.2 (resuelto). La sync con Neon
sigue siendo PC-F-E (el endpoint del territorio ya existe — ver pendientes);
la credencial la introduce el usuario por la UI de perfiles, jamás al repo
(directriz 2).

**Recordatorio de automatización:** los jobs de la CI cubren hasta C.2
(`higiene`, `commits`, `vendor`, `build` con la prueba de ciclo de vida,
`rust` con la de contrato, `rust-windows`). C.3 suma las pruebas de los
perfiles (alta/activación/conmutación) donde ya viven: junto al motor y a
la higiene de docs/estructura si toca archivos canónicos.

## Pendientes del orquestador (no bloquean PC-F-C)

| Pendiente | Sección donde se decide | Estado |
|---|---|---|
| Semilla inicial: arranque vacío vs carga desde producción (el humo de B.5 usa el seed e2e del original como fixture de prueba — NO prejuzga la decisión) | PC-F-D.2 | Abierto |
| Firma de código del instalador | PC-F-F.3 | Abierto |
| Confirmar la cuenta titular del repo (`Reidel-GodOfWar`) como dueña definitiva | PC-F-A.3 | Abierto |
| Infra Neon del territorio `isla-juventud-db`: la alta ya existe (credencial compartida por el propietario por canal privado — jamás en el repo, directriz 2) y el endpoint Postgres es alcanzable desde el entorno del agente (sesión 2); la API `api.neon.tech` sigue sin resolver DNS desde ese entorno. Quedan por PC-F-E.2: esquemas y vistas puente equivalentes a producción | PC-F-E.2 | Alta resuelta; esquema pendiente |
| Conectar el endpoint del proyecto Neon en la app por la UI de perfiles — la credencial la introduce el usuario; jamás al repo | PC-F-C.3 / PC-F-E.2 | Abierto |

## Recordatorios de método (AGENTS.md)

- Commits: Conventional Commits **en español** + `--author="Reidel Alcántara
  Castellano <reidelalcantarac@gmail.com>"` + `Co-authored-by: ZCode <zcode@z.ai>`.
- Directriz 2: ningún secreto en el repo (el job `secretos` de la CI lo caza
  — hasta las URLs de prueba con clave se ensamblan por partes en el fuente).
- El original se consulta, no se modifica (ADR-0004).
