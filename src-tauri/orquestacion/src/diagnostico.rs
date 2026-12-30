// =============================================================================
// DIAGNÓSTICO DEL RUNTIME LOCAL — PC-F-C.4 (páginas de estado y diagnóstico)
// =============================================================================
// QUÉ HACE: decide, a partir de un fallo del motor (`Fallo` de la
// orquestación, `FalloPerfiles` del registro territorial) o de la muerte
// observada de un runtime ya listo, QUÉ página local de la cáscara le
// corresponde al usuario, y arma el diagnóstico que esa página pinta:
//
//   Fallo::PgInalcanzable                  →  /fallo-base/         (la base del
//   territorio no responde — guía específica de la base de datos)
//   FalloPerfiles (registro perfiles.json) →  /fallo-perfiles/     (registro
//   dañado — guía de reparación del archivo)
//   Fallo::Sidecar/TopeArranque/Migraciones/PreparacionBase/UrlInvalida/Config…  →
//   /fallo-arranque/  (el arranque del runtime no completó — diagnóstico
//   íntegro del motor)
//   muerte tras quedar listo (esperar_muerte)  →  /fallo-muerte/   (la suite
//   quedó lista y murió sola — registro reciente + código de salida)
//
// POR QUÉ en el MOTOR y no en la cáscara: el mapeo «fallo → página» es lógica
// de DATO pura (una función sobre los enums del propio motor, sin ventana
// alguna) y el criterio de la sección — CADA fallo inyectado muestra SU
// página — se prueba aquí con `cargo test` donde haya Rust y Node, sin las
// librerías WebView que Tauri 2 exige. La cáscara solo consume: falla el
// arranque → `pagina_de_fallo` → navegar al `camino()` que devuelve esta
// pieza. Ningún «creo que existe» de API de ventana en el camino del
// diagnóstico: la parte frágil (decidir) queda probada aquí; la cáscara solo
// navega, que ya sabe hacer desde C.3.
//
// POR QUÉ `Fallo::Cancelado` no tiene página: la cancelación solo ocurre
// cuando el usuario cierra la ventana a mitad del arranque o conmuta de
// territorio — en ambos casos la app está SALIENDO de esa pantalla o
// navegando a la de arranque; una página de error para un apagado pedido a
// propósito sería ruido. `pagina_de_fallo` devuelve None y la cáscara no
// navega (el apagado/cierre ya está en marcha).
//
// POR QUÉ el detalle viaja como el `Display` del fallo: el motor ya redactó
// cada variante en español con su diagnóstico completo (C.2): la URL
// enmudecida de la base, el tope agotado, las últimas líneas del registro del
// hijo. Duplicar esa redacción aquí sería escribir dos veces la misma verdad
// — el diagnóstico de la página ES el del motor, tal cual.
//
// CONVENCIONES DE LA SUITE que respeta:
//   - Directriz 1: comentarios en español explicando QUÉ, POR QUÉ y con qué
//     convención se alinea cada pieza.
//   - Directriz 2: el diagnóstico ya llega enmudecido desde el motor (las
//     líneas del hijo pasan por el filtro del registro de C.2); aquí no se
//     copia NADA íntegro de URL con clave.
//   - C.4 del plan: las páginas son estáticas como el resto — este módulo
//     solo produce DATO (título, detalle, registro, territorio, código);
//     pintarlo es asunto de la página y de su JS bajo la CSP.
// =============================================================================
use crate::perfiles::FalloPerfiles;
use crate::Fallo;

// ---------- las páginas de estado ----------------------------------------------

/// Las CUATRO páginas locales de diagnóstico de la cáscara: una por clase de
/// fallo — el criterio de la sección es literal («cada fallo inyectado en
/// pruebas muestra su página correcta»), así que la página es un valor de
/// este enum y no un booleano genérico «algo falló».
///
/// El camino (`camino`) es relativo al origen local de la cáscara (la
/// ventana abre en /arranque/index.html y `navegar_local` sustituye el
/// camino del origen): mismas rutas que usan el menú y el primer uso desde
/// C.3 — jamás una URL absoluta de plataforma.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaginaEstado {
    /// El arranque del runtime no completó (sidecar, tope, migraciones,
    /// URL inválida, configuración): diagnóstico íntegro del motor.
    ArranqueFallido,
    /// La base de datos del territorio no aceptó conexiones TCP (guarda de
    /// PostgreSQL agotada): guía específica — ¿está arriba el servidor local?
    BaseInalcanzable,
    /// El registro de territorios (perfiles.json) está dañado: guía de
    /// reparación del archivo y su ruta exacta.
    PerfilesDanados,
    /// El runtime quedó LISTO y murió después solo (crash tras servir):
    /// código de salida y registro reciente de sus últimas líneas.
    RuntimeMuerto,
}

impl PaginaEstado {
    /// Camino de la página dentro de `paginas/` de la cáscara — el que
    /// `navegar_local` recibe y el que las pruebas verifican contra el árbol
    /// real de assets (que la página EXISTE, no solo que el nombre sale).
    pub fn camino(self) -> &'static str {
        match self {
            PaginaEstado::ArranqueFallido => "/fallo-arranque/index.html",
            PaginaEstado::BaseInalcanzable => "/fallo-base/index.html",
            PaginaEstado::PerfilesDanados => "/fallo-perfiles/index.html",
            PaginaEstado::RuntimeMuerto => "/fallo-muerte/index.html",
        }
    }

    /// Título humano de la página (español de Cuba — el que encabeza el
    /// diagnóstico en pantalla y el que viaja al registro de la cáscara).
    pub fn titulo(self) -> &'static str {
        match self {
            PaginaEstado::ArranqueFallido => "No se pudo arrancar la suite local",
            PaginaEstado::BaseInalcanzable => "La base de datos del territorio no responde",
            PaginaEstado::PerfilesDanados => "El registro de territorios está dañado",
            PaginaEstado::RuntimeMuerto => "La suite local se detuvo de forma inesperada",
        }
    }
}

// ---------- el mapeo fallo → página ----------------------------------------------

/// Página que le corresponde a un fallo de la orquestación (`arrancar`):
/// la base inalcanzable tiene SU página (la guía de la base de datos es
/// distinta de la del arranque del servidor); el resto del fallo de arranque
/// compone la página general con el diagnóstico íntegro. `None` para la
/// cancelación: es un apagado pedido a propósito (ventana cerrada o
/// conmutación), no un fallo que el usuario deba ver.
pub fn pagina_de_fallo(fallo: &Fallo) -> Option<PaginaEstado> {
    match fallo {
        Fallo::PgInalcanzable { .. } => Some(PaginaEstado::BaseInalcanzable),
        // La cancelación no es un fallo del usuario: la ventana se cerró o el
        // runtime se conmuta — la cáscara ya está saliendo de ahí.
        Fallo::Cancelado => None,
        // El resto (sidecar muerto antes del listo, tope agotado, migraciones,
        // preparación de la base del territorio, semilla del usuario inicial,
        // URL inválida, configuración) compone la página general de arranque
        // con el diagnóstico del motor tal cual.
        Fallo::Sidecar { .. }
        | Fallo::TopeArranque { .. }
        | Fallo::Migraciones { .. }
        | Fallo::PreparacionBase { .. }
        | Fallo::Semilla { .. }
        | Fallo::UrlInvalida { .. }
        | Fallo::Configuracion(_) => Some(PaginaEstado::ArranqueFallido),
    }
}

/// Página del fallo del registro territorial: TODO `FalloPerfiles` (leer,
/// escribir, JSON malformado, dato inválido, perfil desconocido) lleva a la
/// página de perfiles dañados — el usuario necesita la RUTA del archivo y el
/// detalle del análisis para repararlo a mano.
pub fn pagina_de_perfiles(_fallo: &FalloPerfiles) -> PaginaEstado {
    PaginaEstado::PerfilesDanados
}

// ---------- el diagnóstico que pinta la página --------------------------------------

/// El diagnóstico completo de un fallo: lo que la página local pinta y lo
/// que soporte técnico necesita si el problema persiste. La cáscara lo guarda
/// en su estado al FALLAR (o al observar la muerte) y la página lo lee por
/// IPC (`diagnostico_leer`) — las páginas son estáticas, el dato viaja por
/// el puente.
#[derive(Debug, Clone)]
pub struct Diagnostico {
    /// Qué página le corresponde (la cáscara navega a su `camino()`).
    pub pagina: PaginaEstado,
    /// Título humano del diagnóstico (el de la página).
    pub titulo: String,
    /// El diagnóstico íntegro en español (el `Display` del fallo o el
    /// armado de la muerte): ya llega enmudecido desde el motor.
    pub detalle: String,
    /// Código de salida observado (solo la muerte tras listo lo trae).
    pub codigo: Option<i32>,
    /// Últimas líneas del registro del runtime (la muerte tras listo las
    /// trae del registro en anillo de C.2; los fallos de arranque ya
    /// embeben las suyas en el propio `Display`).
    pub registro: Vec<String>,
    /// Territorio que estaba arrancando/sirviendo (None si ni siquiera se
    /// pudo leer — p. ej. el propio registro dañado).
    pub territorio: Option<String>,
}

/// Diagnóstico de un fallo de la ORQUESTACIÓN (arrancar falló): el detalle
/// es el `Display` del fallo — ya trae la URL enmudecida, los topes y las
/// últimas líneas del registro del hijo según la variante.
pub fn diagnostico_de_fallo(fallo: &Fallo, territorio: Option<&str>) -> Diagnostico {
    let pagina = pagina_de_fallo(fallo)
        // Canción de nunca acabar: `diagnostico_de_fallo` se llama tras
        // descartar la cancelación (la cáscara comprueba antes); si aún así
        // llegara aquí, el diagnóstico cae en la página general — nunca
        // se pierde, peor caso es una página de más.
        .unwrap_or(PaginaEstado::ArranqueFallido);
    Diagnostico {
        pagina,
        titulo: pagina.titulo().into(),
        detalle: fallo.to_string(),
        codigo: None,
        registro: Vec::new(),
        territorio: territorio.map(|texto| texto.into()),
    }
}

/// Diagnóstico del REGISTRO TERRITORIAL dañado (FalloPerfiles de perfiles.rs):
/// el detalle es el `Display` del fallo — trae la RUTA del archivo y el
/// motivo exacto del análisis (la guía de reparación de la página hace el
/// resto). Territorio desconocido a propósito: si el registro no se pudo
/// leer, no hay de dónde sacarlo.
pub fn diagnostico_de_perfiles(fallo: &FalloPerfiles) -> Diagnostico {
    let pagina = pagina_de_perfiles(fallo);
    Diagnostico {
        pagina,
        titulo: pagina.titulo().into(),
        detalle: fallo.to_string(),
        codigo: None,
        registro: Vec::new(),
        territorio: None,
    }
}

/// Diagnóstico de la MUERTE tras quedar listo: el código de salida observado
/// y las últimas líneas del registro en anillo del runtime (C.2) — la
/// evidencia de lo que hacía la suite justo antes de morir. Lo llama la
/// cáscara cuando su vigía (la puerta `esperar_muerte`/`esta_vivo` del
/// Manejable) observa la muerte no intencional.
pub fn diagnostico_de_muerte(
    codigo: Option<i32>,
    registro: Vec<String>,
    territorio: Option<&str>,
) -> Diagnostico {
    // El detalle de la muerte se arma aquí (no hay `Fallo` alguno: el runtime
    // ya estaba listo y sirvió): código + recuento de líneas disponibles.
    let codigo_texto = codigo
        .map(|valor| valor.to_string())
        .unwrap_or_else(|| "sin reportar".into());
    let detalle = format!(
        "el runtime local murió solo después de quedar listo (código de salida {codigo_texto}) — \
         últimas {} líneas de su registro:\n{}",
        registro.len(),
        registro.join("\n")
    );
    Diagnostico {
        pagina: PaginaEstado::RuntimeMuerto,
        titulo: PaginaEstado::RuntimeMuerto.titulo().into(),
        detalle,
        codigo,
        registro,
        territorio: territorio.map(|texto| texto.into()),
    }
}

// ---------- pruebas del mapeo (el corazón del criterio C.4) -----------------------

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::time::Duration;

    /// Cada variante de `Fallo` (salvo la cancelación, que no es un fallo del
    /// usuario) mapea a SU página: la base caída a la página de la base, el
    /// resto a la general de arranque. El criterio de C.4, en miniatura.
    #[test]
    fn cada_fallo_mapa_a_su_pagina() {
        // Base inalcanzable: SU página (la guía de base de datos, no la general).
        let fallo = Fallo::PgInalcanzable {
            url: "postgresql://suite@127.0.0.1:5432/postgres".into(),
            tope: Duration::from_secs(30),
        };
        assert_eq!(
            pagina_de_fallo(&fallo),
            Some(PaginaEstado::BaseInalcanzable)
        );

        // Sidecar muerto antes del listo: la general de arranque.
        assert_eq!(
            pagina_de_fallo(&Fallo::Sidecar {
                codigo: 1,
                registro: vec!["✗ sidecar: el artefacto no existe".into()],
            }),
            Some(PaginaEstado::ArranqueFallido)
        );

        // Tope agotado esperando la línea LISTO: la general de arranque.
        assert_eq!(
            pagina_de_fallo(&Fallo::TopeArranque {
                tope: Duration::from_secs(120),
                registro: Vec::new(),
            }),
            Some(PaginaEstado::ArranqueFallido)
        );

        // Migraciones fallidas en el vendor: la general de arranque.
        assert_eq!(
            pagina_de_fallo(&Fallo::Migraciones {
                carpeta: ".vendor/apps/plataforma".into(),
                salida: String::new(),
            }),
            Some(PaginaEstado::ArranqueFallido)
        );

        // La base del territorio no pudo prepararse (crearla / leer su estado
        // de migraciones — PC-F-D.1): la general de arranque con el detalle
        // del motor; la guía específica de la base queda para el fallo TCP
        // (PgInalcanzable), que es el que el usuario puede resolver solo.
        assert_eq!(
            pagina_de_fallo(&Fallo::PreparacionBase {
                detalle: "no se pudo crear la base del territorio".into(),
            }),
            Some(PaginaEstado::ArranqueFallido)
        );

        // URL no permitida por la CSP de la cáscara: la general de arranque.
        assert_eq!(
            pagina_de_fallo(&Fallo::UrlInvalida {
                linea: "SIDECAR_LISTO http://10.0.0.1:1234".into(),
            }),
            Some(PaginaEstado::ArranqueFallido)
        );

        // Configuración inválida (URL con «neon.tech», repo sin sidecar): la
        // general de arranque.
        assert_eq!(
            pagina_de_fallo(&Fallo::Configuracion("la URL no es local".into())),
            Some(PaginaEstado::ArranqueFallido)
        );
    }

    /// La cancelación NO es un fallo que el usuario deba ver: no hay página
    /// (la ventana se cerró o el territorio se conmuta — nada que diagnosticar
    /// en pantalla).
    #[test]
    fn la_cancelacion_no_tiene_pagina() {
        assert_eq!(pagina_de_fallo(&Fallo::Cancelado), None);
    }

    /// Todo `FalloPerfiles` lleva a la página del registro dañado — leer,
    /// escribir, malformado, dato inválido, perfil desconocido: la página
    /// enseña la ruta del archivo y cómo repararlo.
    #[test]
    fn los_perfiles_danados_tienen_su_pagina() {
        let fallo = FalloPerfiles::Malformado {
            ruta: "/config/perfiles.json".into(),
            detalle: "balance de llaves".into(),
        };
        assert_eq!(pagina_de_perfiles(&fallo), PaginaEstado::PerfilesDanados);
        assert_eq!(
            pagina_de_perfiles(&FalloPerfiles::DatoInvalido {
                campo: "url".into(),
                motivo: "esquema".into(),
            }),
            PaginaEstado::PerfilesDanados
        );
    }

    /// Los caminos de las cuatro páginas viven bajo `paginas/` con la forma
    /// carpeta/index.html de sus hermanas (arranque, asistente, territorios):
    /// la cáscara navega por ORIGEN LOCAL + camino, como el menú de C.3.
    #[test]
    fn los_caminos_tienen_la_forma_de_las_hermanas() {
        for pagina in [
            PaginaEstado::ArranqueFallido,
            PaginaEstado::BaseInalcanzable,
            PaginaEstado::PerfilesDanados,
            PaginaEstado::RuntimeMuerto,
        ] {
            let camino = pagina.camino();
            assert!(
                camino.starts_with('/') && camino.ends_with("/index.html"),
                "el camino {camino} no es absoluto a la página: la cáscara lo sustituye en el \
                 ORIGEN LOCAL (navegar_local), no lo inventa"
            );
            assert!(pagina.titulo() > "", "título vacío: {pagina:?}");
        }
    }

    /// El diagnóstico del fallo de arranque viaja con el `Display` íntegro del
    /// motor (la redacción en español de C.2) y el territorio que arrancaba.
    #[test]
    fn el_diagnostico_de_fallo_lleva_el_display_y_el_territorio() {
        let fallo = Fallo::PgInalcanzable {
            url: "postgresql://suite@127.0.0.1:59999/postgres".into(),
            tope: Duration::from_secs(30),
        };
        let diagnostico = diagnostico_de_fallo(&fallo, Some("Isla de la Juventud"));
        assert_eq!(diagnostico.pagina, PaginaEstado::BaseInalcanzable);
        assert!(
            diagnostico.detalle.contains("59999"),
            "falta la URL enmudecida"
        );
        assert!(diagnostico.detalle.contains("no aceptó conexiones"));
        assert_eq!(
            diagnostico.territorio.as_deref(),
            Some("Isla de la Juventud")
        );
        assert_eq!(diagnostico.titulo, PaginaEstado::BaseInalcanzable.titulo());
    }

    /// El diagnóstico del registro dañado viaja con la RUTA del archivo y SIN
    /// territorio (si el registro no se pudo leer, no hay de dónde sacarlo).
    #[test]
    fn el_diagnostico_de_perfiles_lleva_la_ruta() {
        let fallo = FalloPerfiles::Malformado {
            ruta: "C:\\Users\\…\\perfiles.json".into(),
            detalle: "se esperaba «{»".into(),
        };
        let diagnostico = diagnostico_de_perfiles(&fallo);
        assert_eq!(diagnostico.pagina, PaginaEstado::PerfilesDanados);
        assert!(diagnostico.detalle.contains("perfiles.json"));
        assert!(diagnostico.detalle.contains("se esperaba"));
        assert!(diagnostico.territorio.is_none());
    }

    /// El diagnóstico de la muerte lleva el código observado y el registro
    /// reciente (la evidencia de lo que hacía la suite al morir).
    #[test]
    fn el_diagnostico_de_muerte_lleva_codigo_y_registro() {
        let diagnostico = diagnostico_de_muerte(
            Some(3),
            vec!["· falso: emitiendo la línea del contrato".into()],
            Some("Cayo Largo del Sur"),
        );
        assert_eq!(diagnostico.pagina, PaginaEstado::RuntimeMuerto);
        assert_eq!(diagnostico.codigo, Some(3));
        assert!(diagnostico.detalle.contains("código de salida 3"));
        assert!(diagnostico.detalle.contains("línea del contrato"));
        assert_eq!(
            diagnostico.territorio.as_deref(),
            Some("Cayo Largo del Sur")
        );
        // Sin código reportado por el SO: el texto lo dice sin pánico.
        let sin_codigo = diagnostico_de_muerte(None, Vec::new(), None);
        assert!(sin_codigo.detalle.contains("sin reportar"));
        assert!(sin_codigo.registro.is_empty());
    }
}
