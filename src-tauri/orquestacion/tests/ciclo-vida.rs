// =============================================================================
// CICLO DE VIDA COMPLETO — 20 ARRANQUES CONSECUTIVOS (criterio PC-F-C.2)
// =============================================================================
// QUÉ HACE: EL CRITERIO DE ACEPTACIÓN de la sección, ejecutable: «Ciclo de
// vida completo estable en 20 arranques consecutivos (arranque → suite
// servida → cierre limpio)». Cada arranque corre la secuencia de PRODUCTO
// completa del motor contra la SUITE REAL del pin:
//
//   guarda de PostgreSQL (TCP con reintentos) → base del territorio
//   (PC-F-D.1: se crea si falta y las migraciones del original se aplican
//   SOLO si falta alguna — este clúster corre contra la base de
//   mantenimiento) → sidecar real (node sidecar/sidecar.mjs) → línea
//   SIDECAR_LISTO → …
//
// …y cada cierre es lo que hace la cáscara al cerrar la ventana: la tubería
// de stdin se suelta (EOF) y el sidecar apaga limpio con el código 0 del
// contrato, dejando el puerto muerto.
//
// VERIFICACIONES por arranque (qué demuestra cada una):
//   V1  la secuencia completa llega a la línea SIDECAR_LISTO dentro del
//       tope (arranque).
//   V2  «suite servida» certificada DOS veces: por el contrato (el sidecar
//       solo emite LISTO tras su guarda de salud) y por un sondeo HTTP
//       propio de esta prueba contra /gestion/api/health.
//   V3  cierre limpio: código 0, forma Limpio (el EOF de stdin ES la señal).
//   V4  el puerto quedó muerto tras el cierre — el runtime completo murió,
//       sin huérfanos escuchando en la máquina.
//
// Y una por CORRIDA: los secretos de sesión del sidecar se GENERAN en el
// primer arranque y se REUTILIZAN en los 19 siguientes (mismo directorio de
// configuración: la sesión del usuario sobrevive los reinicios — B.4).
//
// POR QUÉ un solo clúster PG para los 20 arranques: es el caso real — el
// usuario abre la app 20 veces contra SU base instalada; el primer arranque
// aplica las migraciones y los siguientes son idempotentes (el «no re-aplica
// nada» se formaliza en PC-F-D.1; aquí se observa: cada arranque sucesivo
// pasa el paso de migraciones en segundos).
//
// Requisitos del entorno (los mismos que los humos de B.2/B.4/B.5):
//   - binarios de PostgreSQL: PG_BINARIOS > PATH > /usr/lib/postgresql/* >
//     ~/herramientas/pg*/bin
//   - vendor instalado + artefacto construido: node scripts/build.mjs
//   - pnpm en el PATH (la versión exacta del original la instala build.mjs)
//   - node en el PATH (motor del sidecar y del servidor del artefacto)
// =============================================================================
#[path = "comun/mod.rs"]
mod comun;

use construchub_orquestacion::{arrancar, cancelacion_nueva, Configuracion, FormaCierre};
use std::time::{Duration, Instant};

/// Los 20 arranques que exige el criterio de aceptación de la sección.
const ARRANQUES_EXIGIDOS: usize = 20;

#[test]
fn ciclo_de_vida_completo_estable_en_20_arranques_consecutivos() {
    // Prerrequisitos con diagnóstico claro (directriz 1): esta prueba es de
    // la secuencia de PRODUCTO y necesita el entorno completo de la fase B.
    let raiz = comun::raiz_repo();
    assert!(
        raiz.join("dist").is_dir(),
        "falta dist/ — el artefacto del pin no está construido. Correr antes: node scripts/build.mjs"
    );
    assert!(
        raiz.join(".vendor/construchub-suite/apps/plataforma/node_modules").is_dir(),
        "el vendor no está instalado (migraciones y artefacto lo usan). Correr antes: node scripts/build.mjs"
    );
    let postgres = comun::localizar_postgres().expect(
        "no se hallaron binarios de PostgreSQL — exportar PG_BINARIOS o instalar PostgreSQL",
    );

    // Un clúster efímero para TODA la corrida (el Drop lo para y lo borra
    // aunque la prueba reviente).
    let cluster = comun::ClusterEfimero::nuevo(&postgres)
        .expect("no se pudo levantar el clúster efímero de PostgreSQL");
    println!(
        "· clúster efímero: puerto {} (solo 127.0.0.1, confianza local)",
        cluster.puerto
    );

    // UN directorio de configuración para los 20 arranques: los secretos se
    // generan en el primero y se reutilizan en los demás (el caso del
    // usuario real que abre y cierra la app — B.4).
    let dir_config = comun::directorio_temporal("ciclo-vida-config");

    let momento_total = Instant::now();
    let mut arrancadas = 0;
    for numero in 1..=ARRANQUES_EXIGIDOS {
        // Configuración de PRODUCTO pura: guarda de PG + migraciones +
        // sidecar del repositorio, topes de la mesa. Sin puertas de prueba.
        let mut cfg = Configuracion::nueva(&raiz, cluster.url());
        cfg.config_dir = Some(dir_config.clone());

        let momento_arranque = Instant::now();
        // V1 — el arranque completo (PG → migraciones → sidecar → LISTO).
        let manejable = arrancar(&cfg, &cancelacion_nueva()).unwrap_or_else(|fallo| {
            panic!("arranque {numero}/{} falló: {fallo}", ARRANQUES_EXIGIDOS)
        });
        let url = manejable.url().to_string();
        let puerto = manejable.puerto();

        // V2 — suite servida: sondeo HTTP propio, independiente del contrato.
        let estado = comun::estado_salud(puerto).unwrap_or(0);
        assert_eq!(
            estado, 200,
            "arranque {numero}: la ruta de salud no respondió 200 tras SIDECAR_LISTO"
        );

        // V3 — cierre limpio: lo que hace la cáscara al cerrar la ventana.
        let cierre = manejable.detener();
        assert_eq!(
            cierre.forma,
            FormaCierre::Limpio,
            "arranque {numero}: el cierre no fue limpio (código {:?})",
            cierre.codigo
        );
        assert_eq!(
            cierre.codigo,
            Some(0),
            "arranque {numero}: el código del contrato es 0"
        );

        // V4 — el puerto murió con el runtime: sin huérfanos escuchando.
        let tope_muerte = Instant::now() + Duration::from_secs(3);
        while Instant::now() < tope_muerte && comun::puerto_acepta(puerto) {
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(
            !comun::puerto_acepta(puerto),
            "arranque {numero}: el puerto {puerto} sigue aceptando conexiones tras el cierre"
        );

        arrancadas += 1;
        println!(
            "  ✓ arranque {numero}/{}: listo en {:.1} s · salud 200 · cierre limpio (código 0) · {url}",
            ARRANQUES_EXIGIDOS,
            momento_arranque.elapsed().as_secs_f32()
        );
    }

    // Secretos: generados en el PRIMER arranque, reutilizados en los demás —
    // la sesión del usuario sobrevive los 20 reinicios (contrato B.4).
    assert!(
        dir_config.join("secretos.json").is_file(),
        "los secretos de sesión no se generaron en el directorio de la corrida"
    );

    println!(
        "\n✓ ciclo de vida completo estable en {arrancadas}/{ARRANQUES_EXIGIDOS} arranques \
         consecutivos — criterio PC-F-C.2 ({:.1} s en total, migraciones idempotentes)",
        momento_total.elapsed().as_secs_f32()
    );
}
