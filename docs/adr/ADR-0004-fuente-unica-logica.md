# ADR-0004 — Fuente única de la lógica: el monorepo original consumido por pin

**Estado:** aprobada · **Fecha:** 2026-12-24 · **Fase:** PC-F-0
**Suplanta a:** — · **Relacionados:** [ADR-0002](ADR-0002-runtime-local-fiel.md)

## Contexto

El encargo ordena dos cosas a la vez: **(a)** construir la app de escritorio
mapeando el código de la suite original, y **(b)** mantener el repo y el
código originales **intactos en producción**. Cualquier bifurcación (fork) de
la lógica crearía dos verdades que derivan: la PWA en producción y el
escritorio acabarían comportándose distinto — lo contrario de «mantén
fielmente la lógica de negocio tal y como está».

## Decisión

Este repositorio **no contiene ni bifurca la lógica de negocio**. La consume:

1. **Pin explícito.** `suite.pin.json` (raíz) registra el commit exacto del
   monorepo original que esta versión consume:
   `{ repo, sha, rama, fecha_pin, descripcion }`. Hoy:
   `995a8e4525db633e8fa5970b06bce48c6b44192c` (2026-12-20).
2. **Vendor por script, nunca commiteado.** `scripts/vendor.mjs` (PC-F-B.1)
   materializa el clon exacto del pin en `.vendor/` (gitignored) — en local y
   en la CI, de forma idempotente y verificando el SHA. El original jamás
   recibe una escritura.
3. **Overlays de pegamento, no parches.** Las adaptaciones de build que el
   escritorio necesite (p. ej. activar `output: 'standalone'` en el build de
   la plataforma, variables de entorno inyectadas) se aplican **en el
   vendor durante el build** desde este repo (`overlays/`), jamás como
   compromiso permanente divergente. Cada overlay queda documentado con su
   sección del plan y su porqué.
4. **Ventanas de actualización deliberadas.** Mover el pin es una decisión de
   fase (por defecto, la ventana de PC-F-G.4), con su adenda si se adelanta:
   el diff entre SHAs se revisa, la CI completa corre y el `CHANGELOG` lo
   registra. Nunca un pin se mueve «de paso» en un commit que hace otra cosa.

### Esquema del pin

```json
{
  "repo": "https://github.com/ReidelAlcantara/construchub-suite.git",
  "sha": "<40 hex — commit exacto consumido>",
  "rama": "main",
  "fecha_pin": "YYYY-MM-DD",
  "descripcion": "qué trae ese punto, para rastrearlo en la bitácora",
  "nota": "cómo y cuándo se permite moverlo"
}
```

## Alternativas consideradas

| Alternativa | Veredicto | Razón principal |
|---|---|---|
| **Fork completo** (`git fork` con historial dentro de este repo) | Descartada | Dos verdades que derivan; cada fix habría que hacerlo dos veces; el original seguiría vivo en producción y la bifurcación envejecería |
| **Publicar `@suite/*` en npm y depender de versiones** | Descartada hoy | Exige al original un pipeline de publicación que no tiene; además las apps no se publican, se construyen en el workspace |
| **Submódulo git** | Descartada por UX | Misma idea que el pin, pero arrastra fricción conocida (estado sucio, `--recursive` en CI, clonadores novatos); el script de vendor da el mismo control con menos sorpresas |
| **Copiar y pegar el código** | Descartada | El peor de todos: bifurcación sin siquiera rastreabilidad |

## Consecuencias

**Positivas**
- Una sola verdad para la lógica de negocio: la del original, en un punto
  auditable por SHA.
- El diff entre el código que corre la PWA y el que corre el escritorio es,
  por construcción, **solo la capa de pegamento de este repo** — revisable
  en un solo lugar.
- El original sigue siendo el único lugar donde se evoluciona la lógica;
  este repo hereda los avances en ventanas deliberadas.

**Negativas / mitigaciones**
- Si el original se volviera privado o desapareciera, el build se rompería.
  Mitigación: el propietario puede autorizar un *snapshot* interno del punto
  pineado (mismo SHA, verificado) como fuente de respaldo del vendor; la
  decisión y su evidencia quedarían en la bitácora.
- Build de dos pasos (vendor → build) en local y CI: `scripts/vendor.mjs` lo
  automatiza y la CI lo verifica en cada push (PC-F-B.1).
