# Overlay «adjuntos-locales» — almacén local de adjuntos del escritorio

**Sección que lo aplica:** PC-F-D.4 (adaptador local de adjuntos) · **Estado:**
Activo desde PC-F-D.4.

## Qué problema resuelve

En el pin (`995a8e45…`), TODOS los adjuntos de la suite — las fotos de obra, los
anexos de los expedientes (actas, contrato, ofertas, representantes, libro de
obra) y los adjuntos de documentos — viven en **Cloudinary**, un servicio
externo:

- Las rutas de servidor suben por `subirArchivoCloudinary` (FormData → API →
  la nube); sin las variables `CLOUDINARY_*` configuradas, **cada subida
  falla** con «Cloudinary no configurado».
- Los anexos del expediente suben DIRECTO del navegador a
  `api.cloudinary.com` (firmados por `/gestion/api/uploads/sign`), y
  `validar-url-anexo.ts` **rechaza** cualquier URL que no sea de la nube.

El escritorio es 100 % offline (ADR-0002): con la red cortada, ningún flujo de
adjuntos puede depender de un servicio externo. Este overlay los hace vivir en
**la carpeta del territorio de la configuración local del usuario**
(`%APPDATA%/construchub-suite-pc/adjuntos/<territorio>/` — la fija el sidecar
por la variable de entorno `CONSTRUHUB_ADJUNTOS_DIR`, una por perfil activo,
con el mismo aislamiento de ADR-0003 que la base de datos).

## Qué toca (y qué no)

| Pieza | Acción | Qué hace |
|---|---|---|
| `src/gestion/lib/cloudinary.ts` | **Mueve + sustituye** | El original va ÍNTEGRO a `cloudinary-remoto.ts`; el nuevo es un despachador de las MISMAS firmas: modo local → `almacen-local.ts`, modo remoto (la web) → el original tal cual |
| `src/gestion/lib/almacen-local.ts` | **Añade** | El adaptador: escribir/leer/borrar archivos con nombres canónicos (`<32hex>.<ext>` — nada hostil escapa de la carpeta), URL relativa `/gestion/api/adjuntos/archivo/…` |
| `src/gestion/lib/validar-url-anexo.ts` | **Reemplaza** | Acepta la URL local en modo local; la de Cloudinary se acepta SIEMPRE (los respaldos restaurados de producción traen URLs de la nube) |
| `src/app/gestion/api/adjuntos/archivo/route.ts` | **Añade** | El extremo local: `POST` (FormData → `{secure_url, public_id, bytes}`, la FORMA de respuesta de Cloudinary) y `GET` (el sondeo de modo del cliente) |
| `src/app/gestion/api/adjuntos/archivo/[nombre]/route.ts` | **Añade** | Sirve el archivo (con sesión, Content-Type por extensión, nombre canónico obligatorio) |
| `packages/modulo-construchub/src/lib/subida-directa.ts` | **Reemplaza** | La librería del cliente sondea el modo (`GET` del extremo local): local → el MISMO XHR con progreso al endpoint local; remoto → el flujo firmado del pin, intacto |

**Lo que NO toca:** las 10 rutas del original que suben/borran adjuntos
(importan del despachador con las mismas firmas — ni una línea cambia), los 6
formularios de anexos del expediente (usan la librería del cliente), el
repositorio de adjuntos (solo guarda metadata) y todo el resto del pin.

## El modo

- **Modo local** (escritorio): el sidecar exporta
  `CONSTRUHUB_ADJUNTOS_DIR=<config>/adjuntos/<territorio>` al proceso del
  servidor. Activa el despachador local y el sondeo del cliente.
- **Modo remoto** (web de producción en Vercel): sin la variable, el
  despachador delega en `cloudinary-remoto.ts` y la librería del cliente va a
  la firma + Cloudinary — **el comportamiento de la PWA no cambia en absoluto**.

## Reglas del contrato (overlays/README.md) que lo gobiernan

1. Este README documenta qué toca y por qué (regla 1). 2. Se aplica sobre
   `.vendor/` durante el build y se revierte al terminar — la reversión del
   `scripts/build.mjs` suma `git clean -fdq` desde PC-F-D.4 porque este overlay
   AÑADE archivos (los retira; los gitignored del build sobreviven) (regla 2).
3. Es pegamento de ALMACENAMIENTO, no parche de lógica: mismas firmas, mismas
   rutas consumidoras, la lógica de negocio del original intacta (regla 3).
4. Nada de secretos: la carpeta la decide el runtime del usuario, no este
   overlay (regla 4). 5. La CI lo aplica en cada build del job `build` y la
   prueba del criterio de PC-F-D.4 (`tests/adjuntos.rs`) corre contra el
   artefacto que lo trae (regla 5).

## La parte que sigue (documentada en la bitácora de la sesión)

La subida DIFERIDA a Cloudinary («solo si el perfil lo pide y hay red», Plan
Maestro PC-F-D.4) queda para la segunda mitad de la sección: este overlay
resuelve el almacén local y el criterio (alta de obra con foto con la red
cortada, adjunto local); el motor de subida diferida interlocka con los
perfiles y con PC-F-E — su diseño se documenta en `ESTADO-ACTUAL.md`.

## Actualizar el pin

`aplicar.mjs` verifica anclas exactas (la importación del SDK en
`cloudinary.ts`, la expresión de `validar-url-anexo.ts`, el XHR de
`subida-directa.ts`): si una ventana del pin mueve esos archivos, el overlay
falla ruidosamente y su actualización es parte de PC-F-G.4.
