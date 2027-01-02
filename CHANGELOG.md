# Changelog

Todas las versiones notables de este proyecto se documentan aquí.
Formato basado en [Keep a Changelog](https://keepachangelog.com/es/1.1.0/);
el versionado sigue [SemVer](https://semver.org/lang/es/). Cada entrada se
refleja en la vista «Novedades» de la app (directriz 5 de AGENTS.md).

## [Sin publicar]

### Agregado
- **PC-F-F.1 (instaladores y paquete) CERRADA — el criterio verificado:
  «instalación limpia en un Windows 10 y un 11 vírgenes», por el job
  `empaquetado` de la CI (matriz windows-2022/windows-2025): instalación
  NSIS silenciosa → PRIMER ARRANQUE REAL de la cadena completa contra el
  paquete → salida limpia sin huérfanos → segundo arranque →
  desinstalación → MSI:**
  - **EL PAQUETE** (`scripts/empaquetar.mjs` — el staging que `tauri
    build` copia junto al exe): la FORMA DE RAÍZ del producto (pin +
    sidecar + artefacto standalone del pin) + el **KIT de migraciones**
    (el prisma CLI de la versión exacta del pin + prisma.config.ts +
    prisma/{schema,migrations} VERBATIM del vendor — `migrate deploy`
    sin pnpm ni vendor en la máquina del usuario; la familia Studio
    podada, −45 MiB, verificada corriendo las 11/11 contra un PG real) +
    el **PG embebido RECORTADO** (`share/locale` fuera: 77,3 MiB contra
    los 100,3 de B.3 — la decisión pendiente ejecutada) + el **Node
    pineado** (`scripts/node.pin.json`: v26.15.1 win-x64, SHA-256 del
    SHASUMS256.txt oficial). El artefacto viaja APLANADO (hallazgo de la
    CI: los hashes de pnpm ponían la ruta más profunda en 294 caracteres y
    Windows limita a 260 — el staging des-enlaza y retira el `.pnpm`: 294 →
    175, el paquete adelgaza a ~404 MiB y la suite corrió VERIFICADA desde
    el árbol aplanado). Medición de peso publicada y verificación por
    contrato (`--verificar`).
  - **EL CABLEADO DEL CLÚSTER EMBEBIDO** (el pendiente de D.1/F.1, en la
    cáscara): antes de cada arranque local con paquete, `asegurar_cluster
    _embebido` corre el gobierno del clúster (idempotente: initdb la
    primera vez, el RESIDENTE de una sesión anterior si vive —
    `postmaster.pid`), lee la URL viva y **refresca la URL del perfil con
    el puerto real de la sesión y la PERSISTE en perfiles.json**
    (`fijar_url_activa` del motor, con SU unitaria: solo re-escribe si el
    puerto cambió, toca SOLO al perfil activo y nombra al apuntador
    huérfano — el sync releerá el disco, no la memoria de la sesión); al
    cerrar, la app BAJA el clúster que
    aseguró (sin huérfanos — la disciplina de C.2). El **asistente ya no
    exige URLs**: vacío = la base de la app, compuesta desde el nombre
    del territorio (`territorio_<slug>`) con la sugerencia calculada en
    la página (Unicode completo del lado del JS).
  - **El motor gana sus dos piezas de producto, por FORMA y sin
    banderas**: `programa_node` (el sidecar corre con el
    `<raiz>/runtime/node.exe` del paquete cuando existe, `node` del PATH
    si no) y `FuenteMigraciones` (el paso de migraciones usa el KIT si
    `<raiz>/migraciones/node_modules` existe, el vendor de siempre si no
    — con SU unitaria clavando el contrato).
  - **`tauri.conf.json`**: el mapa `bundle.resources` del paquete,
    WebView2 `embedBootstrapper` (el bootstrapper VIAJA en el instalador),
    NSIS **currentUser en español** (sin UAC — la disciplina de B.3
    aplicada al instalador) y MSI es-ES.
  - **`scripts/prueba-instalacion.mjs`** — EL CRITERIO, ejecutable en el
    runner: medición de los instaladores, NSIS /S, el primer arranque con
    el registro de la app capturado **exigiendo los DOS caminos de la
    entrega de D.2** (territorio vacío → página de credenciales; tras el
    «clic» del botón «Entrar a la suite» — el mismo cambio de
    `marcar_mostrada` — → entrada DIRECTA a la suite; los procesos vivos
    verificados en ambos) **y el aserto de la
    persistencia del puerto** (perfiles.json debe llevar YA la URL real
    del clúster tras el arranque — la base conservada), taskkill SIN /F
    (el cierre de ventana de siempre) y la verificación de que NO queda
    `postgres.exe` ni `node.exe`, el segundo arranque (el «no re-aplica
    nada» de D.1 sobre el paquete), la desinstalación (`uninstall.exe`,
    el nombre real del desinstalador de la plantilla NSIS de Tauri) y el
    MSI silencioso con su desinstalación limpia. El exe de la app se
    descubre POR LA FORMA (el único .exe en la raíz de la instalación
    aparte del desinstalador): el instalador de Tauri lo copia con su
    nombre de CARGO, no con el productName — la lección del canario
    (27 s de instalación, 11 911 archivos, 413,1 MiB reales en disco).
    **Diagnóstico de
    instalador**: código de salida del NSIS (Abort silencioso = falla
    YA, con volcado de procesos), informe de progreso del directorio cada
    20 s y volcado de `tasklist` al vencer cualquier tope — un paso vencido
    dice QUÉ seguía vivo, no solo «no llegó».
  - **EL REGISTRO DE LA SESIÓN** (`arranque.log`): el binario de release
    es subsistema GUI — su stderr no llega ni a los pipes de la CI ni a
    un usuario que lance desde el Explorador (la app VIVA, con su
    ventana creada, escribió CERO líneas al pipe en las corridas). En
    release sin consola de verdad, la cáscara redirige el registro de la
    sesión a `<config>/arranque.log` (POR TIPO de handle: una terminal
    visible se respeta; truncado por sesión) — todo `eprintln!` y los
    panics aterrizan allí, y soporte puede pedirle el archivo a
    cualquier usuario. La prueba de instalación lee AMBOS canales.
  - **`pg-embebido.mjs`** con DOS piezas de producto: `--arrancar`
    **idempotente contra el clúster residente** y el sobre-ride de espejo
    `CONSTRUHUB_PG_JAR_URL` (el SHA-256 del pin se verifica igual). CI:
    el job `empaquetado` con sus instaladores como artefactos (7 días,
    hasta F.4) **y el paso que asegura el runtime de WebView2 ANTES de la
    prueba** — las imágenes de runner traen el navegador Edge pero NO el
    runtime de WebView2 (una máquina de usuario real de Windows 10/11
    sí); sin él, el instalador NSIS corre su bootstrapper embebido y
    ABORTA en silencio sin tender nada (17 s de vida y cero archivos:
    la lección de las corridas de F.1). El caso «máquina sin runtime y
    sin red» sigue siendo decisión de F.3 (offlineInstaller, +~127 MiB).
    Higiene: canónicos nuevos + la validación del pin de Node. Regresión
    116/116 (86 unitarias + 30 de integración), clippy 0, rustfmt limpio.

- **PC-F-E.5 (primera carga del catálogo) CERRADA — con esto la fase
  PC-F-E COMPLETA (M5) y el criterio verificado: «conteos y SHA-256
  coinciden», en DOS planos (la prueba del motor con la SEMILLA REAL y la
  corrida operativa contra el Neon del territorio recién nacido):**
  - **Las decisiones del orquestador** (pedidas antes de construir, como
    manda el plan): el territorio **arranca limpio** de datos de
    producción (lo decidido en D.2 se mantiene — la base de Vercel no se
    toca) y el catálogo viene de la **semilla empaquetada del pin**
    (`precons.json` v39, PRECONS III — MICONS 2025: 39 secciones, 328
    grupos, 1 583 subgrupos, **16 847 renglones**).
  - `src-tauri/orquestacion/src/catalogo_esquema.sql` +
    `catalogo_esquema.rs` — **el DDL que las migraciones del pin NO traen
    (hallazgo de E.3), por fin con fuente única**: las cinco tablas del
    catálogo con la forma EXACTA del `schema.prisma` del pin (campos
    camelCase entrecomillados, `Decimal(12,4)` para los costos). El
    ARRANQUE lo instala VACÍO en la base local (paso 2c, camino rápido
    cuando ya existen, bandera `catalogo`) — el estado «sin-base» del
    contrato @suite/sync quedó así: tablas presentes, `VersionBase`
    vacía, y el primer pull tiene dónde aterrizar.
  - `src-tauri/orquestacion/src/sync.rs` — **EL EPOCH (diseño §5
    «Arranque de las marcas»)**: la primera corrida de una base recién
    nacida con el origen poblado trae el catálogo ENTERO (todo desde el
    epoch, como el cliente del navegador con `/api/sync?desde=0`). El
    estado nuevo **«cargada»** en el resumen (`Cargada { versión, filas }`)
    lo reporta por su nombre — 18 797 filas no se confunden con un
    diff — en el texto de la corrida y en la página de sincronización.
  - `scripts/primera-carga.mjs` — **la herramienta del OPERADOR**: siembra
    la semilla real en el Neon del territorio con la semántica del
    `sembrar-neon` del original (upsert por codigo, bajas de lo
    desaparecido, `VersionBase` con el SHA-256 del ARCHIVO de la semilla)
    y **verifica por contrato** (el patrón del bootstrap de E.2): conteos
    por tabla, la fila de la versión y el **hash canónico del contenido**
    — la misma expresión SQL que computa el hash del servidor, calculada
    de la semilla en JS (la forma exacta del `to_jsonb::text` de
    PostgreSQL, con sus espacios) — cualquier descuadre revienta con el
    detalle. `--prueba` corre TODO el camino con la semilla REAL contra
    un PG efímero (la corre la CI) e incluye la segunda corrida: la
    idempotencia de estado es parte del contrato.
  - `src-tauri/orquestacion/tests/catalogo.rs` — **EL CRITERIO,
    ejecutable (C1–C5)**: el arranque deja las cinco tablas vacías · la
    corrida con el territorio también vacío reporta «sin-base» · la
    carga del operador con la semilla real (v39, 16 847 renglones) · **el
    epoch: UNA corrida trae el catálogo entero y los CONTEOS y el SHA-256
    canónico coinciden entre ambas puntas** (la misma expresión SQL en
    los dos extremos — el patrón del respaldo D.3 aplicado al origen) ·
    la segunda corrida queda «al día» · el delta de una versión 40 trae
    SOLO su novedad. Y la **corrida operativa contra el Neon REAL**
    (ignorada, credencial por entorno): el epoch por rustls + SCRAM trae
    las 18 797 filas al PC nuevo del territorio y el hash canónico
    coincide con el origen real — sin escribir nada (el canal es de solo
    lectura territorial).
  - **El territorio Neon NACIÓ DE NUEVO**: `isla-juventud-db` (id
    `dawn-truth-34797663`, us-east-2, PG 17) creado por la API desde la
    sesión con el token del propietario — bootstrap (11/11 migraciones,
    35 disparadores, identidad nueva) + primera carga (v39 con su
    SHA-256) + corrida operativa real, todo en verde. La credencial vive
    SOLO en el canal privado (directriz 2); el proyecto VIEJO (cuya
    contraseña quedó en el historial git de E.3) debe BORRARLO el
    propietario desde su consola — la fuga muere con él. Regresión
    **111/111** (81 unitarias + 30 de integración) + 2 operativas
    ignoradas corridas contra el Neon real, clippy 0, rustfmt limpio. CI:
    pasos nuevos `primera-carga.mjs --prueba` y `--test catalogo`;
    higiene: 4 canónicos nuevos.

- **PC-F-E.4 (UI de sincronización) CERRADA — el criterio verificado:
  escenarios de conflicto resueltos con evidencia (U1–U8, dos réplicas
  reales): el usuario ve ambas filas, decide, y el territorio ENTERO
  converge al valor elegido:**
  - `src-tauri/orquestacion/src/sync.rs` (puertas nuevas) — **el estado y
    la decisión**: `estado()` (identidad, última corrida con sus conteos y
    su error, cola pendiente por tabla + tombstones + adjuntos, y los
    conflictos sin resolver CON AMBAS FILAS) y `resolver_conflicto()` con
    las dos decisiones de la asistencia: **mantener la ganadora** (el LWW
    ya decidió — se archiva sin escribir) o **restaurar la perdedora** (la
    fila perdedora vuelve como escritura NUEVA del usuario: captura
    activa, marca de AHORA, visible en la cola — y en la próxima corrida
    GANA en todo el territorio por ser la más nueva; el borrado perdedor
    se restaura APLICANDO el borrado). Todo en UNA transacción y el uuid
    validado por forma antes de tocar SQL. Además
    `config_del_perfil()` — la ÚNICA forma de armar la corrida (manual y
    automática) —, `dir_adjuntos_del_territorio()` (la MISMA carpeta y
    decisión del sidecar de D.4) y `ResumenCorrida::a_texto()`.
  - **El disparador automático (diseño §9, todo el bucle en el motor)**:
    primera espera 30 s tras SIDECAR_LISTO (jamás durante el arranque
    crítico), intervalo de éxito 5 min, backoff de fallo 60 s doblando
    hasta 15 min (`proxima_espera()` pura con sus unitarias) y
    cancelación COOPERATIVA por tramos de sueño. **La llave es try_lock**:
    el «Sincronizar ahora» de la página y el automático comparten el MISMO
    mutex — si una corrida vive, la otra no arranca (el manual se lo dice
    al usuario; el automático se salta su vuelta y retoma al soltar).
  - `src-tauri/src/comandos.rs` + `lib.rs` — **la cáscara**: tres
    comandos con la guarda de origen local (`sync_estado`, `sync_correr`,
    `sync_conflicto_resolver` — la suite servida NO manipula el sync), la
    llave en el estado de la app, el menú nativo **«Sincronización…»**,
    el disparador armado tras SIDECAR_LISTO SOLO si el perfil trae
    extremo remoto, tumbado en la conmutación (cancelación sin espera:
    el hilo muere solo) y en el cierre de la app (detener con espera).
  - `src-tauri/paginas/sincronizacion/` — **la página** (hermana de
    respaldo: CSP 'self', español de Cuba, cero inline): el retrato del
    territorio (nombre, identidad de equipo, extremo enmudecido,
    automático encendido/apagado), «Sincronizar ahora» con el resumen del
    motor, la última corrida formateada, la **cola visible** (cambios
    pendientes por tabla, borrados y adjuntos) y los **conflictos con
    decisión asistida**: la ganadora y la perdedora LADO A LADO campo a
    campo (la evidencia), «mantener» de un clic y «restaurar» con la
    confirmación de DOS clics en el propio botón (el patrón de respaldo —
    es la decisión que escribe).
  - `src-tauri/orquestacion/tests/sync_ui.rs` — **EL CRITERIO,
    ejecutable (U1–U8)**: contra dos réplicas reales — el estado lo ve
    todo · mantener archiva sin escribir · **restaurar → la perdedora
    vuelve y queda en la cola → UNA corrida → GANA en el extremo remoto**
    (la evidencia completa: decisión → corrida → convergencia) · el
    borrado perdedor se aplica, viaja y gana · los errores del uuid con
    su diagnóstico · el disparador sincroniza solo, NO corre con la llave
    tomada, retoma al soltar y detener lo apaga · y las verificaciones de
    página/menú/comandos (corren sin PG ni Node).
  - **Bug REAL de E.3 corregido por la prueba nueva**: el JSON del
    perdedor-borrado se construía con comillas escapadas y el `::jsonb`
    reventaba con 22P02 — el camino «borrado pierde contra fila
    resucitada» nunca se había ejercitado. Fix en `aplicar_lote_gestion`
    y la detección del borrado por CLAVE (es booleana). Regresión
    **105/105**, clippy 0, rustfmt limpio. CI: paso nuevo `--test
    sync_ui`; higiene: 4 canónicos nuevos.


- **PC-F-E.3 (motor de sync local↔Neon) CERRADA — el criterio verificado
  en DOS planos: la prueba de aceptación S1–S9 con DOS réplicas y red
  simulada intermitente Y la corrida operativa REAL contra el Neon del
  territorio (rustls + SCRAM-SHA-256, ida y vuelta de escrituras y
  limpieza; la prueba ignorada `neon_real` que la produce queda en el
  repo, credencial por entorno — directriz 2):**
  - `src-tauri/orquestacion/src/sync.rs` — **EL MOTOR**: los tres canales
    del diseño + adjuntos, cada uno en ambas direcciones, con la corrida
    trazada en `sync.corridas` (abierta ANTES de conectar el remoto: la
    red caída ES un resultado de la corrida, no su ausencia).
    **Gestión** por outbox/tombstones del esquema E.2: push de lo
    pendiente y pull por **marca de agua de `seq`** (el refinamiento
    multi-réplica: con TRES PC por territorio, marcar la copia de Neon
    como «drenada» dejaría ciego al tercer PC — la copia ya servida para
    A es la que C aún no vio; los marcadores del extremo jamás se
    compactan), fusión LWW por (marca, equipo) con desempate
    determinista — el MISMO resultado en cualquier réplica, sin orden de
    llegada — y el perdedor archivado en `sync.conflictos` con ambas
    filas y COPIADO al otro lado por el pull (idempotente por uuid: el
    usuario lo ve en SU PC, E.4); el eco muere en la comparación.
    **Controlobra** por marca de agua sobre `updated_at` con la guarda
    por `rev` del pin (upsert con ON CONFLICT condicional y pre-lectura
    para el conteo honesto; `lineas_cert` por la marca de SU
    certificación, la forma exacta del `cambiosDesde` del original).
    **Catálogo precons** por diff-pull con los cinco estados espejados de
    `@suite/sync` — hallazgo documentado: las migraciones del pin NO
    crean las tablas del catálogo (nacen con la carga de E.5), el canal
    reporta «sin-base» (42P01) hasta entonces. **Adjuntos**: subida
    firmada (SHA-1, el algoritmo que la API de Cloudinary exige) y
    reescritura de la URL como escritura NORMAL — captura activa: la
    reescritura viaja por el canal de gestión a todo el territorio;
    idempotente por URL (la segunda corrida sube CERO). Compactación del
    outbox LOCAL solamente (90 días, conservando la versión más nueva).
  - `src-tauri/orquestacion/src/{scram,sha1,tls,http}.rs` — **la pila de
    conexión y criptografía**: SCRAM-SHA-256 (RFC 5802/7677 — Neon
    autentica por SASL, no en claro) con base64/HMAC/PBKDF2 a mano y
    vectores NIST/RFC + verificación interopera con hashlib; SHA-1 a mano
    (FIPS 180-4) SOLO como algoritmo de firma que Cloudinary exige;
    `rustls` (feature `ring` — aws-lc-rs descartado por cmake) con las
    raíces Mozilla como **la ÚNICA dependencia externa del crate** (la
    excepción consciente de ADR-0005: la criptografía VIVA con auditoría
    continua no se escribe a mano; los algoritmos congelados sí); y el
    HTTP mínimo (con chunked) para la subida de adjuntos.
  - `src-tauri/orquestacion/src/protocolo_pg.rs` — **el transporte al
    extremo remoto**: el flujo TCP/TLS (SSLRequest + apretón rustls),
    los brazos SASL del handshake con el intercambio SCRAM completo
    (incluida la verificación de la firma del servidor) y
    `analizar_dsn_remoto` — el DSN del sync SIN la guarda anti-Neon (el
    sync ES el «camino propio» que la guarda de ADR-0002 anunciaba), con
    `sslmode` parseado y TLS siempre verificado.
  - `src-tauri/orquestacion/src/lib.rs` — **el arranque instala el
    esquema sync** (paso 2b, tras la semilla: la base del perfil es
    nuestra runtime — ADR-0004) con camino rápido para arranques
    repetidos (dos consultas en vez del DDL) y bandera `esquema_sync`
    para las pruebas que no necesitan base. La restauración del respaldo
    (D.3) apaga la captura en su transacción: lo restaurado viene del
    respaldo del propio territorio, no queda «pendiente de sincronizar».
  - `src-tauri/orquestacion/tests/sync.rs` — **EL CRITERIO, ejecutable
    (S1–S9)**: dos clústeres efímeros — A con la SUITE REAL arriba (el
    flujo D.4 completo: usuario de gestión, login, obra, FOTO) y B de
    territorio remoto. Ida (las escrituras de la suite viajan) · vuelta
    (la escritura del «otro PC» llega) · conflicto LWW real (gana la
    marca mayor en AMBOS lados con el perdedor archivado CON SU VALOR en
    los dos) · recuperación (reescribir al perdedor gana por ser la más
    nueva) · tombstones bidireccionales · controlobra ida y vuelta ·
    catálogo · adjuntos (sube UNA vez, la segunda corrida CERO) · y la
    RED INTERMITENTE: `pg_ctl stop` del clúster B — la corrida falla con
    diagnóstico, NADA queda a medias, y el rearme converge todo.
  - Regresión: **101/101** (76 unitarias + 12 suites de integración),
    clippy 0 avisos, rustfmt limpio. CI: el job `build` suma el paso del
    criterio (`--test sync`); la higiene vigila los 7 canónicos nuevos.


- **PC-F-E.2 (infra Neon del territorio) CERRADA — el criterio verificado
  en DOS planos: la prueba de aceptación de la CI contra un territorio
  recién nacido Y la corrida REAL contra el proyecto Neon
  `isla-juventud-db` (11/11 migraciones del pin, esquema sync completo,
  verificación de contrato en verde e idempotencia demostrada; la
  credencial vive solo en el canal privado — directriz 2):**
  - `src-tauri/orquestacion/src/sync_esquema.sql` — **el diseño de E.1 §5
    en SQL concreto** (la fuente única: el mismo archivo lo instala el
    motor Rust por `include_str!` y el bootstrap de Neon): el esquema
    `sync` completo (estado, outbox con `seq` monotónico para la marca de
    agua del pull — inmune al sesgo de reloj entre PC, tombstones,
    conflictos, corridas, adjuntos_pendientes) y la función de captura
    con sus 35 disparadores (33 tablas de gestión + 2 de identidad). La
    semántica de «lo pendiente»: el disparador BORRA antes de escribir —
    el outbox guarda el estado ACTUAL por fila (un UPDATE sustituye el
    pendiente previo, un DELETE retira su upsert y deja el tombstone, un
    re-INSERT resucita la fila retirando el tombstone). La identidad del
    escritor por capas (variable de sesión del motor → valor almacenado)
    con fail-closed: sin identidad, RAISE con mensaje accionable.
  - `src-tauri/orquestacion/src/sync_esquema.rs` — **el instalador y la
    puerta de consulta** por el protocolo del motor: aplica el esquema,
    escribe la identidad con ON CONFLICT DO NOTHING (re-preparar JAMÁS
    re-identifica una base) y devuelve el resumen verificable del
    catálogo. La prueba de hoy y el motor de E.3 comparten las mismas
    puertas.
  - `src-tauri/orquestacion/tests/sync_esquema.rs` — **EL CRITERIO,
    ejecutable (V1–V9)**: contra la base de un territorio recién nacido
    por el arranque real de la fase D — instalación 35/6, sin captura
    retroactiva, alta → fila completa JSONB + equipo, update →
    sustitución de lo pendiente, delete → tombstone, re-insert →
    resurrección, el motor escribe sin eco (`SET LOCAL
    sync.captura='off'`), la identidad de plataforma captura con su
    nombre calificado y re-instalar no duplica nada ni cambia la
    identidad.
  - `scripts/neon-bootstrap.mjs` — **el bootstrap del territorio
    remoto** (el camino del operador): migraciones del pin por el prisma
    del vendor + esquema sync (el MISMO archivo) + identidad +
    verificación por CONTRATO (bloque DO con las cuentas del diseño —
    cualquier descuadre revienta con el detalle). Deriva el endpoint
    DIRECTO si la URL trae el «-pooler» (el pooler transaccional rompe
    los bloqueos de `prisma migrate deploy` y el DDL) y registra la URL
    SIN credenciales. Con `--prueba` corre todo el camino contra un PG
    efímero local — el paso nuevo de la CI, sin red ni credencial.
  - `perfiles.rs` **al formato v2**: la identidad de EQUIPO de la
    instalación en la raíz del registro (el desempate LWW de E.1 §1 —
    se genera UNA vez: /dev/urandom en POSIX, mezcla SHA-256 donde no
    exista) y las opciones de adjuntos en la nube por perfil
    (`adjuntos_nube` — **false por omisión: la nube jamás se pide por
    defecto** — y `cloudinary` con los tres valores o nada, más
    `vincular_nube_adjuntos` con validación). La migración v1→v2 es en
    memoria con normalización a la versión actual (una v1 leída se
    guarda como v2 — conservar la versión vieja habría regenerado la
    identidad en cada carga). La UI que edita estas piezas llega con
    E.4; mientras tanto, perfiles.json a mano (0600, misma forma).


- **PC-F-E.1 (diseño fino de sincronización por módulo) CERRADA — el
  criterio de la sección cumplido: el diseño quedó APROBADO por el
  orquestador (las tres decisiones de fondo resueltas con sus
  recomendaciones) antes de escribir el motor (que es PC-F-E.3). Sección de
  DISEÑO: cero código nuevo, cero cambios al pin:**
  - `docs/adr/ADR-0005-motor-sync-territorial.md` — **la decisión de
    fondo**: motor de sync en el crate de orquestación (Rust) con los
    CONTRATOS de `@suite/sync` espejados 1:1 (los adaptadores del paquete
    del pin son navegador-shaped — Dexie/fetch — y para un sync
    servidor-a-servidor habría que escribirlos nuevos igual); topología
    dual-primaria por territorio con resolución LWW y archivo de
    conflictos; gestión por diferencial capturado por trigger; adjuntos
    por réplica en segundo plano. Con la excepción consciente a «std
    puro» registrada: **`rustls`** como ÚNICA dependencia nueva del crate
    (TLS exigido por Neon; TLS no se escribe a mano — la frontera con el
    SHA-256 a mano de D.3, que sí es un algoritmo congelado).
  - `docs/planificacion/diseno-sync-territorial.md` — **el diseño fino por
    módulo** (12 secciones): la topología de dos réplicas por territorio
    con las DOS capas de sync separadas (la cliente↔servidor local del
    pin NO se toca; el motor añade solo el tramo PG local ↔ Neon); el
    conjunto de sincronización con el porqué de cada exclusión; **precons**
    por diff-pull con sus cinco estados (sin conflictos por construcción);
    **controlobra con CERO piezas nuevas** (hallazgo del diseño: el
    esquema del pin ya trae `rev`/`deleted`/`sync_log` — marca de agua +
    LWW por `rev`, idempotencia sin `op_id`); **gestión — la pieza
    nueva** — con el esquema `sync` completo en SQL (outbox con fila
    completa, tombstones, conflictos con ambas filas, corridas), los
    triggers de captura, la fusión LWW por (marca, equipo) con desempate
    determinista y el sesgo de reloj tratado honesto (marcas futuras
    visibles + el archivo de conflictos como red de seguridad);
    **adjuntos** con la cola de réplica y la reescritura de URL
    idempotente por `public_id` (cierra la decisión diferida de D.4); la
    semántica transversal (ventanas de corte, trazas auditable, orden FK
    por el Kahn de D.3, seguridad del perfil); la tabla de trazabilidad
    con `@suite/sync` pieza por pieza; qué construye E.2/E.3/E.4/E.5; y el
    diseño de la prueba del criterio E.3 (dos clústeres efímeros, ida y
    vuelta, red intermitente, conflicto LWW real, tombstones).


- **PC-F-D.4 (adaptador local de adjuntos) CERRADA — el criterio de la
  sección verificado: con red cortada, el alta de obra con foto funciona
  y el adjunto queda local (flujo real contra la suite del pin: login de
  gestión → obra → foto, byte a byte). La Fase PC-F-D queda COMPLETA
  (D.1–D.4, hito M4):**
  - `overlays/adjuntos-locales/` — **el segundo overlay del repo (el
    primero que AÑADE archivos al vendor) y el almacén local de
    adjuntos**: `cloudinary.ts` pasa a ser un DESPACHADOR (el original va
    íntegro a `cloudinary-remoto.ts`; en modo local delega en
    `almacen-local.ts` — las 10 rutas del pin que suben/borran adjuntos
    NO cambian ni una línea: importan las mismas firmas); el adaptador
    escribe archivos con nombre canónico `<32hex>.<ext>` y URL relativa
    `/gestion/api/adjuntos/archivo/<nombre>`; el extremo local
    (`gestion/api/adjuntos/archivo`) sube por multipart con la FORMA de
    respuesta de Cloudinary (`{secure_url, public_id, bytes}` — los 6
    formularios de anexos del expediente parsean lo mismo que parseaban)
    y sirve el archivo con sesión; la librería del cliente
    (`subida-directa.ts`) SONDEA el modo por HTTP (local → el MISMO XHR
    con progreso real al endpoint local; web → el flujo firmado del pin,
    intacto); `validar-url-anexo.ts` acepta la URL local en modo local Y
    la de Cloudinary SIEMPRE (los respaldos restaurados de producción
    traen URLs de la nube). Sin `CONSTRUHUB_ADJUNTOS_DIR`, el
    comportamiento de la PWA no cambia en absoluto.
  - `sidecar/sidecar.mjs` — **el almacén por territorio**: fija
    `CONSTRUHUB_ADJUNTOS_DIR = <config>/adjuntos/<territorio>` (el nombre
    sale de la MISMA URL de la base — el aislamiento de ADR-0003 aplicado
    a los archivos, igual que la base de datos).
  - `src-tauri/orquestacion/tests/adjuntos.rs` +
    `tests/auxiliares/sembrar-usuario-gestion.mjs` — **EL CRITERIO,
    ejecutable**: siembra del primer usuario de gestión (PIN con la
    bcryptjs del vendor, INSERT por el prisma del vendor), login legado
    real (cookie — el servidor del pin verifica el hash), alta de obra,
    FOTO por multipart → 201 con URL del almacén local (jamás Cloudinary:
    el artefacto no trae credenciales de la nube), el adjunto SIRVE byte
    a byte (con decodificación de la codificación por bloques de HTTP que
    el servidor usa para los binarios), el archivo vive en la carpeta del
    TERRITORIO de la configuración, y el flujo DIRECTO del cliente
    (anexos del expediente) verifica su sondeo de modo y su subida con la
    forma de Cloudinary.
  - `scripts/build.mjs` — la reversión del vendor suma `git clean -fdq`
    (este overlay AÑADE archivos: `git checkout` solo no los retira) con
    la limpieza del resto `.claude/` del entorno del agente; la higiene
    de la CI vigila el overlay completo (sus plantillas incluidas —
    primera vez que los overlays son superficie canónica).
  - La subida OPCIONAL a Cloudinary («solo si el perfil lo pide y hay
    red») queda documentada como decisión del orquestador
    (`ESTADO-ACTUAL.md`, pendientes): el modo remoto del pin está íntegro
    y despachable; las credenciales, si se piden, viven en la config
    local del usuario.


- **PC-F-D.3 (respaldo/restauración por territorio) CERRADA — el criterio
  de la sección verificado: respaldo → restaurar → contar, 5/5 ciclos
  exitosos en pruebas (el patrón F-0.3 del original aplicado a la base
  local del perfil):**
  - `src-tauri/orquestacion/src/respaldo.rs` — **el volcado del dato del
    territorio a UN archivo con SHA-256 y su restauración verificada**:
    `respaldar` vuelca TODAS las tablas de datos (las BASE TABLE del
    territorio, sin `_prisma_migrations` — el esquema lo recrea D.1 con
    las migraciones del pin) por `COPY … TO STDOUT` en formato texto (el
    volcado canónico de PG: el MISMO servidor serializa y deserializa —
    tipos, NULL como \N, escapes) con conteo cruzado de cada tabla (las
    líneas del cliente contra el «COPY n» del servidor), archivo atómico
    con permiso de usuario (0600: el dato trae correos y hashes) y SHA-256
    al pie; `restaurar` verifica el SHA del archivo ANTES de tocar la base
    y en UNA TRANSACCIÓN hace TRUNCATE del conjunto + COPY de cada tabla
    en ORDEN TOPOLÓGICO de sus FK (la referenciada antes que la que la
    referencia — computado del propio catálogo de PG por Kahn, con rechazo
    explícito de ciclos) + setval de las secuencias (el pin no trae
    ninguna — verificado; la pieza viaja lista) — o entra el respaldo
    entero o no entra nada. `verificar`/`listar`/`contar_filas` completan
    la superficie: la página y la prueba de aceptación usan las MISMAS
    puertas.
  - `src-tauri/orquestacion/src/sha256.rs` — **SHA-256 a mano (FIPS
    180-4), std puro**: el resumen se necesita en los DOS extremos (crear
    y restaurar) dentro del propio paso del motor; los vectores de NIST
    fijan que la implementación es exacta (vacío, «abc», el vector de dos
    bloques y el borde de 64 bytes exactos).
  - `src-tauri/orquestacion/src/protocolo_pg.rs` — **el cliente del
    protocolo gana el modo COPY** (`copiar_a`/`copiar_desde`: CopyOut/
    CopyInResponse, CopyData por fila, CopyDone, el «COPY n» del
    CommandComplete con su NUL terminador — lección cobrada por la primera
    corrida de la prueba) y un tope de mensaje propio para el volcado
    (64 MiB). La línea de binarios pineada de PG NO trae `pg_dump`
    (verificado en el espique de B.3): el respaldo vive AQUÍ o no existe.
  - `src-tauri/orquestacion/tests/respaldo.rs` — **EL CRITERIO,
    ejecutable**: CINCO ciclos completos, cada uno con un territorio
    recién nacido cuya contraseña aleatoria de D.2 es el marcador de
    fidelidad — respaldo (52 tablas, SHA-256) → restauración SOBRE el
    dato del ciclo anterior en una base destino fija (el REEMPLAZO queda
    probado con dato real, no con base limpia) → conteos IDÉNTICOS tabla
    por tabla → e INICIO DE SESIÓN con la contraseña del ciclo (200: el
    hash respaldado y restaurado sigue autenticando contra la suite real
    del pin). Los cinco archivos del disco verifican su SHA.
  - `src-tauri/paginas/respaldo/` + comandos IPC — **la página del
    respaldo** (menú «Respaldo…»): el estado actual del dato (conteo por
    tabla), la creación de respaldos con su SHA recortado y la lista de
    archivos con restauración de DOS clics (la confirmación vive en el
    propio botón, sin diálogos del navegador); los archivos corruptos se
    pintan con su error y NO se restauran. Tras restaurar, las
    credenciales vigentes son las del momento del respaldo — el comando
    marca la semilla local como mostrada para no enseñar contraseñas
    muertas.
  - CI: el job `build` suma el paso del criterio (`--test respaldo`); la
    higiene suma los canónicos nuevos (respaldo.rs, sha256.rs, su prueba
    y la página).

- **PC-F-D.2 (semilla inicial del territorio) CERRADA — la decisión era del
  orquestador y quedó tomada: ARRANQUE VACÍO (opción a). La base de cada
  territorio nace con las migraciones del original y SIN dato de producción
  alguno; los datos reales llegarán por la sincronización territorial
  (PC-F-E). La opción elegida ejecuta y se verifica con conteos:**
  - `src-tauri/orquestacion/src/semilla.rs` — **el paso de la secuencia que
    siembra al ADMINISTRADOR inicial si la base del territorio está vacía**
    (capa de pegamento, sin tocar el original): cuenta los usuarios de la
    MISMA tabla que Better Auth lee (`plataforma_user`); si ya hay
    (segundo arranque, base restaurada…), no se siembra NADA — la
    idempotencia se decide contra la verdad de la base, no contra un
    marcador (la lección de D.1); si está vacía, llama al generador
    (`node sidecar/semilla.mjs --generar`) y ejecuta los INSERT del usuario
    y su cuenta credential EN TRANSACCIÓN por el cliente mínimo del
    protocolo (or quedan los dos o ninguno), con la MISMA forma que siembra
    el e2e del original (`e2e/seed.ts`: rol ADMIN + providerId
    «credential») y re-verificación con CONTEOS (1 usuario + 1 cuenta —
    la línea del registro es la evidencia del criterio). La entrega al
    usuario es POR PANTALLA (como fijó la decisión): la cáscara, tras
    SIDECAR_LISTO, mira el flag `mostrada` del registro local y abre la
    página de credenciales; el botón «Entrar a la suite» la marca.
  - `sidecar/semilla.mjs` — **el generador de credenciales** (Node: la
    aleatoriedad criptográfica y el scrypt de Better Auth viven de serie en
    el motor del sidecar — ADR-0002): contraseña legible de 4 grupos de 4
    caracteres de un alfabeto sin ambiguos (≈79 bits), hash en el formato
    EXACTO del better-auth del pin (1.7.30 → `@better-auth/utils` 0.5.2:
    scrypt N=16384 r=16 p=1 dkLen=64, password normalizada NFKC, salt hex
    de 16 bytes, «salt:clave» en hex) y el registro local por territorio
    `semilla-<base>.json` (correo + contraseña + flag `mostrada`) con
    escritura atómica y permisos de solo-lectura del usuario (0600) — el
    MISMO patrón de secretos.json y perfiles.json. La contraseña NO viaja
    por stdout (contrato de UNA línea JSON con correo/nombre/hash/ids) ni
    jamás al registro del arranque (directriz 2).
  - `src-tauri/orquestacion/src/protocolo_pg.rs` — **el cliente mínimo del
    protocolo de PostgreSQL, extraído de migraciones a módulo compartido**
    (dos consumidores desde hoy — migraciones y semilla; el tercero será el
    respaldo de D.3): mismo código probado de D.1, ahora con el
    entrecomillado de LITERALES para los INSERT. Cero dependencias nuevas:
    el crate del motor sigue std puro.
  - `src-tauri/orquestacion/tests/semilla.rs` — **el criterio de la
    sección, ejecutable**: V1 el primer arranque siembra con CONTEOS en el
    registro; V2 la prueba INICIA SESIÓN contra la suite real del pin con
    las credenciales sembradas (POST /api/auth/sign-in/email → 200 +
    cookie; get-session resuelve; /panel saluda al «Administrador») — la
    demostración de punta a punta de que el hash replica el formato del
    pin: si no lo replicara, el ingreso fallaría; V3 el segundo arranque no
    siembra nada (la base ya tenía usuarios: 1) y las credenciales del
    usuario se CONSERVAN (no se regeneran); V4 salud 200 y cierre limpio
    (código 0) en ambos arranques; V5 directriz 2: la contraseña barrida
    del registro de ambos arranques — vive solo en el archivo 0600.
    (Nueva ayuda `pedido_http` en tests/comun: HTTP a mano con cookies,
    std puro.)
  - `src-tauri/paginas/credenciales/` — **la página de la entrega por
    pantalla** (HTML+CSS+JS estáticos, CSP 'self', español de Cuba): pinta
    correo y contraseña con botones de copiado (portapapeles local con
    repliegue a selección manual), explica dónde vive el archivo y su
    permiso, y su botón «Entrar a la suite» marca la entrega
    (`semilla_mostrada`) y navega al runtime (`runtime_navegar`).
  - Cáscara: comandos IPC nuevos `semilla_leer` / `semilla_mostrada` /
    `runtime_navegar` (con la MISMA guarda de origen local que sus hermanos:
    la suite servida en 127.0.0.1 no los puede invocar), el fallo del motor
    `Fallo::Semilla` con su `Display` y su mapeo a la página general de
    arranque (C.4), y la secuencia del arranque con el paso nuevo: PG →
    base del territorio (D.1) → **semilla (D.2)** → sidecar →
    SIDECAR_LISTO — con la página de credenciales ANTES que la suite
    cuando hay entrega pendiente.
  - CI: el job `build` suma el paso «Semilla inicial — arranque vacío,
    admin sembrado e ingreso verificado con conteos (criterio PC-F-D.2)»
    (`--test semilla`); la higiene suma los archivos canónicos nuevos
    (módulos del motor, generador, página de credenciales y la prueba) y
    ahora vigila también los módulos del sidecar.

- **PC-F-D.1 (primer arranque por perfil con migraciones idempotentes)
  CERRADA — el criterio de la sección verificado: el segundo arranque no
  re-aplica nada; bitácora con evidencia:**
  - `src-tauri/orquestacion/src/migraciones.rs` — **la preparación de la
    base del TERRITORIO en el MOTOR (std puro, como perfiles y diagnóstico)**:
    (1) CREA la base del perfil si falta — `CREATE DATABASE` contra la base
    de mantenimiento, con el 42P04 (duplicate_database) tratado como «ya
    existía»; (2) consulta la tabla `_prisma_migrations` de la base (la
    verdad única que el propio prisma deja) y la compara con las
    migraciones que trae el VENDOR del pin (ADR-0004: el original es el
    dueño único de las migraciones, este repo jamás las bifurca); (3)
    lanza `pnpm exec prisma migrate deploy` SOLO si falta alguna y
    re-verifica que la base quedó al día. La decisión de «qué ya está
    hecho» vive en la BASE, no en un marcador junto a perfiles.json: un
    marcador puede quedar viejo (base borrada, clúster reiniciado, pin
    movido); la base no miente. Incluye el analizador DSN
    (usuario/contraseña opcional/base, %XX decodificado como libpq y
    guarda anti-Neon delegada al analizador del motor) y el
    entrecomillado canónico de PG para el CREATE (nombres con comillas o
    espacios llegan íntegros; >63 bytes se rechaza antes de que PG
    trunque silenciosamente).
  - **El cliente mínimo del protocolo de PostgreSQL (std puro — la
    decisión de la sección)**: crear la base exige hablar con el servidor
    ANTES de que exista base alguna sobre la que correr prisma, y la línea
    de binarios pineada en B.3 NO trae `createdb` ni `psql` (verificado
    en el espique de la sección). El protocolo necesario cabe en tres
    mensajes — arranque (trust o contraseña en claro), consulta simple
    (Query/ErrorResponse/DataRow/CommandComplete/ReadyForQuery) y
    terminación — mismo canon que el mini-JSON de perfiles: cero
    dependencias nuevas (el mínimo privilegio de C.1 se mantiene).
    Lecciones del espique aplicadas: tras un ErrorResponse se sigue
    leyendo hasta ReadyForQuery ANTES de devolver el error (la conexión
    queda en reposo para la consulta siguiente); md5 y SCRAM se rechazan
    con diagnóstico claro (el modelo del escritorio es confianza local —
    ADR-0002, clúster de B.3).
  - `Fallo::PreparacionBase` — el fallo nuevo del motor (crear/leer/dejar
    al día la base del territorio falló) con diagnóstico íntegro en
    español, mapeado a la página general de arranque del diagnóstico de
    C.4 (la guía específica de la base queda para el fallo TCP, que es el
    que el usuario puede resolver solo). El paso de migraciones de C.2
    se reemplaza por `migraciones::preparar` — la secuencia queda
    PG → base del territorio → sidecar; el flag de pruebas `migraciones`
    sigue apagando el paso para el contrato del sidecar.
  - **Pruebas (directriz 3):** 9 unitarias del módulo (DSN completo y por
    defecto, rechazos Neon/camino profundo/%XX roto, entrecomillado con
    límites de PG, DataRow con NULL, ErrorResponse, listado de migraciones
    con la forma del vendor y su rechazo sin árbol) + `tests/migraciones.rs`
    (**EL CRITERIO, ejecutable**): la base «isla_juventud» NO existe al
    empezar; el PRIMER arranque la crea y aplica las migraciones del pin
    por primera vez (línea exacta en el registro, con el conteo del
    vendor); el SEGUNDO arranque no re-aplica NADA (la base ya registra
    N/N — la línea del registro lo atestigua con «sin tocar prisma», y ni
    «primera vez» ni re-creación aparecen); ambos arranques sirven la
    suite (salud 200) y cierran limpio. CI: el job `build` suma
    `--test migraciones` tras la conmutación; la higiene `estructura`
    vigila los archivos canónicos nuevos (migraciones.rs,
    tests/migraciones.rs).
- **PC-F-B.3 (PostgreSQL embebido para Windows) CERRADA — con ella el hito
  M2 y la fase PC-F-B quedan completos; el criterio de la sección
  verificado en el runner de Windows de la CI: PG local acepta conexiones
  TCP, con la medición de tamaño y de arranque en frío (y en caliente)
  publicadas:**
  - **`scripts/pg.pin.json` — el pin del artefacto de PG (ADR-0004 aplicado
    a los binarios de la base)**: la línea zonky embedded-postgres
    17.12.0 por Maven Central — URL reproducible + SHA-256 + tamaño exacto
    — la elección y la medición del espique de la sesión 10 hechas pin. Los
    binarios JAMÁS viven en el repo (`.gitignore` §«PG embebido» para el
    destino de desarrollo); la higiene `estructura` valida la forma del pin
    como valida la de `suite.pin.json`.
  - **`scripts/pg-embebido.mjs` — el pegamento que materializa el pin y
    gobierna el clúster (Node pelado, cero dependencias — el canon de la
    fase B)**: descarga con verificación de SHA-256 y tamaño, desempaque
    jar→txz→árbol `bin/ lib/ share/` con repliegues de herramientas (tar /
    7-Zip / unzip), marca `pg-embebido.json` que atestigua el pin
    materializado e **idempotencia de vendor (la segunda corrida no
    descarga)**; `--arrancar`/`--parar` hacen el initdb del clúster en
    `%APPDATA%` (confianza local, UTF8, usuario `suite`) y lo levantan/paran
    con `pg_ctl` (puerto dinámico, escucha solo `127.0.0.1`, parada
    `-m fast` con checkpoint) **sin servicios de Windows ni permisos
    elevados — postgres.exe como proceso ordinario del usuario**; `--prueba`
    corre el criterio completo con TODAS las mediciones. El arranque imprime
    `postgresql://suite@127.0.0.1:<puerto>/postgres` — LA MISMA PUERTA de la
    guarda de PG del motor (C.2): cuando la app integre el clúster, la URL
    entra por la puerta que hoy usan los perfiles (nada del motor cambia).
    Protección de dato ajeno: una carpeta de datos con contenido sin la marca
    del pegamento NO se toca.
  - **Job `pg-windows` de la CI (windows-latest)**: la prueba de aceptación
    con las rutas de producto reales (%LOCALAPPDATA% para binarios, %APPDATA%
    para el clúster) y sin elevación: materialización reproducible +
    idempotencia + initdb en frío medido + 5/5 conexiones TCP aceptadas (+
    `pg_isready`) + parada limpia sin huérfanos + arranque en caliente
    medido + tamaño real en disco — la tabla que la bitácora de la sesión 11
    copia como evidencia del criterio.
- **PC-F-C.5 (vista «Novedades») cerrada — con ella el hito M3 y la fase
  PC-F-C quedan verificados; el criterio de la sección verificado: el
  CHANGELOG del repo se muestra dentro de la app:**
  - `src-tauri/orquestacion/src/novedades.rs` — **el analizador
    Keep-a-Changelog del CHANGELOG en el MOTOR (std puro, como perfiles y
    diagnóstico)**: versiones (identificador + fecha opcional) con sus
    secciones («Agregado», «Cambiado», …) y entradas ya despojadas de la
    decoración de Markdown (negritas, código, enlaces → su texto), las
    subviñetas unidas a su entrada madre, las referencias de enlaces del
    pie ignoradas y el preámbulo fuera del historial. **La DECISIÓN DE
    EMPAQUETADO de la sección: el CHANGELOG llega al binario incrustado
    por `include_str!` en compilación** — una sola fuente de la verdad
    (el archivo del repo), idéntica en desarrollo e instalador, sin leer
    disco a tiempo de ejecución; mover o renombrar el archivo revienta la
    COMPILACIÓN, no la pantalla del usuario (la lección D5 de la sesión 9,
    aplicada al historial). Las opciones descartadas y el porqué quedan
    documentadas en el módulo (copia en `frontendDist`: dos fuentes
    condenadas a derivar; `bundle.resources`: solo existe instalado).
  - **El MENÚ nativo «Novedades…» — junto a «Territorios…» — abre la
    página local `paginas/novedades/`** (estática, CSP 'self', cero
    inline, español de Cuba — el canon de las hermanas): tarjetas de
    versión con la más reciente primero («Sin publicar» con banda ámbar
    plena: es la vigente), sección a sección con sus entradas, y «Volver
    a la suite» sin reiniciar nada (`runtime_url`, el patrón de
    territorios). El comando IPC `novedades_leer` (`comandos.rs`, con la
    guarda de origen local de C.3 — la suite servida no lo invoca)
    traduce el análisis del motor a la página. La forma es la del patrón
    `changelog.ts` del módulo Control de Obra del ORIGINAL (referencia de
    forma exigida por el plan, consultado en solo-lectura al SHA del pin)
    — reimplementada local: ADR-0004, el original no se toca.
  - **Pruebas (directriz 3):** 9 unitarias del analizador en el motor
    (fecha con em-dash, guion y dos puntos; subviñetas y continuaciones
    unidas a su entrada; decoración despojada; referencias del pie fuera;
    preámbulo sin versión; orden del archivo; vacío sin versiones — más
    las DOS sobre el CHANGELOG real del repo: pintable y despojado) +
    `tests/novedades.rs` (**EL CRITERIO, la cadena completa**): N1 el
    binario lleva el CHANGELOG del repo BYTE A BYTE · N2 el historial es
    pintable por la puerta pública · N3 la página y sus recursos existen
    en el árbol de assets · N4 el menú «Novedades…» enlaza la página ·
    N5 el comando está registrado — cero requisitos de entorno (ni
    Node, ni PG: solo archivos del repo). CI: `rust` suma `--test
    novedades`; la higiene `estructura` vigila los archivos canónicos
    nuevos (novedades.rs, tests/novedades.rs, las tres piezas de la
    página).
- **PC-F-C.4 (páginas de estado y diagnóstico) cerrada — el criterio de la
  sección verificado: cada fallo inyectado en pruebas muestra SU página:**
  - `src-tauri/orquestacion/src/diagnostico.rs` — **el mapeo «fallo →
    página» del MOTOR (std puro, como perfiles de C.3)**: la base
    inalcanzable → página de la base con su guía; el registro de perfiles
    dañado → página de perfiles con la ruta del archivo; el resto de fallos
    de la orquestación → página general de arranque con el diagnóstico
    íntegro (`Display` del motor, ya enmudecido); la muerte tras listo →
    página del runtime muerto. `Fallo::Cancelado` no tiene página: es un
    apagado pedido a propósito (ventana cerrada o territorio conmutado).
    El armado del diagnóstico (título, detalle, código, registro reciente,
    territorio) también vive aquí — la cáscara solo guarda y navega.
  - **La cáscara convierte sus `eprintln!` de fallo en páginas**: al fallar
    el registro de perfiles o el arranque del runtime, guarda el diagnóstico
    en su estado y navega a la página que el mapeo indica; el comando IPC
    `diagnostico_leer` (con la misma guarda de origen local de C.3 — la
    suite servida no lo invoca) se lo entrega a la página. **Vigía de
    muerte**: tras quedar listo, un hilo vigila el runtime (la señal de
    `esperar_muerte` de C.2, sondeada sin sostener el candado) y a la
    muerte NO intencional —distinguida del apagado pedido por la
    cancelación que SIEMPRE precede al `detener`— pinta la página del
    runtime muerto con el código de salida y las últimas 40 líneas del
    registro en anillo. La página de arranque muestra ahora el TERRITORIO
    que arranca (deuda de la sesión 8 saldada con el comando existente
    `perfiles_listar`: cero comandos nuevos por esa línea).
  - **Cuatro páginas locales hermanas de `paginas/arranque/`** (estáticas,
    CSP `'self'`, cero inline, español de Cuba): `fallo-arranque`,
    `fallo-base`, `fallo-perfiles` y `fallo-muerte` — cada una con su guía
    específica (la de perfiles explica que las obras NO viven en
    perfiles.json), el diagnóstico íntegro del motor y el botón
    «Reintentar el arranque» (el MISMO camino de conmutación de C.3). El
    CSS y el JS son COMPARTIDOS (`paginas/comun/`): una sola verdad para
    las cuatro superficies.
  - **Pruebas (directriz 3):** 7 unitarias del mapeo en el motor (cada
    `Fallo` a su página, la cancelación sin página, los `FalloPerfiles` a la
    suya, caminos con la forma de las hermanas, los tres armados de
    diagnóstico) + `tests/diagnostico.rs` (EL CRITERIO): D1 arranque
    fallido (sidecar real, artefacto inexistente) → página de arranque ·
    D2 PG caído (puerto muerto) → página de la base · D3 perfiles dañados
    (registro corrupto) → página de perfiles con la ruta · D4 runtime
    muerto tras listo (sidecar falso + `esperar_muerte` observa el código
    3) → página de la muerte con su registro · D5 las cuatro páginas y sus
    recursos compartidos EXISTEN en el árbol de assets (mover una página
    sin actualizar el mapeo revienta la prueba, no la pantalla del
    usuario). CI: `rust` suma `--test diagnostico` (Node y archivos, nada
    más); la higiene `estructura` vigila los archivos canónicos nuevos.
- **PC-F-C.3 (perfiles territoriales) cerrada — el criterio de la sección
  verificado: alta del segundo territorio («Cayo Largo del Sur») por DATOS,
  sin cambios de código, con conmutación entre bases aisladas por
  territorio:**
  - `src-tauri/orquestacion/src/perfiles.rs` — **el modelo territorial de
    ADR-0003 como registro local**: `perfiles.json` junto a `secretos.json`
    en la configuración del usuario (mismo directorio que B.4 y misma puerta
    de pruebas `CONSTRUHUB_CONFIG_DIR`), con alta que activa, activación
    pura (conmutación de apuntador), validación de la URL de la base con
    la MISMA guarda anti-Neon del motor (ADR-0002) y endpoint Neon opcional
    por perfil (la credencial del sync futuro vive solo ahí — directriz 2).
    Lector/escritor JSON mínimo A MANO (~200 líneas, con sustitutos UTF-16
    y escapes, probado): el motor sigue std puro — cero dependencias
    nuevas; la escritura es atómica (tmp + rename, 0600, patrón de
    `configuracion.mjs`).
  - **La cáscara sustituye la puerta interina `CONSTRUHUB_PG_URL`**: el
    arranque lee SIEMPRE del disco el perfil activo de `perfiles.json`
    (`conmutar`: detener el runtime actual → cancelar y unir su hilo →
    arrancar con la URL del perfil activo — la conmutación de territorio es
    un REINICIO del runtime, no un intercambio en caliente). Sin perfiles:
    el **asistente de primer uso** (`paginas/asistente/`) da de alta el
    territorio inicial con «Isla de la Juventud» predeterminado; el MENÚ
    nativo «Territorios…» abre la página de perfiles con la suite servida o
    no, y «Volver a la suite» regresa al runtime vivo.
  - `src-tauri/src/comandos.rs` — **comandos IPC con guarda de origen
    local** (`perfiles_listar/alta/activar`, `runtime_conmutar`,
    `runtime_url`): solo las páginas locales de la cáscara los invocan — la
    suite servida en 127.0.0.1 no manipula territorios (mínimo privilegio,
    permiso a permiso). `withGlobalTauri` + `ipc:`/`ipc.localhost` en la
    CSP del `tauri.conf.json` para el puente de las páginas estáticas; la
    URL de la base se muestra enmudecida en las páginas. `serde` declarado
    explícito en la cáscara: ya vivía en el grafo por Tauri (el lock solo
    suma una línea, cero crates nuevos).
  - **Pruebas (directriz 3), en el crate del motor junto a las de C.2:**
    13 unitarias de perfiles (JSON ida y vuelta, sustitutos, slug con
    acentos, ids únicos, validaciones con las guardas del motor, altas
    inválidas no tocan el registro, persistencia, corrupto, apuntador
    huérfano, puerta de configuración) + `tests/perfiles.rs` (la capa de
    DATOS del criterio: primer uso → alta Isla → alta segundo territorio por
    la MISMA API → conmutación de ida y vuelta → registro dañado con
    diagnóstico) + `tests/conmutacion.rs` (**el CRITERIO con runtime
    real**: dos clústeres efímeros aislados por territorio, arranque contra
    la base de la Isla → salud 200 → cierre limpio 0 → alta de «Cayo Largo
    del Sur» por datos → releída del activo → arranque contra SU base →
    salud 200 → cierre limpio — verificado en local, 4.97 s, y en la CI).
    CI: `rust` suma `--test perfiles` (Rust pelado); `build` suma la
    conmutación tras el ciclo de vida (artefacto real del pin).
- **PC-F-C.2 (orquestación Rust del runtime) cerrada — el criterio de la
  sección verificado: ciclo de vida completo estable en 20 arranques
  consecutivos (34,1 s, 20/20):**
  - `src-tauri/orquestacion/` — **el motor del runtime, crate Rust std puro**
    (cero dependencias externas): ejecuta la secuencia del Plan Maestro
    (PostgreSQL → `migrate deploy` → sidecar → WebView) consumiendo el
    contrato sellado por B.4 — guarda de PostgreSQL con reintentos TCP,
    migraciones idempotentes del vendor (`pnpm exec prisma migrate deploy`,
    dueño único el original hasta PC-F-D.1), lanzamiento de
    `node sidecar/sidecar.mjs --pg-url …` con registro en anillo enmudecido
    (directriz 2), espera de la línea máquina `SIDECAR_LISTO <url>` con tope
    global, vigilancia de la vida del proceso y cancelación externa. Por qué
    crate aparte de la cáscara: se prueba con `cargo test` donde haya Rust y
    Node, sin las librerías de WebView que Tauri 2 exige en Linux.
  - `src-tauri/src/lib.rs` — **el pegamento con la ventana**: el arranque
    corre en un hilo propio mientras la página de arranque de C.1 sigue
    visible; al llegar `SIDECAR_LISTO` la WebView navega a la URL validada
    (solo `http://127.0.0.1:<puerto>` — la CSP no permite otra cosa); al
    cerrar la ventana (`RunEvent::Exit`) el runtime se apaga limpio:
    cancelación del arranque en curso + cierre de la tubería de stdin +
    espera del código 0 (kill solo como último recurso). Puertas
    documentadas de fase: `CONSTRUHUB_RAIZ` (raíz del repo),
    `CONSTRUHUB_PG_URL` (base local — interina hasta los perfiles de C.3 y
    el clúster embebido de B.3).
  - **Contrato del sidecar extendido (sin romper el sellado en B.4):**
    apagado limpio por **cierre de stdin pipeado** (EOF) — la señal que la
    cáscara puede enviar en Windows, donde las señales POSIX no existen, y
    la red de seguridad contra un padre muerto: si la cáscara revienta, el
    SO cierra la tubería y el sidecar se apaga solo (código 0, sin
    huérfanos en puertos del usuario). En terminal (TTY) no se registra:
    Ctrl+C sigue siendo la vía.
  - **Pruebas de la orquestación (directriz 3), vivas en el crate:**
    `tests/contrato-sidecar.rs` — 5 verificaciones del contrato consumido
    (camino feliz y fallo contra el SIDECAR REAL con el artefacto falso
    `auxiliares/artefacto-falso/` inyectado por `CONSTRUHUB_ARTEFACTO`;
    tope, cancelación y muerte tras listo contra el `auxiliares/
    sidecar-falso.mjs` determinista) + 7 unitarias del motor (análisis de
    URL, guarda anti-Neon espejo, enmudecido de claves, puertos). La CI la
    corre en el job `rust` (solo exige Node). `tests/ciclo-vida.rs` — **el
    criterio de la sección, ejecutable**: 20 arranques de la secuencia de
    PRODUCTO completa contra el artefacto real del pin + PG efímero del
    runner, cada uno verificado independiente (salud 200 por HTTP propio,
    cierre limpio código 0, puerto muerto, secretos reutilizados). La CI la
    corre en el job `build` (que ya tiene vendor + artefacto + PG + pnpm);
    el motor es std puro, así que ese job no necesita librerías de WebView.
  - CI: `rust` suma Node 26 + `cargo clippy --workspace` + la prueba de
    contrato; `build` suma el toolchain de Rust + la prueba de ciclo de
    vida. La higiene `estructura` vigila los archivos canónicos del motor.
- **PC-F-C.1 (andamio de la cáscara Tauri 2) cerrada — primer código Rust
  del repo (ADR-0001):**
  - `src-tauri/` con la forma canónica de Tauri 2: binario delgado
    (`src/main.rs` delega en la librería `src/lib.rs`), `build.rs` que
    valida e incrusta la configuración en COMPILACIÓN, y `Cargo.lock`
    sellado (378 paquetes, `tauri 2.13.1` — la mayor de la serie 2).
  - `tauri.conf.json`: ventana «principal» 1440×900 (mínimo 1024×700)
    centrada; **identifier propio del escritorio**
    `cu.reidelalcantara.construchub-suite-pc`; **CSP apretada** a assets
    locales (`'self'`) con `http://127.0.0.1:*` como única salida de red
    (el runtime local de ADR-0002, puerto dinámico de B.4); bundle Windows
    declarado (`nsis`+`msi`, español, bootstraper de WebView2) para que
    PC-F-F solo lo ejecute.
  - Página local estática de **arranque** (`paginas/arranque/`: HTML + CSS +
    logo SVG, sin nada inline ni externo — la CSP y el offline lo exigen):
    la superficie interina de la ventana; PC-F-C.2 la conecta al contrato
    `SIDECAR_LISTO <url>` y PC-F-C.4 suma las páginas de diagnóstico.
  - Iconos de la app (`icons/`: 32, 128, 128@2x e `icon.ico` multi-tamaño),
    mismo diseño que el logo de arranque; generador en el repo
    (`scripts/generar-iconos.py`, herramienta de diseño con Pillow — los
    artefactos se commitean y la CI no necesita Python).
  - CI: job `rust` (ubuntu: `cargo fmt --check` + `cargo clippy -D
    warnings` con las librerías WebView de Tauri 2) y job `rust-windows`
    (`cargo build` en windows-latest, la plataforma del producto — la
    compilación que ADR-0001 comprometía); ecosistema **cargo** de
    dependabot restaurado; la higiene `estructura` vigila los archivos
    canónicos de la cáscara.
- **PC-F-B.5 (humo offline end-to-end) cerrada — la propiedad central del
  proyecto demostrada (ADR-0002):**
  - `scripts/humo-offline.mjs`: monta el runtime local completo
    (PostgreSQL efímero + migraciones del original + usuario sembrado +
    sidecar de B.4) y recorre el flujo del usuario por HTTP — ingresar →
    panel → `/gestion`, `/precons`, `/obra` — con controles negativos
    (guard sin cookie, revocación tras sign-out) y barrido de secretos
    en el registro (directriz 2).
  - La siembra consume el seed e2e DEL ORIGINAL (`e2e/seed.ts`, corrido
    con bun tal como el propio archivo documenta): cero lógica de siembra
    nueva (ADR-0004); las credenciales son fixtures públicos del repo
    original, solo válidos contra la base efímera. La semilla de
    producción sigue siendo decisión abierta de PC-F-D.2.
  - Modo `--red-cortada`: dos sondeos externos independientes (DNS y TCP
    directo) DEBEN fallar antes de correr — la corrida vale como
    evidencia offline solo si el corte es real (aborta si el exterior
    responde). La evidencia plena quedó documentada en la bitácora de la
    sesión 5: 14/14 verificaciones verdes dentro de un namespace de red
    solo-loopback (comando exacto en el encabezado del script).
  - CI: paso «Humo offline end-to-end» en el job `build` (corre el flujo
    con la red del runner) + `oven-sh/setup-bun@v2` para el seed; script
    `humo:offline` en el `package.json`.
  - Hallazgo para PC-F-C: la cookie de sesión del runtime local es
    `plataforma.session_token` (HttpOnly · SameSite=Lax · sin Secure, por
    URL base `http://127.0.0.1`) — la WebView de Tauri la usa tal cual.
- **PC-F-B.4 (sidecar Node) cerrada:**
  - `sidecar/` — el runtime Node del escritorio, convertido de humo a
    producto: `sidecar.mjs` (CLI + API programática `arrancarSidecar()`)
    arranca el artefacto standalone del pin contra una base PostgreSQL local
    por TCP (URL sin «neon.tech» → rama `PrismaPg` ya existente del
    original, ADR-0002/0004), con puerto dinámico, `HOSTNAME=127.0.0.1`
    fijo y guarda de salud con reintentos sobre `/gestion/api/health`.
  - Secretos de sesión al PRIMER arranque en la configuración local del
    usuario (`%APPDATA%` en Windows; equivalente por SO en pruebas):
    `configuracion.mjs` los genera con `crypto.randomBytes(48)`, los
    persiste con escritura atómica y permisos de solo-lectura del usuario
    (0600 en POSIX) y los REUTILIZA en cada arranque — jamás en el repo ni
    en los registros (directriz 2); un archivo dañado falla con mensaje
    claro en vez de regenerarse en silencio.
  - Contrato de salida para PC-F-C.2: línea máquina
    `SIDECAR_LISTO http://127.0.0.1:<puerto>` (grep-able) y códigos de
    salida 0/1/2 (apagado limpio / fallo de arranque / uso incorrecto) —
    la cáscara Tauri solo orquesta este proceso, sin saber de Next.js.
  - Guarda de runtime local: una URL con «neon.tech» se rechaza de entrada
    (seleccionaría el adaptador HTTP serverless del original y el
    escritorio dejaría de ser offline; la sync con Neon llega por su propio
    camino en PC-F-E).
  - `sidecar/prueba-aceptacion.mjs` — el criterio de la sección,
    ejecutable: 9 verificaciones (generación/permisos/reutilización/rechazo
    de secretos + arranque contra PG efímero con migraciones del original +
    `/gestion/api/health` 200 + cadena Prisma→PG + reinicio con secretos
    intactos). La CI la corre en el job `build` después del humo de B.2.
  - `sidecar/README.md` (reglas del módulo y pendientes que conectan:
    B.3, C.3, D.1), scripts `sidecar`/`prueba:sidecar` en el `package.json`
    y estructura de AGENTS.md §2 al día (sidecar/ + overlays/).
- **PC-F-B.2 (build standalone del shell) cerrada:**
  - `scripts/build.mjs`: produce el artefacto standalone de `apps/plataforma`
    desde el vendor pineado — aplica los overlays, corre el install y el
    build del original tal cual (prisma generate ×2 + `next build` 16.5.1 +
    su verificación de rutas dinámicas), empaqueta `standalone/` + `static/`
    + `public/` versionado por el SHA del pin y revierte el vendor prístino
    (porcelana vacía y HEAD == pin verificados). Marcadores públicos de
    solo-build para las variables que el original valida al importar
    módulos (verificado: sin `JWT_SECRET` su build falla); los secretos de
    runtime nunca pasan por el script (directriz 2).
  - Contrato ejecutable de overlays: cada `overlays/<nombre>/aplicar.mjs`
    recibe la ruta del vendor, es idempotente, se auto-verifica y falla si
    la forma del archivo cambió (pin movido — PC-F-G.4). El overlay
    `plataforma-standalone` queda activo (inyecta `output: "standalone"`
    como primera propiedad del `nextConfig`).
  - Artefacto versionado por el pin (trazabilidad ADR-0004):
    `dist/plataforma-standalone-995a8e4525db/` (128,9 MiB) con
    `MANIFEST.json` — SHA completo del pin, versión del shell, overlays
    aplicados y comando de arranque (`node standalone/apps/plataforma/server.js`,
    layout de monorepo pnpm).
  - `scripts/humo-standalone.mjs`: la prueba del criterio de aceptación,
    reproducible en local y CI — PostgreSQL efímero (initdb en temporal,
    solo 127.0.0.1), migraciones del original, arranque del artefacto con
    secretos efímeros en memoria y cinco sondeos HTTP: `/ingresar` 200 ·
    `/panel` 3xx → `/ingresar` · `/gestion/api/health` 200 ·
    `/gestion/api/auth/usuarios` 200 (Prisma `PrismaPg` → PostgreSQL local
    por TCP — hipótesis del ADR-0002 probada) · `/precons` 200.
  - Job `build` en la CI: reproduce build + humo en cada push con el
    PostgreSQL de la imagen ubuntu del runner; almacén pnpm cacheado con
    llave en el SHA del pin (mover el pin invalida la caché).
- **PC-F-B.1 (vendor por pin) cerrada:**
  - `scripts/vendor.mjs`: materializa en `.vendor/` (gitignored) el clon
    exacto del SHA de `suite.pin.json` — idempotente (si ya existe y el SHA
    coincide, no hace nada), con verificación carácter a carácter del SHA y
    de solo-lectura hacia el original (ADR-0004). Autenticación de red
    opcional por `GITHUB_TOKEN` en cabecera HTTP: jamás en la URL del clon
    ni en disco, y los mensajes de fallo se redactan (directriz 2).
  - Job `vendor` en la CI: reproduce el vendor en cada push y verifica el
    SHA contra `suite.pin.json`; la segunda corrida del job demuestra la
    idempotencia (no re-clona nada).
  - `overlays/` con el índice de reglas de pegamento (ADR-0004 §3) y el
    primer overlay documentado: `plataforma-standalone` (añade
    `output: 'standalone'` al `next.config.ts` del vendor durante el build;
    lo aplicará PC-F-B.2 con reversión, dejando el pin prístino).
  - `package.json` de los scripts de pegamento (sin dependencias externas a
    propósito, como `higiene.mjs`) y ecosistema npm de dependabot restaurado
    (recordatorio de PC-F-A: se activa cuando existe el manifiesto).

### Planificado (siguientes hitos del Plan Maestro)
- PC-F-E: cierre de la fase — primera carga del catálogo precons y datos
  (E.5, con la decisión del orquestador sobre la carga de producción).
- PC-F-F: instaladores NSIS/MSI + auto-actualización + `release.yml`.
- PC-F-G: endurecimiento y cierre (e2e offline en CI, suite de pruebas del
  pegamento, guía final, ventana de actualización del pin).

## [0.1.0] — 2026-12-24

### Corregido
- Dependabot limitado a ecosistemas con manifiestos reales (solo
  `github-actions`): con npm/cargo declarados sin `package.json`/`Cargo.toml`
  registraba runs fallidos cada semana. Se restauran cuando sus fases creen
  los manifiestos (npm en PC-F-B.1, cargo en PC-F-C.1).

### Cambiado
- Acciones de CI actualizadas a sus mayores vigentes (PR #1: setup-node
  4→7; PR #2: checkout 4→7), propuestas por dependabot y validadas por sus
  propios runs verdes.

### Agregado
- **Fase PC-F-0 (investigación y planificación) cerrada:**
  - Informe de mapeo completo de la suite original
    (`docs/investigacion/2026-12-24-mapeo-suite-original.md`): arquitectura,
    módulos montados, capa de datos (Prisma 7 + Neon), motores de sincronización
    (`@suite/sync`: diff-pull y cola LWW), autenticación Better Auth, envoltorios
    Tauri previos y la brecha que impide hoy el 100% offline.
  - Plan Maestro de fases PC-F-0…PC-F-G con secciones, esfuerzos, dependencias,
    criterios de aceptación e hitos M0…M7 (`docs/planificacion/Plan-Maestro.md`).
  - ADR-0001 (Tauri 2), ADR-0002 (runtime local fiel: Next.js standalone +
    PostgreSQL embebido), ADR-0003 (datos territoriales) y ADR-0004 (fuente
    única de la lógica, pin por SHA) en `docs/adr/`.
- **Fase PC-F-A (fundaciones) cerrada:**
  - Repo público con licencia MIT bajo `Reidel-GodOfWar/construchub-suite-pc`.
  - `AGENTS.md` con las 9 directrices del propietario, las operativas del
    agente y el mecanismo de continuidad sin pérdida de hilo (§0 +
    `ESTADO-ACTUAL.md`).
  - CI de higiene (`ci.yml`): validación de documentación, estructura,
    escaneo de secretos y lint de commits; dependabot y plantilla de PR.
  - Modelo de ramas `main`/`develop`/`fase/*` con `main` protegida.
  - `suite.pin.json`: pin del monorepo original consumido
    (`995a8e45…` de `ReidelAlcantara/construchub-suite`).
  - Bitácora de la sesión 1 y `ESTADO-ACTUAL.md` apuntando a PC-F-B.1.

[0.1.0]: https://github.com/Reidel-GodOfWar/construchub-suite-pc/releases/tag/v0.1.0
