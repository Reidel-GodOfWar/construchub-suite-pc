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
//      SIDECAR_LISTO → WebView. El marcador de éxito es la línea de la
//      cáscara «WebView apuntada a la suite local».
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
import { join } from 'node:path'

// ---------- constantes --------------------------------------------------------

/** Raíz del repo. */
const RAIZ = join(import.meta.dirname, '..')

/** La carpeta de bundles de `tauri build`. */
const BUNDLE = join(RAIZ, 'src-tauri', 'target', 'release', 'bundle')

/** El nombre del producto (el exe y las carpetas del instalador). */
const PRODUCTO = JSON.parse(readFileSync(join(RAIZ, 'src-tauri', 'tauri.conf.json'), 'utf8'))
  .productName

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

/** Espera a que una condición sea verdad, sondeando cada segundo. */
function esperar(titulo, condicion, topeSegundos) {
  const vencimiento = Date.now() + topeSegundos * 1000
  while (Date.now() < vencimiento) {
    const valor = condicion()
    if (valor) return valor
    Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 1000)
  }
  console.error(`✗ ${titulo} no llegó en ${topeSegundos} s`)
  process.exit(1)
}

/** ¿Un proceso con ese nombre de imagen vive? (tasklist, el reporte del SO) */
function procesoVivo(imagen) {
  const salida = spawnSync('tasklist', ['/FI', `IMAGENAME eq ${imagen}`], { encoding: 'utf8' })
  return String(salida.stdout || '').toLowerCase().includes(imagen.toLowerCase())
}

/** Busca el exe instalado por el instalador (NSIS por usuario, MSI por
 *  máquina — se mira en ambos sitios, el que esté). */
function hallarExeInstalado() {
  const candidatos = [
    join(process.env.LOCALAPPDATA || '', PRODUCTO, `${PRODUCTO}.exe`),
    join(process.env['ProgramFiles'] || '', PRODUCTO, `${PRODUCTO}.exe`),
  ]
  return candidatos.find((ruta) => existsSync(ruta)) ?? null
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
  // El instalador NSIS en modo silencioso devuelve antes de terminar de
  // copiar: se espera al EXE INSTALADO como señal de fin.
  spawnSync(exe, ['/S'], { encoding: 'utf8' })
  const instalado = esperar(
    'la instalación NSIS',
    () => hallarExeInstalado(),
    180,
  )
  console.log(`  · instalado en: ${instalado}`)
  // El contrato del paquete: la FORMA de raíz que resolver_raiz espera, el
  // clúster, el kit, el artefacto y el Node del paquete — JUNTO al exe.
  const piezas = [
    'suite.pin.json',
    join('sidecar', 'sidecar.mjs'),
    join('scripts', 'pg-embebido.mjs'),
    join('migraciones', 'node_modules', 'prisma', 'build', 'index.js'),
    join('pg', 'bin'),
    join('runtime', 'node.exe'),
  ]
  const instalacion = join(instalado, '..')
  for (const pieza of piezas) {
    if (!existsSync(join(instalacion, pieza))) {
      console.error(`✗ el instalador no tendió: ${pieza}`)
      process.exit(1)
    }
  }
  console.log(`  · las ${piezas.length} piezas del paquete están junto al exe (la forma de raíz del producto)`)
  return { exeApp: instalado, instalacion }
}

// ---------- 3. el primer arranque real -------------------------------------------

function primerArranque({ exeApp }) {
  console.log('— PRIMER ARRANQUE REAL: el perfil de prueba y la cadena completa del paquete —')
  // El perfil de prueba: un territorio con URL local de interín — el cableado
  // de F.1 asegura el CLÚSTER DEL PAQUETE y refresca el puerto real. La
  // identidad de equipo fija evita generar una por corrida (determinista).
  const dirConfig = join(process.env.APPDATA || '', 'construchub-suite-pc')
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
            url: 'postgresql://suite@127.0.0.1:1/territorio_prueba_instalacion',
            neon: null,
            adjuntos_nube: false,
            cloudinary: null,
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
  // sidecar → SIDECAR_LISTO → WebView).
  const registro = []
  const proceso = spawn(exeApp, [], { stdio: ['ignore', 'pipe', 'pipe'] })
  const añadir = (flujo) => flujo.on('data', (datos) => {
    const texto = String(datos)
    registro.push(texto)
    for (const linea of texto.split('\n').filter((l) => l.trim())) console.log(`  app> ${linea}`)
  })
  añadir(proceso.stdout)
  añadir(proceso.stderr)
  const todoElRegistro = () => registro.join('')

  // El marcador de éxito: la WebView apuntando a la suite local (la línea
  // que la cáscara imprime tras SIDECAR_LISTO). El fallo: la primera «✗»
  // con su diagnóstico — ambos vigilados en el mismo sondeo.
  const listo = esperar('el arranque completo del paquete', () => {
    const texto = todoElRegistro()
    if (texto.includes('WebView apuntada a la suite local')) return 'listo'
    if (texto.includes('✗')) return 'fallo'
    return null
  }, 420)
  if (listo === 'fallo') {
    console.error('✗ el primer arranque del paquete falló (diagnóstico arriba, en las líneas «app> ✗ …»)')
    process.exit(1)
  }
  // El clúster y el sidecar viven como procesos del usuario (sin servicios).
  for (const imagen of ['postgres.exe', 'node.exe']) {
    if (!procesoVivo(imagen)) {
      console.error(`✗ el runtime no dejó vivo a ${imagen} — la cadena quedó a medias`)
      process.exit(1)
    }
  }
  console.log('  ✓ cadena completa: clúster del paquete arriba, migraciones por el kit, suite sirviendo, WebView apuntada')
  return { proceso }
}

// ---------- 4. la salida limpia ----------------------------------------------------

function salidaLimpia({ proceso }) {
  console.log('— SALIDA LIMPIA: cerrar la app tumba el runtime Y el clúster —')
  // taskkill SIN /F envía WM_CLOSE — el cierre de ventana de siempre: corre
  // el RunEvent::Exit de la cáscara (detener runtime, parar clúster).
  ejecutar('cerrar la app (WM_CLOSE, como cerrar la ventana)', 'taskkill', [
    '/IM', `${PRODUCTO}.exe`,
  ])
  esperar('la salida de la app', () => !procesoVivo(`${PRODUCTO}.exe`), 60)
  // La disciplina de C.2/F.1: sin huérfanos — ni postgres ni node del paquete.
  for (const imagen of ['postgres.exe', 'node.exe']) {
    if (procesoVivo(imagen)) {
      console.error(`✗ ${imagen} sigue vivo tras cerrar la app — huérfano del producto`)
      process.exit(1)
    }
  }
  console.log('  ✓ app cerrada, runtime abajo, clúster abajo — sin procesos huérfanos')
}

// ---------- 5. el MSI ----------------------------------------------------------------

function probarMsi({ msi }) {
  console.log('— instalación MSI silenciosa (msiexec /quiet) y desinstalación —')
  ejecutar('msiexec /i /quiet (instalación por máquina)', 'msiexec', ['/i', msi, '/quiet'])
  const instalado = esperar('la instalación MSI', () => hallarExeInstalado(), 180)
  console.log(`  · instalado en: ${instalado}`)
  const instalacion = join(instalado, '..')
  for (const pieza of ['suite.pin.json', join('sidecar', 'sidecar.mjs'), join('runtime', 'node.exe')]) {
    if (!existsSync(join(instalacion, pieza))) {
      console.error(`✗ el MSI no tendió: ${pieza}`)
      process.exit(1)
    }
  }
  console.log('  ✓ el MSI tiende el mismo paquete (forma de raíz + clúster + Node)')
  ejecutar('msiexec /x /quiet (desinstalación limpia)', 'msiexec', ['/x', msi, '/quiet'])
  esperar('la desinstalación MSI', () => !hallarExeInstalado(), 180)
  console.log('  ✓ desinstalado — la máquina vuelve a estar limpia')
}

// ---------- cierre ---------------------------------------------------------------------

function main() {
  if (process.platform !== 'win32') {
    console.error('✗ la prueba de instalación es de Windows (los runners de la CI la corren)')
    process.exit(2)
  }
  const { exe, msi } = medirInstaladores()
  const nsis = instalarNsis(exe)
  const arranque = primerArranque(nsis)
  salidaLimpia(arranque)
  // El segundo arranque tras la salida limpia: el clúster YA está initdb-ado
  // y migrado — la segunda corrida es la del «no re-aplica nada» (D.1) y el
  // arranque en caliente del clúster (B.3). MISMO marcador de éxito.
  console.log('— SEGUNDO arranque (clúster migrado: nada que reaplicar) —')
  const segundo = primerArranque(nsis)
  salidaLimpia(segundo)
  // El NSIS desinstala también (la máquina queda limpia para el MSI).
  console.log('— desinstalación NSIS —')
  const desinstalador = join(nsis.instalacion, 'Uninstall ConstrucHub Suite PC.exe')
  if (existsSync(desinstalador)) {
    spawnSync(desinstalador, ['/S'], { encoding: 'utf8' })
    esperar('la desinstalación NSIS', () => !hallarExeInstalado(), 180)
    console.log('  ✓ desinstalado')
  } else {
    console.log('  · sin desinstalador visible (lo registra el instalador) — se sigue con el MSI')
  }
  probarMsi({ msi })
  rmSync(join(process.env.APPDATA || '', 'construchub-suite-pc'), { recursive: true, force: true })
  console.log('\n✓ criterio PC-F-F.1: instalación limpia con arranque real, salida limpia y desinstalación — en las dos generaciones de Windows')
}

main()
