# Sidecar Node — orquestador del runtime local (PC-F-B.4)

Módulo de pegamento que **convierte el humo de B.2 en producto**: arranca el
servidor Next.js standalone del shell (el artefacto de `scripts/build.mjs`,
versionado por el pin de `suite.pin.json`) contra una base PostgreSQL
**local**, con los secretos de sesión del usuario y la guarda de salud que la
cáscara Tauri orquestará desde Rust (PC-F-C.2).

La URL de la base **sin «neon.tech»** es exactamente la condición que hace
que el `src/lib/db.ts` del original seleccione el adaptador `PrismaPg` por
TCP — la rama ya existente del monorepo, sin tocar una línea del original
(ADR-0002 y ADR-0004).

## Estructura

| Archivo | Qué hace |
|---|---|
| `sidecar.mjs` | Entrada CLI + API programática `arrancarSidecar()` — la secuencia completa: artefacto → secretos → puerto → servidor → salud |
| `configuracion.mjs` | Directorio de configuración del usuario (`%APPDATA%` y equivalentes) y secretos de sesión: se generan al PRIMER arranque, persisten con permisos de usuario (0600 en POSIX) y se reutilizan siempre |
| `artefacto.mjs` | Localiza y valida el artefacto standalone del pin (MANIFEST + `standalone/apps/plataforma/server.js`) |
| `servidor.mjs` | Proceso hijo `node server.js` con puerto dinámico, `HOSTNAME=127.0.0.1` fijo y salida reemitida con prefijo |
| `salud.mjs` | Guarda de salud con reintentos sobre `/gestion/api/health` (aborta de inmediato si el hijo murió) |
| `semilla.mjs` | Generador de las credenciales del administrador inicial del territorio (PC-F-D.2, arranque vacío): contraseña legible aleatoria + hash en el formato exacto del better-auth del pin, registro local por territorio (`semilla-<base>.json`, 0600). Lo llama el motor (`semilla.rs`), no el usuario |
| `prueba-aceptacion.mjs` | El criterio de la sección, ejecutable: 9 verificaciones (config + end-to-end + reinicio) que la CI corre en cada push |

## Uso (CLI)

```bash
# contra cualquier PostgreSQL local por TCP (el humo de B.2 levanta uno efímero así):
node sidecar/sidecar.mjs --pg-url postgresql://usuario@127.0.0.1:5432/base

# la URL también puede venir del entorno:
DATABASE_URL=postgresql://usuario@127.0.0.1:5432/base node sidecar/sidecar.mjs
```

Opciones: `--artefacto <ruta>` (default: `dist/plataforma-standalone-<sha12>`
del pin actual) · `--config-dir <ruta>` (default: configuración canónica del
SO) · `--puerto <n>` (default: dinámico libre) · `--intervalo-salud <ms>` ·
`--tope-salud <seg>` · `--ayuda`.

## Contrato de salida (lo que PC-F-C.2 consume desde Rust)

- Progreso humano: líneas `· …` y `servidor> …` (registro del hijo reemitido).
- **Una línea máquina al quedar listo: `SIDECAR_LISTO http://127.0.0.1:<puerto>`**
  — grep-able, con la URL definitiva. La cáscara Tauri no necesita saber nada
  de Next.js: lanzar este proceso, esperar esa línea, abrir la WebView con esa
  URL y tumbar el proceso al cerrar la ventana.
- Apagado limpio (código 0) por TRES disparadores equivalentes:
  `SIGINT`/`SIGTERM` (POSIX) y **cierre de la tubería de stdin cuando stdin
  viene pipeado** — la señal que usa la cáscara Tauri en Windows, donde las
  señales POSIX no existen (extensión del contrato en PC-F-C.2). Ese mismo
  mecanismo es la red de seguridad contra un padre muerto: si la cáscara
  revienta, el SO cierra la tubería y el sidecar se apaga solo — sin
  huérfanos escuchando en puertos del usuario. En terminal (TTY) la puerta
  de stdin no se registra: Ctrl+C sigue siendo la vía.
- Códigos de salida: `0` apagado limpio · `1` fallo de arranque (con
  diagnóstico en el registro) · `2` uso incorrecto del CLI.

## Reglas fijas del módulo

- **Runtime local fiel (ADR-0002/0003):** una URL con `neon.tech` se rechaza
  de entrada — seleccionaría el adaptador HTTP serverless del original y el
  escritorio perdería la propiedad de funcionar sin red. La sincronización
  con Neon llega por su propio camino (PC-F-E).
- **Almacén local de adjuntos (PC-F-D.4):** el entorno del hijo suma
  `CONSTRUHUB_ADJUNTOS_DIR = <config>/adjuntos/<territorio>` (el territorio
  sale de la MISMA URL de la base — el aislamiento de ADR-0003 aplicado a
  los archivos). Esa variable activa el overlay «adjuntos-locales» del
  artefacto: todo adjunto (fotos de obra y anexos de expedientes) vive en
  disco local y lo sirve el propio runtime. Sin ella (URL sin base
  legible), el artefacto corre en el modo del pin (Cloudinary) — la
  decisión es del runtime, no del servidor.
- **Directriz 2 (AGENTS.md):** los secretos de sesión se generan con
  `crypto.randomBytes(48)` al primer arranque y viven en
  `<config>/secretos.json` con permisos de solo-lectura del usuario — jamás
  en el repo, jamás en los logs (la URL de la base se registra SIN
  contraseña), jamás en la línea de comandos del proceso hijo.
- **Sin exposición de red:** `HOSTNAME` es siempre `127.0.0.1`; el puerto es
  dinámico salvo que se pida uno fijo para depurar.
- **Sin dependencias externas:** Node 26 pelado (mismo motor del build y de
  la suite), importable y ejecutable tal cual.

## Prueba de aceptación

```bash
node sidecar/prueba-aceptacion.mjs
```

Requiere el artefacto construido (`node scripts/build.mjs`) y binarios de
PostgreSQL (los localiza igual que el humo de B.2: `PG_BINARIOS` > `PATH` >
`/usr/lib/postgresql/*` > `~/herramientas/pg*/bin`). Verifica: generación,
permisos, reutilización y rechazo de secretos malformados (A1–A4); arranque
contra PG efímero con migraciones del original, `/gestion/api/health` 200
(EL criterio), cadena Prisma→PG, guarda anti-Neon y reinicio con secretos
intactos (B1–B6). La CI la corre en el job `build` después del humo.

## Pendientes que conectan aquí

- **PC-F-C.2** (orquestación Rust): YA CONSUME este contrato — el motor
  `src-tauri/orquestacion/` lanza este proceso, espera la línea
  `SIDECAR_LISTO`, apunta la WebView y cierra stdin para apagar limpio; su
  prueba de contrato (sidecar real + artefacto falso) y la de ciclo de vida
  (20 arranques reales) viven en `src-tauri/orquestacion/tests/`.
- **PC-F-B.3** (PostgreSQL embebido para Windows): hoy el sidecar recibe
  cualquier PG local por TCP; cuando B.3 aterrice, su clúster en
  `%APPDATA%` entrará por esta misma puerta (`--pg-url`).
- **PC-F-D.1** (primer arranque por perfil): las migraciones siguen en el
  vendor; D.1 las empaqueta para el arranque del escritorio.
- **PC-F-C.3** (perfiles territoriales): `perfiles.json` vivirá junto a
  `secretos.json` en el mismo directorio de configuración — y sustituirá la
  puerta interina `CONSTRUHUB_PG_URL` que usa hoy la cáscara.
