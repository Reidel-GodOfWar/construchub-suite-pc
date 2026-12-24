# Documentación de ConstrucHub Suite PC

Carpeta única de documentación del repo (directriz 4 de `AGENTS.md`): todo lo
que explica el proyecto vive aquí y se mantiene al día con el desarrollo.

## Índice

| Carpeta | Contenido | Se actualiza |
|---|---|---|
| [`investigacion/`](investigacion) | Informes de análisis: mapeo de la suite original, espikes técnicos | Al cerrar cada investigación |
| [`planificacion/`](planificacion) | [Plan Maestro de fases](planificacion/Plan-Maestro.md) + adendas | Al aprobar/adendar fases |
| [`adr/`](adr) | Decisiones de arquitectura (inmutables tras aprobarse) | Solo al aprobar un ADR nuevo |
| [`bitacora/`](bitacora) | [ESTADO-ACTUAL.md](bitacora/ESTADO-ACTUAL.md) + una bitácora por sesión | Al cerrar cada sesión |

## Reglas de esta carpeta

1. **Nada sensible** (directriz 2 de AGENTS.md): tokens, claves y connection
   strings jamás se escriben aquí — la bitácora describe hechos, no secretos.
2. **Español de Cuba**, mismo vocabulario del monorepo original
   (`construchub-suite`): «bitácora», «sección», «orquestador», «adenda».
3. Los ADR son inmutables: si una decisión cambia, se escribe un ADR nuevo
   que sustituye al anterior y lo referencia.
4. `ESTADO-ACTUAL.md` es el único puntero vivo: cualquier agente que pierda
   el contexto lo lee y sabe exactamente dónde continuar (AGENTS.md §0).
