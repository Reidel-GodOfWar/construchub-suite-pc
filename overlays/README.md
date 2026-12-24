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
| [`plataforma-standalone/`](plataforma-standalone/) | PC-F-B.2 | Documentado (se aplica con el script de build de B.2) |

## Cómo se usa esta carpeta

El script de build (llega con PC-F-B.2) recorre `overlays/` y aplica cada
overlay sobre `.vendor/construchub-suite` antes de compilar, dejando registro
en la salida de build de qué overlays quedaron aplicados. Hoy solo existe el
primero; cada fase nueva agrega los suyos con su documentación.
