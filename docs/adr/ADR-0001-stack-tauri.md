# ADR-0001 — Tauri 2 como cáscara nativa de Windows

**Estado:** aprobada · **Fecha:** 2026-12-24 · **Fase:** PC-F-0
**Suplanta a:** — · **Relacionados:** [ADR-0002](ADR-0002-runtime-local-fiel.md), [ADR-0004](ADR-0004-fuente-unica-logica.md)

## Contexto

El encargo exige una aplicación de escritorio **nativa de Windows** con la UI
y la lógica de la suite intactas (hoy una app web Next.js 16 + React 19). El
encargo planteaba «React Native o Tauri, la última versión estable» y deja la
elección técnica al agente experto. Condición dura: **cero reescritura de UI**
— la fidelidad es un requisito, no una preferencia.

## Decisión

**Tauri 2** (línea estable actual de la serie 2.x; el pin exacto de la
versión se fija al andamiar `src-tauri/` en PC-F-C, con `schema.tauri.app/config/2`).

## Alternativas consideradas

| Alternativa | Veredicto | Razón principal |
|---|---|---|
| **React Native para Windows** | Descartada | Reescribe toda la UI en componentes nativos XAML: 152 componentes MVVM y tres módulos completos dejarían de ser el código de producción. La fidelidad exigida se pierde de raíz; además duplicaría el mantenimiento por siempre |
| **Electron** | Descartada | Navegador Chromium completo por app: ~150–250 MB y RAM de navegador para lo que WebView2 ya trae Windows. Sin beneficio frente a Tauri aquí |
| **Cáscara web vacía (WebView2 puro, sin framework)** | Descartada | Pierde el ecosistema de Tauri: gestión de ventana multiplataforma, IPC tipado, plugins oficiales (updater, dialog, fs), bundler de instaladores NSIS/MSI y firma — todo habría que reconstruirlo a mano |
| **Rust puro (sin webview)** | Descartada | Equivaldría a reescribir la suite completa en Rust: la peor deriva posible de la lógica de negocio |

## Consecuencias

**Positivas**
- La UI de la suite se ejecuta **tal cual** en WebView2: cero riesgo de deriva visual o de comportamiento.
- El host en Rust orquesta los procesos del runtime local (ADR-0002) con
  ciclo de vida limpio: arranque, salud, apagado.
- Precedente interno probado: el original ya tiene dos cáscaras Tauri 2
  (updater con `latest.json` en GitHub Releases, NSIS en español, CSP
  explícita) cuyas lecciones se heredan como patrón.
- Binario y RAM mínimos; instaladores `.msi`/`.exe` NSIS de serie.

**Negativas / mitigaciones**
- El webview depende de WebView2 (presente en Windows 10/11 actual; Tauri
  puede bootstrapearlo en el instalador — se decide en PC-F-F.1).
- El desarrollo local de la cáscara exige toolchain Rust; la CI compila en
  `windows-latest` de GitHub Actions, así que el repo no depende de la
  plataforma del desarrollador (PC-F-B/C documentan el flujo).
