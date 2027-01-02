// =============================================================================
// MIGRACIONES AL PRIMER ARRANQUE POR PERFIL — PC-F-D.1
// =============================================================================
// QUÉ HACE: prepara la base de datos del TERRITORIO (la base del perfil
// activo) antes de arrancar la suite, en dos pasos idempotentes:
//
//   1. CREACIÓN de la base del territorio: `CREATE DATABASE` contra la base
//      de mantenimiento («postgres») si la base del perfil aún no existe —
//      el 42P04 (duplicate_database) NO es error: significa «ya existía».
//   2. MIGRACIONES del original SOLO SI FALTAN: consulta la tabla
//      `_prisma_migrations` de la base del territorio (la verdad única que
//      el propio `prisma migrate deploy` deja) y la compara con las
//      migraciones que trae la FUENTE (apps/plataforma/prisma/migrations
//      del VENDOR del pin en desarrollo, o su copia VERBATIM en el kit del
//      paquete instalado — PC-F-F.1; ADR-0004: el original es el dueño
//      único de las migraciones, este repo jamás las bifurca):
//        - si TODAS las del disco ya están registradas → NADA que hacer:
//          ni se lanza pnpm ni se re-aplica migración alguna (el segundo
//          arranque no re-aplica nada — criterio literal de la sección);
//        - si falta alguna (primer arranque del perfil, base borrada, o el
//          pin adelantó migraciones nuevas) → `pnpm exec prisma migrate
//          deploy` (el mismo comando de C.2, que aplica SOLO lo que falta)
//          y re-verificación de que la base quedó al día.
//
// POR QUÉ la verdad vive en la BASE y no en un archivo-marcador junto a
// perfiles.json: un marcador puede mentir (la base borrada, el clúster
// re-iniciado, el pin movido lo dejan viejo) y un arranque que «se salta»
// migraciones sobre una base que NO las tiene entrega una suite rota.
// `_prisma_migrations` NO puede mentir: es la propia tabla con la que prisma
// decide qué aplicar. Consultarla cuesta una conexión TCP de milisegundos;
// lanzar pnpm+prisma para que digan «no pending migrations» cuesta segundos
// por CADA arranque — D.1 convierte esa corrida diaria en la del PRIMER
// arranque por perfil y en nada en los siguientes, sin arriesgar la verdad.
//
// POR QUÉ el cliente del protocolo vive en protocolo_pg.rs desde PC-F-D.2:
// nació aquí (crear la base exige hablar con el servidor ANTES de que exista
// base migrada alguna, y la línea de binarios de B.3 no trae createdb ni
// psql); la semilla del arranque vacío (PC-F-D.2) necesita el MISMO cliente
// para contar usuarios e insertar el administrador inicial, así que el
// cliente pasó a módulo compartido — misma decisión, dos consumidores.
//
// CONVENCIONES DE LA SUITE que respeta:
//   - ADR-0002/0003: la base es LOCAL y por TERRITORIO (una por perfil);
//     la guarda anti-Neon se aplica en el análisis del DSN (protocolo_pg).
//   - ADR-0004: las migraciones se corren del VENDOR del pin, tal cual; la
//     lista contra la que se decide también sale del vendor — nada se
//     bifurca ni se traduce.
//   - Directriz 2 (AGENTS.md): la URL de la base viaja por entorno del
//     proceso, jamás por la línea de comandos; los diagnósticos pasan por el
//     filtro de secretos del motor (enmudecer_texto) y este módulo no
//     imprime contraseña alguna (la conexión la usa, jamás la dice).
//   - Directriz 1: comentarios en español explicando QUÉ, POR QUÉ y con qué
//     convención se alinea cada pieza; errores en español con la causa real.
// =============================================================================
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use crate::protocolo_pg::{analizar_dsn, entrecomillar_identificador, ClientePg, DsnPg};
use crate::{Cancelacion, Configuracion, Fallo, Registro};

// ---------- constantes ---------------------------------------------------------

/** Base de mantenimiento del clúster: contra ella se conecta el CREATE. */
const BASE_MANTENIMIENTO: &str = "postgres";

// ---------- migraciones del disco: el kit del paquete o el vendor del pin -------

/** De dónde salen el CLI del prisma y las migraciones del original
 *  (PC-F-F.1): el PAQUETE instala su propio kit — `migraciones/` con el
 *  prisma de la versión del pin, SU prisma.config.ts y SUS carpetas
 *  prisma/{schema.prisma,migrations} copiadas VERBATIM del vendor por
 *  scripts/empaquetar.mjs (ADR-0004 intacto: los bits son los del clon,
 *  nada se bifurca) — y el desarrollo sigue usando el vendor de siempre.
 *  La presencia del node_modules del kit decide: la FORMA del paquete es
 *  el hecho, sin bandera alguna (el instalador pone lo uno o el otro,
 *  jamás ambos). */
enum FuenteMigraciones {
    /// El kit del paquete instalado (`<raiz>/migraciones`): el prisma CLI
    /// corre con el Node del paquete (`runtime/node.exe`), sin pnpm ni
    /// vendor en la máquina del usuario.
    Kit(PathBuf),
    /// El vendor del clon del pin (`apps/plataforma`): pnpm de siempre.
    Vendor(PathBuf),
}

/** La carpeta del vendor donde viven el CLI y las migraciones del original
 *  (la MISMA que usa el paso de deploy de C.2: apps/plataforma del clon). */
fn carpeta_app_vendor(raiz: &Path) -> PathBuf {
    raiz.join(".vendor")
        .join("construchub-suite")
        .join("apps")
        .join("plataforma")
}

/** Resuelve la fuente de migraciones por la forma de la raíz (ver el enum):
 *  kit si `<raiz>/migraciones/node_modules` existe, vendor si no. */
fn fuente_migraciones(raiz: &Path) -> FuenteMigraciones {
    let kit = raiz.join("migraciones");
    if kit.join("node_modules").is_dir() {
        FuenteMigraciones::Kit(kit)
    } else {
        FuenteMigraciones::Vendor(carpeta_app_vendor(raiz))
    }
}

/** La carpeta prisma/migrations de la fuente resuelta (kit o vendor). */
fn carpeta_migraciones(fuente: &FuenteMigraciones) -> PathBuf {
    fuente_dir(fuente).join("prisma").join("migrations")
}

/** El directorio raíz de la fuente (el kit o la app del vendor). */
fn fuente_dir(fuente: &FuenteMigraciones) -> &Path {
    match fuente {
        FuenteMigraciones::Kit(kit) => kit,
        FuenteMigraciones::Vendor(vendor) => vendor,
    }
}

/** Lista las migraciones que trae la fuente (kit del paquete o vendor del
 *  pin): los DIRECTORIOS de prisma/migrations (migration_lock.toml y demás
 *  archivos planos no son migraciones). El orden es el del nombre de
 *  carpeta, el mismo con que prisma las registra en _prisma_migrations. */
fn listar_migraciones_disco(raiz: &Path) -> Result<Vec<String>, String> {
    let fuente = fuente_migraciones(raiz);
    let carpeta = carpeta_migraciones(&fuente);
    let pista = match &fuente {
        FuenteMigraciones::Kit(_) => {
            "el paquete quedó a medias (falta el kit de migraciones)".into()
        }
        FuenteMigraciones::Vendor(_) => "¿se corrió node scripts/build.mjs? (ADR-0004: las \
             migraciones viven en el clon del pin)"
            .to_string(),
    };
    let entradas = std::fs::read_dir(&carpeta).map_err(|_| {
        format!(
            "no se pudo leer el árbol de migraciones ({}) — {pista}",
            carpeta.display()
        )
    })?;
    let mut nombres: Vec<String> = Vec::new();
    for entrada in entradas.flatten() {
        if entrada
            .metadata()
            .map(|meta| meta.is_dir())
            .unwrap_or(false)
        {
            nombres.push(entrada.file_name().to_string_lossy().into_owned());
        }
    }
    if nombres.is_empty() {
        let de = match &fuente {
            FuenteMigraciones::Kit(_) => "el kit del paquete",
            FuenteMigraciones::Vendor(_) => "el vendor",
        };
        return Err(format!(
            "{de} no trae migración alguna en {} — el pin está incompleto o corrupto",
            carpeta.display()
        ));
    }
    nombres.sort();
    Ok(nombres)
}

/** Las migraciones que la base del territorio ya tiene registradas: la
 *  tabla _prisma_migrations del prisma del original (finished_at no nulo y
 *  sin rollback = aplicadas de verdad). Una base sin la tabla (42P01,
 *  undefined_table) NO es error: es un primer arranque — devuelve vacío. */
fn migraciones_aplicadas(dsn: &DsnPg) -> Result<HashSet<String>, String> {
    let mut cliente = ClientePg::conectar(dsn, &dsn.base)?;
    let respuesta = cliente.consultar(
        "SELECT migration_name FROM _prisma_migrations \
         WHERE finished_at IS NOT NULL AND rolled_back_at IS NULL",
    );
    cliente.terminar();
    match respuesta {
        Ok(respuesta) => Ok(respuesta
            .filas
            .into_iter()
            .filter_map(|fila| fila.into_iter().next().flatten())
            .collect()),
        // Tabla ausente: la base nació (la acabamos de crear o vino vacía) —
        // prisma la llena en su primera corrida.
        Err(error) if error.es("42P01") => Ok(HashSet::new()),
        Err(error) => Err(format!(
            "no se pudo leer el estado de las migraciones en la base «{}»: {error}",
            dsn.base
        )),
    }
}

/** Crea la base del territorio si no existe: CREATE DATABASE contra la base
 *  de mantenimiento; el 42P04 (duplicate_database) es «ya existía». Devuelve
 *  si la creó ESTA corrida (el registro lo pinta: primer arranque o no). */
fn crear_base_si_falta(dsn: &DsnPg) -> Result<bool, String> {
    // La base de mantenimiento no se crea: existe por definición del clúster
    // (y crearla sería el 42P04 garantizado — ahorrarse la conexión).
    if dsn.base == BASE_MANTENIMIENTO {
        return Ok(false);
    }
    let identificador = entrecomillar_identificador(&dsn.base)?;
    let mut cliente = ClientePg::conectar(dsn, BASE_MANTENIMIENTO)?;
    let sql = format!("CREATE DATABASE {identificador}");
    let respuesta = cliente.consultar(&sql);
    cliente.terminar();
    match respuesta {
        Ok(_) => Ok(true),
        // Ya existía: exactamente la idempotencia que el paso promete.
        Err(error) if error.es("42P04") => Ok(false),
        Err(error) => Err(format!(
            "no se pudo crear la base del territorio «{}»: {error}",
            dsn.base
        )),
    }
}

// ---------- el paso completo (creación + decisión + deploy) ----------------------

/** Prepara la base del territorio para ESTE arranque: la crea si falta,
 *  compara las migraciones registradas con las del vendor del pin y lanza
 *  `prisma migrate deploy` SOLO si falta alguna. Todo lo que pasa queda
 *  pintado en el registro del arranque (las líneas son la evidencia del
 *  criterio: «creada», «primera vez», «no re-aplica nada»). */
pub(crate) fn preparar(
    cfg: &Configuracion,
    cancelacion: &Cancelacion,
    registro: &Registro,
) -> Result<(), Fallo> {
    if cancelacion.load(std::sync::atomic::Ordering::Relaxed) {
        return Err(Fallo::Cancelado);
    }
    let inicio = Instant::now();

    // El DSN del perfil (usuario/contraseña/base además del host:puerto que
    // la guarda ya vigiló) — los fallos de FORMA son de configuración, igual
    // que en esperar_postgres.
    let dsn = analizar_dsn(&cfg.pg_url).map_err(Fallo::Configuracion)?;

    // 1. Las migraciones que trae el vendor del pin (la lista contra la que
    //    se decide — ADR-0004: sale del clon, no de una copia propia).
    let del_disco = listar_migraciones_disco(&cfg.raiz)
        .map_err(|detalle| Fallo::PreparacionBase { detalle })?;
    let total = del_disco.len();

    // 2. La base del territorio existe (o nace aquí — primer arranque).
    let creada = crear_base_si_falta(&dsn).map_err(|detalle| Fallo::PreparacionBase { detalle })?;
    if dsn.base == BASE_MANTENIMIENTO {
        registro.agregar(format!(
            "· orquestación: la base del perfil es la de mantenimiento («{BASE_MANTENIMIENTO}»): \
             no se crea"
        ));
    } else if creada {
        registro.agregar(format!(
            "· orquestación: base del territorio «{}» creada (primer arranque del perfil)",
            dsn.base
        ));
    } else {
        registro.agregar(format!(
            "· orquestación: base del territorio «{}» ya existía",
            dsn.base
        ));
    }

    // 3. ¿Qué le falta a la base? La tabla del propio prisma responde.
    let aplicadas =
        migraciones_aplicadas(&dsn).map_err(|detalle| Fallo::PreparacionBase { detalle })?;
    let faltan: Vec<&String> = del_disco
        .iter()
        .filter(|nombre| !aplicadas.contains(*nombre))
        .collect();

    // 4. NADA que re-aplicar: el segundo arranque (y todos los siguientes)
    //    no lanzan pnpm ni tocan migración alguna — criterio literal de
    //    PC-F-D.1. La verificación fue contra la verdad de la base, no
    //    contra un marcador que pueda quedar viejo.
    if faltan.is_empty() {
        registro.agregar(format!(
            "· orquestación: migraciones ya estaban aplicadas ({}/{total}) — este arranque no \
             re-aplica nada ({:.1} s sin tocar prisma)",
            aplicadas.len(),
            inicio.elapsed().as_secs_f32()
        ));
        return Ok(());
    }

    // 5. Falta al menos una (primer arranque del perfil, base nueva, o el
    //    pin adelantó migraciones): el MISMO deploy de C.2 desde la FUENTE
    //    resuelta — el kit del paquete (F.1: prisma del pin con el Node
    //    del paquete, sin vendor en la máquina del usuario) o el vendor de
    //    siempre (desarrollo) — con DATABASE_URL por entorno del proceso
    //    (directriz 2).
    let fuente = fuente_migraciones(&cfg.raiz);
    let carpeta = fuente_dir(&fuente).to_path_buf();
    let lanzamiento = match &fuente {
        // El kit: node <kit>/node_modules/prisma/build/index.js migrate
        // deploy, con cwd=<kit> — prisma.config.ts (copiado del vendor)
        // fija schema y carpeta de migraciones por rutas relativas.
        FuenteMigraciones::Kit(kit) => {
            let cli = kit
                .join("node_modules")
                .join("prisma")
                .join("build")
                .join("index.js");
            if !cli.is_file() || !kit.join("prisma.config.ts").is_file() {
                return Err(Fallo::PreparacionBase {
                    detalle: "el kit de migraciones del paquete quedó incompleto (falta el \
                              CLI de prisma o su prisma.config.ts) — reinstalar la app"
                        .into(),
                });
            }
            Command::new(super::programa_node(&cfg.raiz))
                .arg(&cli)
                .args(["migrate", "deploy"])
                .current_dir(kit)
                .env("DATABASE_URL", &cfg.pg_url)
                .output()
        }
        // El vendor: pnpm de siempre (la vía de C.2 y del desarrollo).
        FuenteMigraciones::Vendor(app) => {
            if !app.join("node_modules").is_dir() {
                return Err(Fallo::PreparacionBase {
                    detalle: "el vendor no está instalado (falta node_modules de \
                              apps/plataforma) — correr antes: node scripts/build.mjs"
                        .into(),
                });
            }
            Command::new("pnpm")
                .args(["exec", "prisma", "migrate", "deploy"])
                .current_dir(app)
                .env("DATABASE_URL", &cfg.pg_url)
                .output()
        }
    };
    let salida = match lanzamiento {
        Ok(s) => s,
        Err(fallo) => {
            let (programa, pista) = match &fuente {
                FuenteMigraciones::Kit(_) => (
                    "el Node del paquete",
                    "el kit del instalador quedó a medias — reinstalar la app",
                ),
                FuenteMigraciones::Vendor(_) => (
                    "pnpm",
                    "la versión exacta del original la instala node scripts/build.mjs",
                ),
            };
            return Err(Fallo::Migraciones {
                carpeta,
                salida: format!("no se pudo lanzar {programa} ({fallo}) — {pista}"),
            });
        }
    };
    if !salida.status.success() {
        let texto = format!(
            "{}{}",
            String::from_utf8_lossy(&salida.stdout),
            String::from_utf8_lossy(&salida.stderr)
        );
        let recorte = super::enmudecer_texto(&cfg.pg_url, &texto);
        // La cola de la salida (últimas 15 líneas): prisma resume allí el
        // fallo — misma decisión de diagnóstico que C.2.
        let todas: Vec<&str> = recorte.lines().collect();
        let desde = todas.len().saturating_sub(15);
        return Err(Fallo::Migraciones {
            carpeta,
            salida: todas[desde..].join("\n"),
        });
    }

    // 6. Re-verificación contra la MISMA verdad del paso 3: el deploy dice
    //    «ok» y la base debe registrar TODO lo que trae el disco — si no,
    //    el arranque NO continúa con una suite a medio migrar.
    let aplicadas_tras =
        migraciones_aplicadas(&dsn).map_err(|detalle| Fallo::PreparacionBase { detalle })?;
    if del_disco
        .iter()
        .any(|nombre| !aplicadas_tras.contains(nombre))
    {
        return Err(Fallo::PreparacionBase {
            detalle: format!(
                "el deploy terminó bien pero la base «{}» sigue sin registrar todas las \
                 migraciones del pin ({}/{total}) — ¿falló algo a mitad del registro?",
                dsn.base,
                aplicadas_tras.len()
            ),
        });
    }
    registro.agregar(format!(
        "· orquestación: migraciones del original aplicadas (primera vez: {total}) — ok \
         ({:.1} s)",
        inicio.elapsed().as_secs_f32()
    ));
    Ok(())
}

// ---------- pruebas unitarias (std puro, sin PostgreSQL) -------------------------
#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lista_solo_directorios_de_migraciones_del_disco() {
        // Un árbol mínimo con la FORMA del vendor: la app del pin vive en
        // .vendor/construchub-suite/apps/plataforma (la MISMA ruta que usa el
        // paso de deploy de este módulo) y sus migraciones son DIRECTORIOS
        // (los que prisma considera migraciones); un archivo suelto
        // (migration_lock.toml) NUNCA es migración.
        let dir = std::env::temp_dir().join(format!(
            "migraciones-disco-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
        ));
        let app = dir
            .join(".vendor")
            .join("construchub-suite")
            .join("apps")
            .join("plataforma");
        let migraciones = app.join("prisma").join("migrations");
        std::fs::create_dir_all(migraciones.join("20260101000000_segunda")).unwrap();
        std::fs::create_dir_all(migraciones.join("0_init")).unwrap();
        std::fs::write(migraciones.join("migration_lock.toml"), "# prueba").unwrap();

        let nombres = listar_migraciones_disco(&dir).unwrap();
        assert_eq!(
            nombres,
            vec!["0_init".to_string(), "20260101000000_segunda".to_string()],
            "solo directorios, en el orden del nombre"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn lista_migraciones_rechaza_vendor_sin_arbol() {
        // Sin el árbol de migraciones: el fallo es claro (¿build.mjs?) — un
        // vendor incompleto jamás se procesa en silencio.
        let dir = std::env::temp_dir().join(format!(
            "migraciones-vacio-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let fallo = listar_migraciones_disco(&dir).unwrap_err();
        assert!(
            fallo.contains("migraciones"),
            "el fallo cita el árbol: {fallo}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /** La fuente se decide por la FORMA de la raíz (PC-F-F.1): el kit del
     *  paquete manda cuando su node_modules existe; sin kit, el vendor de
     *  siempre. Sin banderas: quien instala decide poniendo una forma u
     *  otra — esta prueba clava el contrato. */
    #[test]
    fn la_fuente_de_migraciones_es_el_kit_del_paquete_cuando_existe() {
        let raiz = std::env::temp_dir().join(format!(
            "migraciones-fuente-{}-{}",
            std::process::id(),
            "kit"
        ));
        let _ = std::fs::remove_dir_all(&raiz);
        // Sin kit: la fuente es el vendor.
        assert!(matches!(
            fuente_migraciones(&raiz),
            FuenteMigraciones::Vendor(_)
        ));
        // Con el node_modules del kit: la fuente es el kit (y SU carpeta de
        // migraciones — la copia verbatim del vendor, no la del vendor).
        let kit = raiz.join("migraciones");
        std::fs::create_dir_all(kit.join("node_modules")).expect("no se pudo crear el kit");
        let FuenteMigraciones::Kit(resuelta) = fuente_migraciones(&raiz) else {
            panic!("el kit presente no ganó la resolución de la fuente");
        };
        assert_eq!(resuelta, kit);
        assert_eq!(
            carpeta_migraciones(&fuente_migraciones(&raiz)),
            kit.join("prisma").join("migrations")
        );
        let _ = std::fs::remove_dir_all(&raiz);
    }
}
