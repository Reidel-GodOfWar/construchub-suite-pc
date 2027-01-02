# ConstrucHub Suite PC

**La suite de la construcción en Cuba, como aplicación de escritorio 100% offline para Windows.**

> Monorepo satélite de [`construchub-suite`](https://github.com/ReidelAlcantara/construchub-suite):
> el mismo shell y los mismos módulos de la PWA en producción — ConstrucHub
> (gestión de la inversión), PreconsNav (PRECONS III) y Control de Obra
> (certificaciones del inversionista) — empaquetados como app nativa que
> **funciona sin ninguna conexión a internet**, con persistencia 100% local y
> sincronización opcional contra la base de datos Neon del territorio.

## Por qué existe

Hoy la suite se instala en las PC como PWA y **depende del despliegue en
Vercel**: sin red no hay escrituras y el servidor en la nube es la fuente de
verdad. Este repo la convierte en app de escritorio real:

| Requisito | Cómo se cumple |
|---|---|
| 100% offline | El servidor Next.js de la suite corre **en local** (salida standalone) dentro de la app; ninguna función pide red |
| Persistencia 100% local | **PostgreSQL embebido** en el equipo, con las mismas migraciones y el mismo esquema de la producción |
| Lógica de negocio intacta | No se reescribe nada: el monorepo original se consume pineado por SHA ([ADR-0004](docs/adr/ADR-0004-fuente-unica-logica.md)) |
| Una base de datos por territorio | Perfil territorial: «Isla de la Juventud» hoy; «Cayo Largo del Sur» mañana, sin cambios de código ([ADR-0003](docs/adr/ADR-0003-datos-territoriales.md)) |
| Sync cuando haya red | Opcional y por territorio, contra su proyecto Neon (hoy `isla-juventud-db`) |

## Arquitectura (resumen)

```
┌──────────────────────── ConstrucHub Suite PC (Windows) ────────────────────────┐
│                                                                               │
│  ┌────────────── WebView2 (Tauri 2) ──────────────┐                           │
│  │  La suite tal cual: /ingresar /panel /gestion  │   cáscara nativa (ADR-0001)
│  │  /precons /obra — UI y lógica INTACTAS         │                           │
│  └──────────────────┬─────────────────────────────┘                           │
│                     │ http://127.0.0.1:<puerto dinámico>                      │
│  ┌──────────────────▼─────────────────────────────┐                           │
│  │  Servidor Next.js standalone (sidecar Node)    │  runtime local fiel       │
│  │  Mismas rutas API, misma sesión, mismo código  │  (ADR-0002)               │
│  └──────────────────┬─────────────────────────────┘                           │
│                     │ Prisma 7 · adaptador TCP (PrismaPg)                     │
│  ┌──────────────────▼─────────────────────────────┐  ┌─────────────────────┐  │
│  │  PostgreSQL embebido · datos en %APPDATA%      │  │  (opcional, con red)│  │
│  │  una base de datos por territorio:             │  │  Sync → Neon del     │  │
│  │  territorio_isla_juventud … territorio_cayo_largo  │  │  territorio (ADR-0003)
│  └────────────────────────────────────────────────┘  └─────────────────────┘  │
└───────────────────────────────────────────────────────────────────────────────┘
```

El detalle técnico completo está en los
[ADRs](docs/adr) y el avance en la [bitácora](docs/bitacora/ESTADO-ACTUAL.md).

## Estado del desarrollo

**Fases PC-F-0, PC-F-A, PC-F-B y PC-F-C CERRADAS: los hitos M0–M3
verificados — la última en cerrarse fue B.3 (PostgreSQL embebido para
Windows), con la que M2 quedó completo; la fase PC-F-D (persistencia local)
está abierta con su primera sección ya cerrada (D.1).** El humo offline
end-to-end de B.5 demostró la propiedad central del proyecto (ADR-0002):
ingresar → panel
→ `/gestion`, `/precons`, `/obra` con la sesión creada, usada y revocada
contra el runtime local, **con la red cortada de verdad** (14/14
verificaciones — evidencia en la bitácora de la sesión 5). **El PostgreSQL
embebido de Windows ya está materializado y gobernado (B.3)**: la línea
zonky embedded-postgres 17.12.0 pineada en `scripts/pg.pin.json` (Maven
Central, URL reproducible + SHA-256) llega a la máquina por el script
`scripts/pg-embebido.mjs`, que hace el initdb del clúster en `%APPDATA%` y
lo levanta y lo para con `pg_ctl` — sin servicios ni permisos elevados,
escuchando solo en `127.0.0.1` con puerto dinámico; **el criterio verificado
en el runner de Windows de la CI (job `pg-windows`): PG local acepta
conexiones TCP, con el arranque en frío, el arranque en caliente y el tamaño
real en disco medidos (bitácora de la sesión 11)**. La cáscara nativa
está andamiada (`src-tauri/`, C.1: Tauri 2.13.1 con lock sellado, ventana
1440×900, CSP apretada a `127.0.0.1`, identifier propio, página de arranque
e iconos de marca) y **la orquestación del runtime ya vive en Rust (C.2)**:
el motor `src-tauri/orquestacion/` (crate std puro) ejecuta la secuencia
PostgreSQL → base del territorio → semilla → sidecar → `SIDECAR_LISTO` y la cáscara apunta la
WebView a la suite servida y apaga limpio al cerrar la ventana — **el
criterio de la sección está verificado: ciclo de vida completo estable en
20 arranques consecutivos (20/20, evidencia en la bitácora de la sesión 7)**,
reproducido por la CI (jobs `rust` y `build`). **El modelo territorial de
ADR-0003 ya está en manos del usuario (C.3)**: `perfiles.json` junto a los
secretos de sesión sustituye la puerta interina de la URL — asistente de
primer uso con «Isla de la Juventud» predeterminado, página «Territorios»
en el menú de la app (listar, alta, activación con reinicio del runtime) y
**el criterio de la sección verificado: alta del segundo territorio
(«Cayo Largo del Sur») por datos, sin cambios de código, con conmutación
entre bases aisladas por territorio (bitácora de la sesión 8)**. **Los
fallos del escritorio ya tienen su página (C.4)**: arranque fallido, base
de datos del territorio caída, registro de perfiles dañado y runtime muerto
tras quedar listo (vigía que usa la puerta `esperar_muerte` de C.2) — cada
uno con diagnóstico íntegro del motor, registro reciente y reintento;
**el criterio verificado: cada fallo inyectado en pruebas muestra SU página
(bitácora de la sesión 9)**. **La vista «Novedades» ya enlaza el CHANGELOG
desde la app (C.5, directriz 5)**: el menú «Novedades…» abre la página local
que pinta el historial del repo sección a sección (Keep-a-Changelog, la más
reciente primero — patrón `changelog.ts` del módulo Control de Obra del
original), con el CHANGELOG incrustado en el binario por `include_str!`;
**el criterio verificado: el CHANGELOG del repo se muestra dentro de la app
(bitácora de la sesión 10)**. **La persistencia territorial arrancó con el
pie derecho (D.1): el PRIMER arranque por perfil** — la base del TERRITORIO
nace con `CREATE DATABASE` del propio motor (un cliente mínimo del protocolo
de PostgreSQL, std puro: la línea de binarios pineada no trae `createdb` ni
`psql`) y las migraciones del original del vendor del pin se aplican SOLO si
falta alguna, consultando la tabla `_prisma_migrations` de la base (la verdad
única, no un marcador que pueda quedar viejo) — **el criterio verificado: el
segundo arranque no re-aplica nada (11/11 ya en la base, sin tocar prisma),
con ambos arranques sirviendo la suite (bitácora de la sesión 12)**. **La
semilla inicial quedó decidida y ejecutada (D.2): ARRANQUE VACÍO** — la
decisión del orquestador entre arranque vacío y carga desde producción; la
base de cada territorio nace sin dato de producción y el primer arranque
siembra (capa de pegamento, sin tocar el original) al administrador
inicial: credenciales generadas al vuelo (contraseña legible aleatoria +
hash en el formato exacto del better-auth del pin), registro local por
territorio (`semilla-<base>.json`, 0600 — jamás en el repo) y entrega por
pantalla una sola vez (página de credenciales con copiado, que abre antes
que la suite mientras haya entrega pendiente) — **el criterio verificado
con conteos Y con el ingreso real: la prueba inicia sesión contra la suite
del pin con las credenciales sembradas (200 + cookie + panel), el segundo
arranque no siembra nada y conserva las credenciales (bitácora de la
sesión 13)**. **El dato del territorio ya tiene su seguro (D.3): respaldo
con SHA-256 y restauración verificada** — el volcado viaja por COPY del
propio protocolo del motor (la línea de binarios pineada de PG no trae
`pg_dump`), el archivo vive en la carpeta `respaldos/` de la configuración
del usuario con su resumen criptográfico al pie (SHA-256 a mano, FIPS
180-4, std puro) y la restauración verifica el SHA antes de tocar la base
y repuebla TODO en una transacción con orden topológico de las FK — la
página «Respaldo…» del menú crea, lista y restaura con confirmación de
dos clics — **el criterio verificado: respaldo → restaurar → contar, 5/5
ciclos, cada uno restaurando SOBRE el dato del ciclo anterior con conteos
idénticos tabla por tabla e inicio de sesión con la contraseña aleatoria
del ciclo (bitácora de la sesión 14)**. **Los adjuntos viven locales
(D.4, cierre de la fase): el overlay «adjuntos-locales»** — el segundo
del repo y el primero que AÑADE archivos al vendor — despacha el almacén
por modo: en el escritorio, todo adjunto (fotos de obra y anexos de los
expedientes) va a `adjuntos/<territorio>/` de la configuración del
usuario (la carpeta la fija el sidecar por perfil, con el mismo
aislamiento territorial de la base) con URL relativa servida por el
propio runtime; en la web de producción, el comportamiento del pin
intacto — **el criterio verificado con el flujo real contra la suite del
pin: login de gestión → alta de obra → foto con la red fuera del juego,
el adjunto sube al almacén local, sirve byte a byte y queda en la
carpeta del territorio; el flujo directo del cliente (anexos del
expediente) tiene su extremo local con la forma de respuesta de
Cloudinary (bitácora de la sesión 15)**. **La sincronización territorial ya
tiene su diseño aprobado (E.1, sesión 16):** el motor de sync vivirá en la
orquestación Rust con los contratos de `@suite/sync` espejados
([ADR-0005](docs/adr/ADR-0005-motor-sync-territorial.md)), en topología
dual-primaria por territorio (la base local del perfil ↔ el Neon del
territorio, ambos aceptando escrituras, con resolución LWW y archivo de
conflictos donde el perdedor jamás se descarta en silencio) — por módulo:
precons por diff-pull; controlobra con cero piezas nuevas (el esquema del
pin ya trae `rev`/`deleted`/`sync_log`); gestión — la pieza nueva — por
diferencial capturado por trigger (esquema `sync` como pegamento en la
base local) con LWW por (marca, equipo); y los adjuntos con réplica en
segundo plano a Cloudinary (la decisión diferida de D.4, cerrada) — el
documento:
[diseno-sync-territorial.md](docs/planificacion/diseno-sync-territorial.md).
**El territorio Neon ya existe en el linaje del pin (E.2, sesión 17)**: el
SQL concreto del esquema `sync` con sus 35 disparadores de captura
(fuente única entre el motor y el bootstrap), la prueba de aceptación que
verifica el COMPORTAMIENTO de la captura contra un territorio recién
nacido, y **la corrida real contra `isla-juventud-db`** — migraciones,
esquema, identidad y verificación de contrato, idempotente (la credencial
vive solo en el canal privado). **El motor de sync existe y corre (E.3,
sesión 18)**: los tres canales del diseño (gestión por outbox/tombstones
con LWW por (marca, equipo) y pull por marca de agua — el refinamiento
multi-réplica para los tres PC del territorio; controlobra por marca de
agua con la guarda por `rev` del pin; catálogo precons por diff-pull) más
el canal de adjuntos (subida firmada y reescritura de URL idempotente),
la corrida trazada en `sync.corridas` y `rustls` como única dependencia
externa del crate — la excepción consciente de ADR-0005 (la criptografía
viva no se escribe a mano; los algoritmos congelados — SCRAM-SHA-256,
SHA-256, SHA-1 — sí, a mano y con vectores publicados) — **el criterio
verificado en dos planos: la prueba S1–S9 con dos réplicas y red simulada
intermitente (`pg_ctl stop` del extremo remoto: nada queda a medias y el
rearme converge todo) Y la corrida operativa real contra el Neon del
territorio por rustls + SCRAM-SHA-256, ida y vuelta de escrituras con
limpieza posterior (bitácora de la sesión 18)**. **La sincronización se
ve y se decide (E.4, sesión 19)**: la página «Sincronización…» del menú
con el retrato del territorio, «Sincronizar ahora», la última corrida, la
cola pendiente visible y los **conflictos con decisión asistida** — ambas
filas lado a lado y dos decisiones: mantener la ganadora (archiva sin
escribir) o restaurar la perdedora (vuelve como escritura nueva del
usuario y GANA en todo el territorio en la próxima corrida — verificado:
decisión → corrida → convergencia, con el borrado perdedor incluido) —
más el **disparador automático** (tras SIDECAR_LISTO, con backoff y la
llave try_lock compartida con el manual: jamás dos corridas vivas). **La
primera carga del catálogo existe y está verificada (E.5, sesión 20 — la
fase PC-F-E COMPLETA, M5)**: el DDL del catálogo precons que las
migraciones del pin no traen, como fuente única (`catalogo_esquema.sql`:
el arranque lo instala vacío en la base local; `scripts/primera-carga.mjs`
— la herramienta del operador — siembra la **semilla empaquetada del pin**
en el Neon del territorio: la v39 del PRECONS III, 16 847 renglones, con
conteos y SHA-256 verificados por contrato) y **el epoch del motor**: la
primera corrida de cada PC del territorio trae el catálogo ENTERO —
verificado contra el Neon real recién nacido (`isla-juventud-db`, 18 797
filas por rustls + SCRAM; el territorio arranca limpio de datos de
producción, decisión del orquestador). **El producto se instala (F.1,
sesión 21)**: el instalador NSIS en español (por usuario, sin UAC) y el
MSI tienden junto al exe el paquete completo — la forma de raíz del
producto (pin + sidecar + artefacto standalone del pin) + el **kit de
migraciones** (el prisma del pin con las migraciones verbatim del vendor:
la base del territorio nace migrada SIN vendor ni pnpm en la máquina) +
el **PostgreSQL embebido recortado** (77,3 MiB) + el **Node pineado**
(v26.15.1 win-x64, SHA-256 oficial) — y el **cableado del clúster**: la
app asegura su propio PostgreSQL en cada arranque (la URL del territorio
se compone sola desde el nombre — el asistente ya no pide URLs), refresca
el puerto real y baja el clúster al cerrar. **Criterio «instalación
limpia en un Windows 10 y un 11 vírgenes»**: el job `empaquetado` de la
CI (matriz windows-2022/2025) instala silencioso, corre el primer
arranque REAL de la cadena completa contra el paquete, verifica la
salida limpia sin huérfanos y el segundo arranque, desinstala y publica
la medición de peso. Sigue PC-F-F.2 (auto-actualización) según el
[Plan Maestro](docs/planificacion/Plan-Maestro.md). El puntero vivo de
«dónde continuar» está en
[`docs/bitacora/ESTADO-ACTUAL.md`](docs/bitacora/ESTADO-ACTUAL.md).

## Documentación

- [`docs/investigacion/`](docs/investigacion) — mapeo completo de la suite original
- [`docs/planificacion/`](docs/planificacion) — Plan Maestro de fases (secciones con criterio de aceptación)
- [`docs/adr/`](docs/adr) — decisiones de arquitectura
- [`docs/bitacora/`](docs/bitacora) — `ESTADO-ACTUAL.md` + bitácora por sesión
- [`CHANGELOG.md`](CHANGELOG.md) — historial de versiones (enlazado a la app)
- [`AGENTS.md`](AGENTS.md) — directrices de trabajo y continuidad

## Ramas

`main` (estable, protegida, solo PR) · `develop` (integración) ·
`fase/pc-f-X-N-*` (trabajo por sección) · `release/v*` · `hotfix/*`.
Ver [`AGENTS.md`](AGENTS.md) §3-8.

## Licencia

[MIT](LICENSE) © 2026 Reidel Alcántara Castellano.

---

*Orquestador: Reidel Alcántara Castellano · Agente de desarrollo: GLM (z.ai)*
