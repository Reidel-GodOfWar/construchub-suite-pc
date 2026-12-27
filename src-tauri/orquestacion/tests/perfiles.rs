// =============================================================================
// PERFILES TERRITORIALES — la capa de DATOS del criterio PC-F-C.3
// =============================================================================
// QUÉ HACE: valida el registro de perfiles como lo usa la cáscara: primer
// uso sin archivo, alta del territorio inicial («Isla de la Juventud»),
// ALTA DE UN SEGUNDO TERRITORIO («Cayo Largo del Sur») por la API de datos
// — sin una línea de código nueva — y la conmutación del apuntador activo
// con persistencia real en perfiles.json.
//
// POR QUÉ separada de las unitarias: estas pruebas ejercitan el FLUJO
// COMPLETO por el camino público (cargar → dar_alta → guardar → volver a
// cargar del disco), tal como lo harán la cáscara y sus comandos IPC — la
// ida y vuelta por el archivo es el contrato que sostiene «el dato es la
// verdad, no la memoria». Corre con Rust pelado: no necesita PostgreSQL,
// Node ni el artefacto (la conmutación del RUNTIME está en conmutacion.rs).
//
// CONVENCIONES: directorios temporales propios (nunca la configuración real
// de quien corre), mensajes en español, URLs de prueba sin credenciales
// (directriz 2 — las formas con clave viven ensambladas en las unitarias).
// =============================================================================
use construchub_orquestacion::perfiles::{
    cargar, guardar, url_base_activa, FalloPerfiles, RegistroPerfiles,
};
use std::path::PathBuf;

/** Directorio temporal propio de la prueba (no tocar configuración real). */
fn temporal(prefijo: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("{prefijo}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn primer_uso_hoy_registra_y_arranca_el_territorio_inicial() {
    let dir = temporal("perfiles-flujo");

    // PRIMER USO: sin perfiles.json el registro es vacío y la URL activa no
    // existe — la señal exacta con la que la cáscara abre el asistente.
    let registro = cargar(&dir).unwrap();
    assert!(registro.perfiles.is_empty());
    assert!(url_base_activa(&dir).unwrap().is_none());

    // Alta del territorio inicial (el formulario del asistente, «Isla de la
    // Juventud» predeterminado + la URL de la base local del entorno).
    let mut registro = RegistroPerfiles::nuevo();
    let isla = "postgresql://suite@127.0.0.1:55432/territorio_isla_juventud";
    registro
        .dar_alta("Isla de la Juventud", isla, None)
        .unwrap();
    guardar(&dir, &registro).unwrap();

    // Lo que leerá la cáscara al arrancar (siempre del disco):
    assert_eq!(url_base_activa(&dir).unwrap().unwrap(), isla);
}

#[test]
fn alta_del_segundo_territorio_sin_cambios_de_codigo_y_conmutacion() {
    let dir = temporal("perfiles-criterio");

    // Día uno: el territorio inicial de producción (ADR-0003).
    let isla = "postgresql://suite@127.0.0.1:55432/territorio_isla_juventud";
    let mut registro = RegistroPerfiles::nuevo();
    registro
        .dar_alta("Isla de la Juventud", isla, None)
        .unwrap();
    guardar(&dir, &registro).unwrap();
    assert_eq!(url_base_activa(&dir).unwrap().unwrap(), isla);

    // EL CRITERIO (mitad de datos): «Cayo Largo del Sur» entra por la MISMA
    // API con la que nació «Isla de la Juventud» — alto en un registro es
    // dato, no código (ADR-0003 regla 4). Nada de ramas ni banderas nuevas.
    let cayo = "postgresql://suite@127.0.0.1:55433/territorio_cayo_largo";
    let mut registro = cargar(&dir).unwrap();
    registro.dar_alta("Cayo Largo del Sur", cayo, None).unwrap();
    guardar(&dir, &registro).unwrap();
    assert_eq!(url_base_activa(&dir).unwrap().unwrap(), cayo);

    // Conmutación de vuelta por activación pura (lo que hace la página de
    // territorios): solo el apuntador se mueve, las bases siguen existiendo.
    let mut registro = cargar(&dir).unwrap();
    registro.activar("isla-de-la-juventud").unwrap();
    guardar(&dir, &registro).unwrap();
    assert_eq!(url_base_activa(&dir).unwrap().unwrap(), isla);
    assert_eq!(
        registro.perfiles.len(),
        2,
        "ninguna base se tocó ni se borró"
    );

    // Y conmutar hacia adelante otra vez — de ida y vuelta, sin sorpresas.
    let mut registro = cargar(&dir).unwrap();
    registro.activar("cayo-largo-del-sur").unwrap();
    guardar(&dir, &registro).unwrap();
    assert_eq!(url_base_activa(&dir).unwrap().unwrap(), cayo);
}

#[test]
fn el_registro_danado_se_reporta_claro_para_el_usuario() {
    let dir = temporal("perfiles-danado");
    let mut registro = RegistroPerfiles::nuevo();
    registro
        .dar_alta(
            "Isla de la Juventud",
            "postgresql://suite@127.0.0.1:5/isla",
            None,
        )
        .unwrap();
    guardar(&dir, &registro).unwrap();

    // Un usuario editando a mano rompe el JSON: el diagnóstico cita la ruta
    // y el arreglo (borrar y volver al asistente), no revienta el arranque.
    std::fs::write(
        dir.join("perfiles.json"),
        "{\"version\": 1, \"perfiles\": ??}",
    )
    .unwrap();
    match url_base_activa(&dir) {
        Err(FalloPerfiles::Malformado { .. }) => {}
        otro => panic!("debía fallar Malformado, llegó {otro:?}"),
    }
}
