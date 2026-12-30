# Overlays de build — pegamento sobre el vendor (ADR-0004 §3)

**Qué es un overlay:** una adaptación de build que el escritorio necesita y el
original no tiene (o tiene distinto). Se aplica **solo sobre el clon `.vendor/`
durante el build**, desde este repo, y **jamás** como compromiso permanente
divergente: el monorepo original permanece intacto y la lógica de negocio no
se bifurca (ADR-0004). El diff entre lo que corre la PWA en producción y lo
que corre el escritorio es, por construcción, exactamente esta carpeta.

## Reglas de un overlay (directas del ADR-0004 y del Plan Maestro)

1. **Un directorio por overlay** (`overlays/<nombre>/`) con su `README.md`
   documentado: qué toca, por qué existe, qué sección del plan lo aplica.
2. **Se aplica sobre `.vendor/` durante el build** y se revierte al terminar
   (el vendor vuelve a quedar prístino en el SHA del pin: la identidad del
   commit no cambia, `scripts/vendor.mjs` lo verifica en cada corrida).
3. **Pegamento, no parche de lógica.** Si un cambio parece exigir tocar la
   lógica de negocio del original, no es un overlay: es una adenda al
   orquestador (AGENTS.md §4-2).
4. **Nada de secretos** en el overlay ni en sus variables inyectadas
   (directriz 2): las credenciales de red van por la configuración local del
   usuario (`%APPDATA%`), jamás por el repo.
5. **Aparecen en la CI** cuando su sección los activa: el build que los
   aplica debe ser reproducible en local y en el runner.

## Overlays existentes

| Overlay | Sección que lo aplica | Estado |
|---|---|---|
| [`plataforma-standalone/`](plataforma-standalone/) | PC-F-B.2 | **Activo** — `scripts/build.mjs` lo aplica sobre el vendor en cada build (`aplicar.mjs`) y lo revierte al terminar |
| [`adjuntos-locales/`](adjuntos-locales/) | PC-F-D.4 | **Activo** — el almacenamiento de adjuntos del escritorio: despachador local/remoto (`cloudinary.ts` → `cloudinary-remoto.ts` + `almacen-local.ts`), el extremo local de subida/servicio (`gestion/api/adjuntos/archivo`) y la librería del cliente con sondeo de modo. Activo SOLO con `CONSTRUHUB_ADJUNTOS_DIR` (la fija el sidecar por territorio); sin la variable, el comportamiento es el del pin |

## Cómo se usa esta carpeta

`scripts/build.mjs` (desde PC-F-B.2) recorre `overlays/`, ejecuta el
`aplicar.mjs` de cada overlay sobre `.vendor/construchub-suite` antes de
compilar e imprime en su salida qué overlays quedaron aplicados (además
quedan asentados en el `MANIFEST.json` del artefacto). El contrato del
`aplicar.mjs` de cada overlay: recibe la ruta del vendor como argumento,
es idempotente, verifica su propio resultado y falla solo si la forma del
archivo cambió (pin movido — PC-F-G.4). Hoy existe el primero; cada fase
nueva agrega los suyos con su documentación.
