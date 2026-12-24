# Overlay «plataforma-standalone» — salida standalone del shell (PC-F-B.2)

**Sección del plan que lo aplica:** PC-F-B.2 (build standalone de
`apps/plataforma`).
**Estado:** documentado en PC-F-B.1; su aplicación llega con el script de
build de PC-F-B.2.

## Qué toca

Un único archivo del vendor: `apps/plataforma/next.config.ts` del clon
`.vendor/construchub-suite`. Concretamente, añade al objeto `nextConfig` la
salida standalone de Next.js:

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

## Por qué existe

ADR-0002 (runtime local fiel): el escritorio ejecuta **el mismo servidor
Next.js de la suite en local**, como sidecar Node, contra el PostgreSQL
embebido. El despliegue de Vercel no necesita `output: 'standalone'`
(platforma 0.6.3 no lo trae, y así debe seguir: el original no se modifica —
ADR-0004), pero el sidecar sí: la salida standalone es la que produce
`.next/standalone/server.js`, el punto de entrada que PC-F-B.2/B.4 ejecutan
como `node .next/standalone/server.js` sirviendo en `127.0.0.1`.

## Cómo se aplica (y cómo se revierte)

- **Aplicación:** el script de build de PC-F-B.2 inyecta la línea
  `output: "standalone"` en el `nextConfig` del vendor **antes** de correr
  `pnpm build` de `apps/plataforma` (el build del original ya corre
  `prisma generate` con sus dos schemas y `next build`; el overlay no toca
  esos pasos).
- **Reversión:** al terminar el build, `git checkout -- .` dentro del vendor
  deja el árbol prístino en el SHA del pin otra vez — la identidad del commit
  materializado nunca cambia y `scripts/vendor.mjs` lo verifica en la
  siguiente corrida (aviso de «árbol con cambios» solo mientras un build está
  en curso).
- **Verificación:** el artefacto standalone queda versionado con el SHA del
  pin (criterio de B.2), así que un artefacto siempre es trazable al overlay
  exacto de esta carpeta que lo produjo.

## Qué NO hace este overlay

- No inyecta `DATABASE_URL` ni ningún secreto: eso es runtime (PC-F-B.4) y va
  por la configuración local del usuario (directriz 2 de AGENTS.md).
- No toca `NEXT_PUBLIC_FLAGS_FD` ni banderas de funcionalidad: el escritorio
  hereda los flujos FD encendidos tal cual el original.
- No modifica `scripts/verificar-build-dinamico.mjs` ni los pasos de Prisma
  del build del original: el overlay es aditivo mínimo (una línea).
