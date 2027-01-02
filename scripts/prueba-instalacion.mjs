#!/usr/bin/env node
// =============================================================================
// PRUEBA DE INSTALACIÓN — instalación limpia en el runner de Windows (PC-F-F.1)
// =============================================================================
// QUÉ HACE: EL CRITERIO de la sección, ejecutable: «instalación limpia en un
// Windows 10 y un 11 vírgenes» — el runner VIRGEN de cada generación de
// Windows (windows-2022: núcleo de la familia 10; windows-2025: núcleo de la
// familia 11 24H2) hace de la máquina del usuario:
//
//   1. MEDICIÓN: el peso de los instaladores producidos (NSIS .exe y MSI
//      .msi) — la mitad «medición de peso del paquete» que la bitácora
//      publica junto con el desglose del staging.
//   2. NSIS SILENTE (/S): el instalador en español de Tauri tiende el
//      paquete COMPLETO junto al exe (pin + sidecar + artefacto + kit +
//      pg/ + runtime/) — instalación por USUARIO, sin permisos elevados.
//   3. PRIMER ARRANQUE REAL: se siembra un perfil de prueba en la
//      configuración del usuario (%APPDATA%) y se lanza la app con su
//      registro capturado — la cadena COMPLETA de la fase D y E contra el
//      paquete: clúster embebido (initdb del PG del paquete con el Node del
//      paquete) → migraciones por el KIT (sin vendor) → semilla → sidecar →
//      SIDECAR_LISTO → WebView. Los DOS marcadores de éxito (las líneas de
//      la cáscara tras SIDECAR_LISTO): el PRIMER arranque de un territorio
//      VACÍO entrega las credenciales POR PANTALLA (D.2 — la WebView va a
//      la página de credenciales, «credenciales iniciales pendientes»);
//      tras el «clic» del botón «Entrar a la suite» (el MISMO cambio que
//      hace marcar_mostrada de semilla.rs, aplicado al archivo del usuario),
//      el SEGUNDO arranque entra DIRECTO a la suite («WebView apuntada a la
//      suite local»). El criterio ejercita los DOS caminos de la entrega.
//   4. SALIDA LIMPIA: taskkill SIN /F (WM_CLOSE, como cerrar la ventana) →
//      la app detiene el runtime Y el clúster — se verifica que NO queda
//      postgres.exe ni node.exe vivos (la disciplina de C.2/F.1).
//   5. MSI SILENTE (msiexec /quiet): el mismo paquete por la vía MSI, con
//      verificación del layout y desinstalación limpia.
//
// POR QUÉ así: la única forma honesta de verificar «instalación limpia» es
// INSTALAR de verdad en una máquina limpia de verdad — el runner lo es (sin
// Node propio en el PATH del sistema, sin PG, sin el repo: solo lo que el
// instalador pone). Si algo del paquete falta, el primer arranque revienta
// AQUÍ con su diagnóstico en español, no en la máquina del usuario.
//
// CONVENCIONES DE LA SUITE que respeta:
//   - Directriz 2: el perfil de prueba no lleva credencial alguna (confianza
//     local, 127.0.0.1) y nada sensible se imprime.
//   - Directriz 1: la evidencia es legible — cada paso con su ✓ y su dato.
// =============================================================================
import { spawn, spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { basename, join } from 'node:path'

// ---------- constantes --------------------------------------------------------

/** Raíz del repo. */
const RAIZ = join(import.meta.dirname, '..')

/** La carpeta de bundles de `tauri build`. */
const BUNDLE = join(RAIZ, 'src-tauri', 'target', 'release', 'bundle')

/** El nombre del producto (el exe y las carpetas del instalador). */
const PRODUCTO = JSON.parse(readFileSync(join(RAIZ, 'src-tauri', 'tauri.conf.json'), 'utf8'))
  .productName

/** La carpeta de configuración del usuario (la MISMA que resuelve el motor:
 *  %APPDATA%\construchub-suite-pc — NOMBRE_APP de perfiles.rs). */
function dirConfigApp() {
  return join(process.env.APPDATA || '', 'construchub-suite-pc')
}

/**
 * ¿La carpeta de datos de WebView2 (EBWebView) existe bajo el identificador
 * de la app? wry la crea al INICIALIZAR el runtime — su ausencia con la app
 * viva significa que la inicialización ni siquiera empezó (el tramo exacto
 * del bloqueo; los latidos de la cáscara lo delimitan desde el otro lado).
 */
function estadoWebView2() {
  const identificador = JSON.parse(
    readFileSync(join(RAIZ, 'src-tauri', 'tauri.conf.json'), 'utf8'),
  ).identifier
  const carpeta = join(process.env.LOCALAPPDATA || '', identificador)
  if (!existsSync(carpeta)) return '· WebView2: SIN carpeta de datos (no inicializó)'
  const dentro = readdirSync(carpeta)
  return `· WebView2: carpeta de datos presente (${dentro.length} entradas: ${dentro.slice(0, 4).join(', ')}…)`
}

/** La base del perfil de prueba (el nombre también nombra el archivo de la
 *  semilla: semilla-<base>.json — ver el «clic» del segundo arranque). */
const BASE_PRUEBA = 'territorio_prueba_instalacion'

// Los DOS marcadores de éxito de la cáscara (src-tauri/src/lib.rs, tras
// SIDECAR_LISTO): la línea del contrato de siempre y la de la ENTREGA DE
// CREDENCIALES de D.2 — el primer arranque de un territorio vacío termina
// en la página de credenciales, no en la suite (lección cazada en la
// revisión previa a la fusión: nadie pulsa «Entrar a la suite» en la CI y
// el test habría esperado 420 s un marcador que corresponde al SEGUNDO
// arranque).
const MARCADOR_SUITE = 'WebView apuntada a la suite local'
const MARCADOR_CREDENCIALES = 'credenciales iniciales pendientes'

// ---------- utilidades --------------------------------------------------------

/** MiB legibles. */
function mib(bytes) {
  return (bytes / 1024 / 1024).toFixed(1)
}

/** Ejecuta y muere con el paso que reventó. */
function ejecutar(titulo, programa, argumentos) {
  console.log(`— ${titulo} —`)
  const salida = spawnSync(programa, argumentos, { encoding: 'utf8' })
  if (salida.status !== 0) {
    console.error(String(salida.stdout || '').slice(-1500))
    console.error(String(salida.stderr || '').slice(-1500))
    console.error(`✗ el paso falló: ${titulo}`)
    process.exit(1)
  }
  return salida
}

/**
 * Espera a que una condición sea verdad, sondeando cada segundo. Los pasos
 * de instalar/desinstalar escriben ~13k archivos (el kit de prisma es la
 * mayoría) con el antivirus del runner escaneando cada uno: tardan MINUTOS,
 * y sin informe un tope es indistinguible de un colgado — cada 20 s se
 * imprime lo que devuelva `informe` (el estado del disco). Al vencer, se
 * vuelcan los procesos vivos: la razón del «no llegó» debe leerse en el
 * propio log de la CI (lección de la corrida 53342008081: 180 s a ciegas).
 */
function esperar(titulo, condicion, topeSegundos, informe = null) {
  const vencimiento = Date.now() + topeSegundos * 1000
  let ultimoInforme = Date.now()
  while (Date.now() < vencimiento) {
    const valor = condicion()
    if (valor) return valor
    if (informe && Date.now() - ultimoInforme >= 20000) {
      console.log(`  … ${titulo}: ${informe()}`)
      ultimoInforme = Date.now()
    }
    Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 1000)
  }
  console.error(`✗ ${titulo} no llegó en ${topeSegundos} s`)
  volcarProcesos()
  process.exit(1)
}

/**
 * Volcado de los procesos con interés para el diagnóstico — instalador,
 * bootstrapper de WebView2, msiexec, la app, node, postgres — para que un
 * paso vencido diga QUÉ seguía vivo (¿colgado extrayendo? ¿abortado con un
 * diálogo invisible? ¿muerto y sin nada en disco?). Con `tasklist /v` en
 * CSV: el TÍTULO DE VENTANA de cada proceso — un diálogo bloqueante
 * («runtime no hallado», un error nativo) se ve por su título aunque
 * nadie pueda ver la pantalla del runner.
 */
function volcarProcesos() {
  const sospechosos = [
    /setup\.exe/i,
    /webview/i,
    /msiexec/i,
    /uninstall/i,
    /nsis/i,
    // El exe de la app lleva el nombre de Cargo (construchub-suite-pc.exe)
    // y la carpeta el del producto — ambos patrones, por si acaso.
    /construchub/i,
    new RegExp(PRODUCTO.replaceAll(' ', '\\s+'), 'i'),
    /node\.exe/i,
    /postgres\.exe/i,
  ]
  const salida = spawnSync('tasklist', ['/V', '/FO', 'CSV'], { encoding: 'utf8', maxBuffer: 8 * 1024 * 1024 })
  console.error('  — procesos vivos al vencer (tasklist /v filtrado: nombre, PID, memoria, ESTADO, título de ventana) —')
  for (const linea of String(salida.stdout || '').split('\n')) {
    if (sospechosos.some((patron) => patron.test(linea))) {
      console.error(`  ${linea.trim()}`)
    }
  }
}

/** El estado del disco de instalación: existe ya el directorio, cuántos
 *  archivos y bytes lleva — el informe de progreso de los topes largos. */
function estadoInstalacion() {
  const contar = (raiz) => {
    let archivos = 0
    let bytes = 0
    const ver = (actual) => {
      const stat = statSync(actual, { throwIfNoEntry: false })
      if (!stat) return
      if (stat.isDirectory()) {
        for (const e of readdirSync(actual)) ver(join(actual, e))
      } else {
        archivos += 1
        bytes += stat.size
      }
    }
    ver(raiz)
    return `${archivos.toLocaleString('es')} archivos · ${mib(bytes)} MiB`
  }
  for (const base of ['LOCALAPPDATA', 'ProgramFiles']) {
    const raiz = join(process.env[base] || '', PRODUCTO)
    if (existsSync(raiz)) return `${base}\\${PRODUCTO}: ${contar(raiz)}`
  }
  return 'aún sin directorio de instalación'
}

/**
 * La versión del runtime de WebView2 en el registro — LA MISMA detección
 * que hace el instalador de Tauri (webview2.nsh lee «pv» de EdgeUpdate): se
 * reporta al empezar para que el log diga qué vio el instalador. La imagen
 * del runner NO lo trae; un paso previo de la CI lo instala (una máquina de
 * usuario real lo tiene de fábrica — ver el comentario del paso en ci.yml).
 */
function webview2Presente() {
  // Espejo EXACTO de la detección: HKLM en la vista 32-bit (WOW6432Node,
  // como la lee webview2.nsh en x64) y HKCU en la vista nativa.
  const consultas = [
    ['HKLM\\SOFTWARE\\WOW6432Node\\Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'],
    ['HKCU\\SOFTWARE\\Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'],
  ]
  for (const [clave] of consultas) {
    const consulta = spawnSync('reg', ['query', clave, '/v', 'pv'], { encoding: 'utf8' })
    const pv = /REG_SZ\s+(\S+)/.exec(String(consulta.stdout || ''))?.[1]
    if (pv) return pv
  }
  return null
}

/** ¿Un proceso con ese nombre de imagen vive? (tasklist, el reporte del SO) */
function procesoVivo(imagen) {
  const salida = spawnSync('tasklist', ['/FI', `IMAGENAME eq ${imagen}`], { encoding: 'utf8' })
  return String(salida.stdout || '').toLowerCase().includes(imagen.toLowerCase())
}

/**
 * Los PIDs vivos de una imagen (tasklist en CSV), menos los excluidos.
 * Para node.exe se excluye SIEMPRE el PID de ESTE script: la prueba corre
 * bajo node.exe en el runner, y sin la exclusión el chequeo de huérfanos
 * fallaría contra la propia prueba (y el de la cadena pasaría de mentira,
 * con el sidecar muerto). Es la diferencia entre «hay un node.exe» (que
 * siempre es verdad aquí) y «el runtime de la app dejó su node».
 */
function pidsDe(imagen, excluir = []) {
  const salida = spawnSync(
    'tasklist',
    ['/FI', `IMAGENAME eq ${imagen}`, '/FO', 'CSV', '/NH'],
    { encoding: 'utf8' },
  )
  const pids = []
  for (const linea of String(salida.stdout || '').split('\n')) {
    const pid = Number(/,"(\d+)"/.exec(linea)?.[1])
    // La línea «INFO: No tasks are running…» no matchea y se va sola.
    if (Number.isFinite(pid) && !excluir.includes(pid)) pids.push(pid)
  }
  return pids
}

/** Busca el exe instalado por el instalador (NSIS por usuario, MSI por
 *  máquina — se mira en ambos sitios, el que esté). POR LA FORMA: el exe de
 *  la app es el ÚNICO .exe en la RAÍZ del directorio de instalación aparte
 *  del «uninstall.exe» — SU NOMBRE NO ES EL DEL PRODUCTO: el instalador de
 *  Tauri copia el binario con su nombre de CARGO (MAINBINARYNAME, el nombre
 *  del paquete de src-tauri/Cargo.toml: «construchub-suite-pc.exe»; el
 *  productName solo nombra la CARPETA y los atajos). La primera versión de
 *  este script buscaba «ConstrucHub Suite PC.exe»: 600 s esperando un
 *  nombre que no existe con el paquete COMPLETO ya tendido — la lección del
 *  canario 53346531172 (instalador en código 0 a los 27 s). */
function hallarExeInstalado() {
  for (const base of ['LOCALAPPDATA', 'ProgramFiles']) {
    const raiz = join(process.env[base] || '', PRODUCTO)
    if (!existsSync(raiz)) continue
    const exe = readdirSync(raiz).find(
      (n) => n.toLowerCase().endsWith('.exe') && n.toLowerCase() !== 'uninstall.exe',
    )
    if (exe) return join(raiz, exe)
  }
  return null
}

// ---------- 1. los instaladores y su peso ---------------------------------------

function medirInstaladores() {
  console.log('— MEDICIÓN DE PESO DE LOS INSTALADORES (criterio PC-F-F.1) —')
  const nsis = readdirSync(join(BUNDLE, 'nsis')).find((n) => n.endsWith('.exe'))
  const msi = readdirSync(join(BUNDLE, 'msi')).find((n) => n.endsWith('.msi'))
  if (!nsis || !msi) {
    console.error(`✗ faltan instaladores (nsis: ${nsis ?? '—'} · msi: ${msi ?? '—'}) — tauri build quedó a medias`)
    process.exit(1)
  }
  const exe = join(BUNDLE, 'nsis', nsis)
  const archivoMsi = join(BUNDLE, 'msi', msi)
  const pesoExe = statSync(exe).size
  const pesoMsi = statSync(archivoMsi).size
  console.log(`  · NSIS ${nsis}: ${pesoExe.toLocaleString('es')} bytes ≈ ${mib(pesoExe)} MiB`)
  console.log(`  · MSI  ${msi}: ${pesoMsi.toLocaleString('es')} bytes ≈ ${mib(pesoMsi)} MiB`)
  console.log('  · el desglose del PAQUETE (dist, kit, pg, runtime) lo publicó scripts/empaquetar.mjs')
  return { exe, msi: archivoMsi }
}

// ---------- 2. NSIS silente ------------------------------------------------------

function instalarNsis(exe) {
  console.log('— instalación NSIS silenciosa (/S, por usuario, sin permisos elevados) —')
  // El instalador NSIS corre hasta terminar la instalación y devuelve su
  // código: 0 completo; 2 = Abort (la sección WebView2 aborta en silencio
  // si el bootstrapper embebido no logra instalar el runtime — la corrida
  // 53342008081 murió así, a los 17 s y sin tender NADA). Con código
  // distinto de 0 se falla YA, con el volcado de procesos. El TOPE de
  // spawnSync (20 min): un instalador colgado en un diálogo invisible no
  // puede colgar el PASO — al vencer, Node lo mata y el status llega
  // null, que cae en el mismo camino de fallo con diagnóstico.
  const lanzado = spawnSync(exe, ['/S'], { encoding: 'utf8', timeout: 20 * 60 * 1000 })
  console.log(`  · instalador terminado con código ${lanzado.status}`)
  if (lanzado.status !== 0) {
    console.error(`✗ el instalador NSIS abortó (código ${lanzado.status}) — Abort silencioso:`)
    console.error('  lo típico es la sección WebView2: el bootstrapper embebido no logró instalar el runtime (¿falta el paso previo de WebView2 de la CI?)')
    volcarProcesos()
    process.exit(1)
  }
  // El exe es el PRIMER archivo de la sección Install: si aparece, la
  // instalación avanzó. Los ~13k archivos restantes tardan minutos con el
  // antivirus del runner — de ahí el tope holgado y el informe de progreso.
  const instalado = esperar(
    'la instalación NSIS',
    () => hallarExeInstalado(),
    600,
    estadoInstalacion,
  )
  console.log(`  · instalado en: ${instalado}`)
  const instalacion = join(instalado, '..')
  // El contrato del paquete: la FORMA de raíz que resolver_raiz espera, el
  // clúster, el kit, el artefacto y el Node del paquete — JUNTO al exe. El
  // exe aparece PRIMERO (es el primer File de la sección Install); el resto
  // del paquete sigue copiándose — las piezas se ESPERAN, no se suponen.
  const piezas = [
    'suite.pin.json',
    'uninstall.exe',
    join('sidecar', 'sidecar.mjs'),
    join('scripts', 'pg-embebido.mjs'),
    join('migraciones', 'node_modules', 'prisma', 'build', 'index.js'),
    join('pg', 'bin'),
    join('runtime', 'node.exe'),
  ]
  const faltante = () => piezas.filter((p) => !existsSync(join(instalacion, p)))
  esperar('las piezas del paquete junto al exe', () => {
    const faltan = faltante()
    return faltan.length === 0 || null
  }, 600, () => `faltan ${faltante().length} de ${piezas.length} (${estadoInstalacion()})`)
  console.log(`  · las ${piezas.length} piezas del paquete están junto al exe (la forma de raíz del producto)`)
  return { exeApp: instalado, instalacion }
}

// ---------- 3. el primer arranque real -------------------------------------------

function primerArranque({ exeApp }, marcador) {
  console.log(`— ARRANQUE REAL: el perfil de prueba y la cadena completa del paquete —`)
  console.log(`  · marcador de éxito esperado: «${marcador}»`)
  // El perfil de prueba: un territorio con URL local de interín — el cableado
  // de F.1 asegura el CLÚSTER DEL PAQUETE y refresca el puerto real. La
  // identidad de equipo fija evita generar una por corrida (determinista).
  const dirConfig = dirConfigApp()
  mkdirSync(dirConfig, { recursive: true })
  writeFileSync(
    join(dirConfig, 'perfiles.json'),
    JSON.stringify(
      {
        version: 2,
        equipo: 'equipo-prueba-instalacion',
        activo: 'perfil-prueba',
        perfiles: [
          {
            id: 'perfil-prueba',
            nombre: 'Isla de la Juventud',
            // El PUERTO (1) es deliberadamente inservible: el cableado de F.1
            // asegura el clúster del paquete y REFRESCA la URL con el puerto
            // real de la sesión (y la PERSISTE de vuelta en este archivo —
            // fijar_url_activa). El puerto de la siembra solo prueba que el
            // clúster manda, no el archivo.
            url: `postgresql://suite@127.0.0.1:1/${BASE_PRUEBA}`,
            neon: null,
            adjuntos_nube: false,
            cloudinary: null,
            // creado_en/activado_en son OBLIGATORIOS para desde_valor (el
            // lector de perfiles.json): sin ellos el perfil sembrado da
            // «Malformado» y el arranque reventaría en fallo-perfiles antes
            // de tocar el clúster — la lección cazada ANTES de que la CI la
            // cobrara.
            creado_en: '2027-01-03T00:00:00Z',
            activado_en: '2027-01-03T00:00:00Z',
          },
        ],
      },
      null,
      2,
    ),
  )
  console.log(`  · perfil de prueba sembrado en ${join(dirConfig, 'perfiles.json')}`)

  // La app con su registro capturado: la cáscara habla por stderr (sus «· …»
  // y «✗ …» son la evidencia de la cadena: clúster → migraciones → semilla →
  // sidecar → SIDECAR_LISTO → WebView). En RELEASE sin consola (el caso del
  // binario instalado), el registro vive en <config>/arranque.log (la
  // redirección de la cáscara — ver redirigir_registro_a_archivo): el
  // binario GUI escribe sus pipes a un agujero negro. La prueba lee AMBOS
  // canales — el que hable.
  const registro = []
  const rutaArranqueLog = join(dirConfigApp(), 'arranque.log')
  const proceso = spawn(exeApp, [], { stdio: ['ignore', 'pipe', 'pipe'] })
  const añadir = (flujo) => flujo.on('data', (datos) => {
    const texto = String(datos)
    registro.push(texto)
    for (const linea of texto.split('\n').filter((l) => l.trim())) console.log(`  app> ${linea}`)
  })
  añadir(proceso.stdout)
  añadir(proceso.stderr)
  const todoElRegistro = () => {
    let texto = registro.join('')
    try {
      if (existsSync(rutaArranqueLog)) texto += `\n${readFileSync(rutaArranqueLog, 'utf8')}`
    } catch {
      // el archivo nace en cualquier instante — una lectura fallida es solo
      // un instante sin registro, no un fallo
    }
    return texto
  }

  // El marcador de éxito (por parámetro: credenciales el primer arranque de
  // un territorio vacío, la suite el segundo — ver los constantes arriba).
  // El fallo: la primera «✗» con su diagnóstico — ambos vigilados en el
  // mismo sondeo, con INFORME vivo del registro de la app: la cadena
  // (clúster → migraciones → semilla → sidecar → SIDECAR_LISTO) se ve
  // progresar en el log de la CI, no solo al final.
  const listo = esperar('el arranque completo del paquete', () => {
    const texto = todoElRegistro()
    if (texto.includes(marcador)) return 'listo'
    if (texto.includes('✗')) return 'fallo'
    // El marcador del OTRO camino: la cadena llegó a SIDECAR_LISTO pero por
    // donde no correspondía (p. ej., la suite directa cuando se esperaba la
    // entrega de credenciales — semilla que no corrió) — nombrarlo aquí es
    // mejor diagnóstico que dejar vencer el tope con la cadena viva.
    const otro = marcador === MARCADOR_SUITE ? MARCADOR_CREDENCIALES : MARCADOR_SUITE
    if (texto.includes(otro)) return 'otro'
    return null
  }, 420, () => {
    const lineas = todoElRegistro().split('\n').filter((l) => l.trim())
    const ultima = lineas.at(-1) ?? '(la app aún en silencio)'
    return `${lineas.length} líneas de la app; última: «${ultima.slice(0, 110)}» · ${estadoWebView2()}`
  })
  if (listo === 'fallo') {
    console.error('✗ el arranque del paquete falló (diagnóstico arriba, en las líneas «app> ✗ …»)')
    process.exit(1)
  }
  if (listo === 'otro') {
    const otro = marcador === MARCADOR_SUITE ? MARCADOR_CREDENCIALES : MARCADOR_SUITE
    console.error(`✗ el arranque llegó por el camino equivocado: apareció «${otro}» esperando «${marcador}»`)
    process.exit(1)
  }
  // El clúster y el sidecar viven como procesos del usuario (sin servicios).
  // El node.exe se cuenta EXCLUYENDO el PID de esta prueba (pidsDe): aquí
  // «hay un node.exe» es trivialmente verdad — el que debe vivir es el del
  // SIDECAR, distinto del nuestro.
  if (pidsDe('postgres.exe').length === 0) {
    console.error('✗ el runtime no dejó vivo a postgres.exe — la cadena quedó a medias')
    process.exit(1)
  }
  if (pidsDe('node.exe', [process.pid]).length === 0) {
    console.error('✗ el runtime no dejó vivo al node.exe del sidecar — la cadena quedó a medias')
    process.exit(1)
  }
  const destino = marcador === MARCADOR_SUITE ? 'la suite local' : 'la página de credenciales (la entrega de D.2)'
  console.log(`  ✓ cadena completa: clúster del paquete arriba, migraciones por el kit, suite sirviendo, WebView en ${destino}`)
  // La persistencia del PUERTO (el contrato de fijar_url_activa): perfiles.json
  // debe llevar YA la URL refrescada del clúster — el puerto inservible de la
  // siembra murió con el arranque y la BASE se conservó. El sync releerá el
  // DISCO: sin esta re-escritura, un cambio de puerto entre sesiones dejaría
  // al sync apuntando al puerto de ayer.
  const sembrado = JSON.parse(readFileSync(join(dirConfig, 'perfiles.json'), 'utf8'))
  const urlPersistida = sembrado.perfiles[0].url
  if (
    urlPersistida === `postgresql://suite@127.0.0.1:1/${BASE_PRUEBA}` ||
    !urlPersistida.endsWith(`/${BASE_PRUEBA}`)
  ) {
    console.error(`✗ la URL del puerto no quedó persistida (perfiles.json trae «${urlPersistida}»)`)
    process.exit(1)
  }
  console.log(`  ✓ la URL del clúster quedó persistida en perfiles.json (${urlPersistida})`)
  return { proceso, exeApp }
}

// ---------- 4. la salida limpia ----------------------------------------------------

function salidaLimpia({ proceso, exeApp }) {
  console.log('— SALIDA LIMPIA: cerrar la app tumba el runtime Y el clúster —')
  // La IMAGEN del proceso es el nombre REAL del exe (el de Cargo — ver
  // hallarExeInstalado): taskkill y el sondeo usan ese nombre, no el del
  // producto.
  const imagen = basename(exeApp)
  // taskkill SIN /F envía WM_CLOSE — el cierre de ventana de siempre: corre
  // el RunEvent::Exit de la cáscara (detener runtime, parar clúster).
  ejecutar('cerrar la app (WM_CLOSE, como cerrar la ventana)', 'taskkill', [
    '/IM', imagen,
  ])
  esperar('la salida de la app', () => !procesoVivo(imagen), 60)
  // La disciplina de C.2/F.1: sin huérfanos — ni postgres ni node del
  // paquete. El node.exe se mira EXCLUYENDO esta prueba (pidsDe): sin la
  // exclusión, el propio script del runner sería un «huérfano» eterno.
  if (pidsDe('postgres.exe').length > 0) {
    console.error('✗ postgres.exe sigue vivo tras cerrar la app — huérfano del producto')
    process.exit(1)
  }
  if (pidsDe('node.exe', [process.pid]).length > 0) {
    console.error('✗ node.exe sigue vivo tras cerrar la app (aparte de esta prueba) — huérfano del producto')
    process.exit(1)
  }
  console.log('  ✓ app cerrada, runtime abajo, clúster abajo — sin procesos huérfanos')
}

// ---------- 5. el MSI ----------------------------------------------------------------

function probarMsi({ msi }) {
  console.log('— instalación MSI silenciosa (msiexec /quiet) y desinstalación —')
  // msiexec DEVUELVE al lanzar; la instalación real (los ~13k archivos con
  // el antivirus del runner) se espera con el informe de progreso.
  ejecutar('msiexec /i /quiet (instalación por máquina)', 'msiexec', ['/i', msi, '/quiet'])
  const instalado = esperar('la instalación MSI', () => hallarExeInstalado(), 600, estadoInstalacion)
  console.log(`  · instalado en: ${instalado}`)
  const instalacion = join(instalado, '..')
  const piezasMsi = ['suite.pin.json', join('sidecar', 'sidecar.mjs'), join('runtime', 'node.exe')]
  const faltante = () => piezasMsi.filter((p) => !existsSync(join(instalacion, p)))
  esperar('las piezas del paquete por la vía MSI', () => {
    return faltante().length === 0 || null
  }, 600, () => `faltan ${faltante().length} de ${piezasMsi.length} (${estadoInstalacion()})`)
  console.log('  ✓ el MSI tiende el mismo paquete (forma de raíz + clúster + Node)')
  ejecutar('msiexec /x /quiet (desinstalación limpia)', 'msiexec', ['/x', msi, '/quiet'])
  esperar('la desinstalación MSI', () => !hallarExeInstalado(), 600, () => `persiste: ${estadoInstalacion()}`)
  console.log('  ✓ desinstalado — la máquina vuelve a estar limpia')
}

// ---------- cierre ---------------------------------------------------------------------

function main() {
  if (process.platform !== 'win32') {
    console.error('✗ la prueba de instalación es de Windows (los runners de la CI la corren)')
    process.exit(2)
  }
  const { exe, msi } = medirInstaladores()
  // La misma detección que hará el instalador: qué runtime de WebView2 ve
  // esta máquina. La imagen del runner NO lo trae (solo el navegador Edge);
  // el paso previo de la CI lo instala. Si aquí sale null, el NSIS correría
  // su bootstrapper embebido — y abortaría sin red o sin elevación.
  const pv = webview2Presente()
  console.log(`  · runtime de WebView2: ${pv ?? 'AUSENTE — el instalador correría el bootstrapper embebido'}`)
  const nsis = instalarNsis(exe)
  // PRIMER arranque: territorio VACÍO — la semilla de D.2 entrega las
  // credenciales POR PANTALLA: el marcador es la línea de la cáscara que
  // abre la PÁGINA DE CREDENCIALES (no la de la suite — ese es el camino
  // del segundo arranque).
  const arranque = primerArranque(nsis, MARCADOR_CREDENCIALES)
  salidaLimpia(arranque)
  // El «clic» del botón «Entrar a la suite» (D.2): nadie lo pulsa en la CI,
  // así que la prueba hace el MISMO cambio que su comando (marcar_mostrada
  // de semilla.rs): mostrada=true en el registro del usuario. Sin esto, el
  // segundo arranque VOLVERÍA a la página de credenciales (el flag es la
  // persistencia de la entrega — «las credenciales no se pierden por un
  // cierre a medias», semilla.rs).
  const rutaSemilla = join(dirConfigApp(), `semilla-${BASE_PRUEBA}.json`)
  if (!existsSync(rutaSemilla)) {
    console.error(`✗ el primer arranque no dejó el registro de la semilla (${rutaSemilla}) — la semilla de D.2 no corrió`)
    process.exit(1)
  }
  const semilla = JSON.parse(readFileSync(rutaSemilla, 'utf8'))
  if (semilla.mostrada !== false) {
    console.error(`✗ el registro de la semilla trae mostrada=${semilla.mostrada} — debía ser false (nadie lo ha entregado aún)`)
    process.exit(1)
  }
  semilla.mostrada = true
  writeFileSync(rutaSemilla, JSON.stringify(semilla, null, 2))
  console.log('  · credenciales de la semilla marcadas como entregadas (el «clic» del botón «Entrar a la suite» de D.2)')
  // SEGUNDO arranque: el clúster YA está initdb-ado y migrado (el «no
  // re-aplica nada» de D.1, arranque en frío del clúster de B.3) Y las
  // credenciales ya se entregaron: la WebView entra DIRECTO a la suite.
  console.log('— SEGUNDO arranque (clúster migrado y credenciales entregadas: directo a la suite) —')
  const segundo = primerArranque(nsis, MARCADOR_SUITE)
  salidaLimpia(segundo)
  // El NSIS desinstala también (la máquina queda limpia para el MSI). El
  // desinstalador se llama «uninstall.exe» DENTRO del directorio de
  // instalación (lo escribe WriteUninstaller al final de la sección
  // Install de la plantilla de Tauri — no existe el «Uninstall <producto>
  // .exe» que la primera versión de este script buscaba).
  console.log('— desinstalación NSIS —')
  const desinstalador = join(nsis.instalacion, 'uninstall.exe')
  if (existsSync(desinstalador)) {
    const fuera = spawnSync(desinstalador, ['/S'], { encoding: 'utf8', timeout: 20 * 60 * 1000 })
    console.log(`  · desinstalador terminado con código ${fuera.status}`)
    esperar('la desinstalación NSIS', () => !hallarExeInstalado(), 600, () => `persiste: ${estadoInstalacion()}`)
    console.log('  ✓ desinstalado')
  } else {
    console.log('  · sin desinstalador visible (lo registra el instalador) — se sigue con el MSI')
  }
  probarMsi({ msi })
  rmSync(dirConfigApp(), { recursive: true, force: true })
  console.log('\n✓ criterio PC-F-F.1: instalación limpia con arranque real (entrega de credenciales de D.2 y entrada directa a la suite), salida limpia y desinstalación — en las dos generaciones de Windows')
}

main()
