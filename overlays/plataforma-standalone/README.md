# Overlay «plataforma-standalone» — salida standalone del shell (PC-F-B.2/F.1)

**Sección del plan que lo aplica:** PC-F-B.2 (build standalone de
`apps/plataforma`) y PC-F-F.1 (build del original en Windows).
**Estado:** **activo** — `scripts/build.mjs` lo ejecuta (`aplicar.mjs`) en
cada build y revierte el vendor al terminar.

## Qué toca

**DOS archivos del vendor** (cada uno con su ancla, su idempotencia y su
verificación — el contrato de overlays/README.md):

1. `apps/plataforma/next.config.ts` del clon `.vendor/construchub-suite`.
   Añade al objeto `nextConfig` la salida standalone de Next.js:

```ts
// ANTES (así viene el original — suficiente para Vercel):
const nextConfig: NextConfig = {
  env: { /* bases de montaje y banderas FD */ },
};

// DESPUÉS (con el overlay aplicado, solo durante el build del escritorio):
const nextConfig: NextConfig = {
  output: "standalone", // ← lo único que añade este overlay
  env: { /* bases de montaje y banderas FD — SIN cambios */ },
};
```

Todo lo demás del archivo queda intacto, incluidas las constantes
`NEXT_PUBLIC_PRECONS_BASE`/`NEXT_PUBLIC_OBRA_BASE`/`NEXT_PUBLIC_GESTION_BASE`
(«/precons», «/obra», «/gestion»): las rutas de montaje del shell son
idénticas en local — es la parte del ADR-0002 de «runtime local fiel».

2. **`pnpm-workspace.yaml` de la raíz del vendor (PC-F-F.1)**: añade
   `shellEmulator: true`. Desde pnpm ≥ 10 los ajustes generales viven AHÍ —
   el .npmrc solo lleva registro/auth/TLS/proxy y las claves generales
   puestas ahí se ignoran en silencio (lección cobrada en vivo contra la
   CI de Windows: `shell-emulator` y `enable-shell-emulator` en .npmrc no
   activaron nada; verificado en local que con la clave en el workspace el
   padre del script pasa de `sh` a `pnpm` — el emulador corre el script).
   El build del original usa la sintaxis POSIX de variables en línea
   (`PRISMA_SCHEMA_FILE=… prisma generate`), que cmd.exe no entiende — el
   original jamás construyó en Windows (Vercel es Linux) y el empaquetado
   del producto (PC-F-F.1) construye en runners Windows. El emulador
   interpreta esa sintaxis en Windows SIN tocar un script del pin
   (ADR-0004: el pegamento vive aquí, jamás en el original); en Linux no
   cambia nada (pnpm sigue con /bin/sh). El archivo es rastreado del pin:
   la reversión (`git checkout -- .`) lo devuelve exacto.

## Por qué existe

ADR-0002 (runtime local fiel): el escritorio ejecuta **el mismo servidor
Next.js de la suite en local**, como sidecar Node, contra el PostgreSQL
embebido. El despliegue de Vercel no necesita `output: 'standalone'`
(platforma 0.6.3 no lo trae, y así debe seguir: el original no se modifica —
ADR-0004), pero el sidecar sí: la salida standalone es la que produce
`.next/standalone/server.js`, el punto de entrada que PC-F-B.2/B.4 ejecutan
como `node .next/standalone/server.js` sirviendo en `127.0.0.1`.

## Cómo se aplica (y cómo se revierte)

- **Aplicación:** `scripts/build.mjs` (PC-F-B.2) ejecuta el
  `aplicar.mjs` de esta carpeta contra el clon vendor: inyecta la línea
  `output: "standalone"` como primera propiedad del `nextConfig` **antes**
  de correr el build de `apps/plataforma` (que ya trae sus pasos de Prisma
  y su verificación de rutas dinámicas; el overlay no toca esos pasos). El
  `aplicar.mjs` es idempotente y verifica su propio resultado.
- **Reversión:** al terminar el build, `git checkout -- .` dentro del vendor
  deja el árbol prístino en el SHA del pin otra vez — la identidad del commit
  materializado nunca cambia y `scripts/vendor.mjs` lo verifica en la
  siguiente corrida (aviso de «árbol con cambios» solo mientras un build está
  en curso).
- **Verificación:** el artefacto standalone queda versionado con el SHA del
  pin (criterio de B.2) y su `MANIFEST.json` asienta los overlays aplicados:
  un artefacto siempre es trazable al overlay exacto de esta carpeta que lo
  produjo.

## Qué NO hace este overlay

- No inyecta `DATABASE_URL` ni ningún secreto: eso es runtime (PC-F-B.4) y va
  por la configuración local del usuario (directriz 2 de AGENTS.md).
- No toca `NEXT_PUBLIC_FLAGS_FD` ni banderas de funcionalidad: el escritorio
  hereda los flujos FD encendidos tal cual el original.
- No modifica `scripts/verificar-build-dinamico.mjs` ni los pasos de Prisma
  del build del original: el overlay es aditivo mínimo (una línea).
