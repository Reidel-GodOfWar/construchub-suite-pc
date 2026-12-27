# Espique B.3 — binarios portables de PostgreSQL embebido para Windows

**Sección:** PC-F-B.3 (paralela, en curso — este espique NO la cierra) ·
**Fecha:** 2026-12-27 (sesión 10) · **Autor:** GLM (z.ai) ·
**Orquestador:** Reidel Alcántara Castellano

## Qué decide este espique

La mitad «**elección de binarios portables** + **medición de tamaño
documentada**» del criterio de PC-F-B.3 (Plan Maestro §5): qué línea de
binarios de PostgreSQL para Windows consume el clúster embebido del
escritorio, con qué URL reproducible, y cuánto pesa de verdad. La otra
mitad del criterio («PG local acepta conexiones TCP; arranque/parada
limpios sin servicios ni permisos elevados; arranque en frío medido»)
exige ejecutar los binarios sobre Windows y queda para el cierre de la
sección en el runner `windows-latest` de la CI.

## La elección: la línea embedded-postgres de zonky, por Maven Central

| Decisión | Valor |
|---|---|
| Línea | `io.zonky.test:embedded-postgres-binaries-windows-amd64` (los binarios EDB re-empaquetados, estripados y PORTABLES — la línea `embedded-postgres` que el Plan Maestro nombra) |
| Versión elegida | **17.12.0** (major 17: la misma de los PG efímeros de las pruebas de la CI y del entorno del agente) |
| URL reproducible | `https://repo1.maven.org/maven2/io/zonky/test/postgres/embedded-postgres-binaries-windows-amd64/17.12.0/embedded-postgres-binaries-windows-amd64-17.12.0.jar` |
| SHA-256 del artefacto | `bebadbe868ed53adb1c12033a381e41005915205ea9fedaa2349f5467fa7016b` |

**Por qué esta línea y no el zip directo de EDB** (`get.enterprisedb.com`):

1. **Es la línea que el plan exige** («línea embedded-postgres», Plan Maestro
   §5/B.3): la que consumen las pruebas embebidas de Java del ecosistema,
   mantenida y versionada por versión de PG.
2. **Maven Central es reproducible por URL y verificable por hash** — el
   artefacto de una versión es inmutable y publica sus `sha1/sha256/sha512`.
   El zip de EDB vive tras una CDN que este entorno NO alcanza (403 de
   CloudFront, constatado en la sesión 10) y su URL no lleva firma de
   versión verificable: la reproducción quedaría a fe de la CDN.
3. **El paquete ya es PORTABLE a propósito**: dentro del jar viaja
   `postgres-windows-x86_64.txz` con el trío del flujo de B.3 completo —
   `initdb.exe`, `postgres.exe`, `pg_ctl.exe` — y TODAS las DLLs de las que
   dependen (ICU 67, OpenSSL 3, libpq, libxml2, zstd…): se descomprime en
   una carpeta y corre, **sin instalador, sin servicios de Windows y sin
   permisos elevados** — exactamente el requisito de la sección.
4. **Está estripado de lastre**: sin pgAdmin, sin documentación HTML, sin
   instalador NSIS — solo servidor + utilidades de consola.

## Medición de tamaño (constatada, no estimada)

Medición real del artefacto 17.12.0 descargado y desempaquetado en la
sesión 10 (Linux descomprime el paquete igual que Windows: son archivos):

| Métrica | Valor |
|---|---|
| Descarga (jar de Maven Central) | 23.884.116 bytes ≈ **22,8 MiB** |
| Transporte interno (txz) | 23.876.440 bytes |
| **En disco, extraído** | **105.189.600 bytes ≈ 100,3 MiB** |
| `bin/` (exe + DLL) | 70.511.792 bytes (≈ 67,3 MiB) |
| `lib/` | 8.308.968 bytes (≈ 7,9 MiB) |
| `share/` (incluye `timezonesets`, locales) | 26.368.840 bytes (≈ 25,1 MiB) |
| Ejecutables Windows verificados | `postgres.exe`, `initdb.exe`, `pg_ctl.exe` — **PE32+ x86-64** (firma de archivo constatada: «PE32+ executable for MS Windows 6.00, x86-64») |

**Para el riesgo del Plan Maestro («peso del instalador», Alta/Medio):** el
componente PostgreSQL del escritorio aporta **~23 MiB de transporte y
~100 MiB en disco** (los ~25 MiB de `share/` se pueden recortar aún más
recortando locales no necesarios cuando la sección cierre — decisión que
se tomará con la medición en frío real, no antes).

**Comparación con el riesgo previsto:** el peso medido está por debajo del
temido (los ~360 MiB del instalador gráfico completo de EDB) gracias al
estripado de la línea embedded-postgres: es el dato que faltaba para la
«decisión informada del orquestador» del riesgo del plan.

## Lo que queda de B.3 (la sección sigue ABIERTA)

> **Cierre (sesión 11, 2026-12-27):** esta lista se saldó completa — el pin
> vive en `scripts/pg.pin.json`, el pegamento `scripts/pg-embebido.mjs`
> materializa y gobierna el clúster, y el job `pg-windows` de la CI corrió
> el criterio en `windows-latest` con las mediciones publicadas en la
> [bitácora de la sesión 11](../bitacora/2026-12-27-sesion-11-pc-f-b-3.md).
> El texto de abajo queda como la foto del momento del espique.

1. **El clúster embebido en `%APPDATA%`**: `initdb -D …%APPDATA%…` con
   usuario sin permisos elevados, `postgres.exe`/`pg_ctl.exe` con puerto
   dinámico y escucha solo en `127.0.0.1` — el MISMO patrón del clúster
   efímero de las pruebas (`tests/comun/mod.rs`), pero residente en la
   configuración del usuario (directriz 2: nada en el repo).
2. **Arranque/parada limpios sin servicios**: apagar con `pg_ctl stop`
   (o EOF/modo inmediato) al cerrar la ventana — sin servicio de Windows
   registrado jamás.
3. **La prueba del criterio en `windows-latest`**: los binarios son PE de
   Windows y no corren en el Linux del agente — la corrida que atestigua
   «PG local acepta conexiones TCP» y mide el **arranque en frío** corre en
   el runner de Windows de la CI (job que se suma al cerrar la sección),
   con la medición publicada en la bitácora.
4. **La integración con el motor**: la guarda de PG de C.2 ya espera una
   URL local por TCP — el clúster embebido entra por ESA misma puerta
   (nada del motor cambia); y mientras B.3 no aterrice, la página
   «fallo-base» de C.4 sigue siendo la guía del usuario cuya base no
   responde.
5. **Cómo llegan los binarios a la máquina del usuario**: por SCRIPT de
   pegamento que materializa el artefacto pineado (URL + SHA-256 de esta
   tabla) en la carpeta local de la app — el mismo patrón del vendor del
   original (ADR-0004): los binarios JAMÁS viven en el repo.

## Nota de método

- Descarga y medición ejecutadas y documentadas el mismo día (directriz 4
  y 6); sin secretos de por medio (Maven Central es público — directriz 2).
- El original no se tocó (ADR-0004) ni el repo carga binario alguno: el
  espique descargó a un temporal del agente y lo limpió; la elección queda
  documentada aquí para la sesión de cierre de B.3.
