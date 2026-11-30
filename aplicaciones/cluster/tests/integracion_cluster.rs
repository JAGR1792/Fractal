//! Tests de integración para el cluster distribuido TCP (`fractal-cluster`).

use fractal_cluster::coordinador::{
    ConfigCluster, ejecutar_cluster_local, ejecutar_coordinador_en_listener,
};
use fractal_cluster::io::{exportar_csv, exportar_json, generar_sistema_n};
use fractal_fisica::prelude::*;
use std::net::TcpListener;
use std::path::Path;
use std::time::Duration;

fn comparar_historiales(a: &[Estado], b: &[Estado], tol: f64) {
    assert_eq!(a.len(), b.len(), "cantidad de snapshots distinta");
    for (ea, eb) in a.iter().zip(b.iter()) {
        assert!((ea.tiempo - eb.tiempo).abs() < tol);
        assert_eq!(ea.cuerpos.len(), eb.cuerpos.len());
        for (ca, cb) in ea.cuerpos.iter().zip(eb.cuerpos.iter()) {
            assert_eq!(ca.id, cb.id);
            assert!((ca.posicion.x - cb.posicion.x).abs() <= tol * ca.posicion.norma().max(1.0));
            assert!((ca.posicion.y - cb.posicion.y).abs() <= tol * ca.posicion.norma().max(1.0));
            assert!((ca.posicion.z - cb.posicion.z).abs() <= tol * ca.posicion.norma().max(1.0));
            assert!((ca.velocidad.x - cb.velocidad.x).abs() <= tol * ca.velocidad.norma().max(1.0));
            assert!((ca.velocidad.y - cb.velocidad.y).abs() <= tol * ca.velocidad.norma().max(1.0));
            assert!((ca.velocidad.z - cb.velocidad.z).abs() <= tol * ca.velocidad.norma().max(1.0));
        }
    }
}

#[test]
fn resultado_1_nodo_equivale_a_p_nodos_y_secuencial() {
    let cuerpos = generar_sistema_n(15);
    let pasos = 12;
    let dt = 3600.0;
    let ref_seq = simular(&cuerpos, dt, pasos, 1);

    let bin = Path::new(env!("CARGO_BIN_EXE_fractal-cluster"));
    for &nodos in &[1usize, 2, 4] {
        let cfg = ConfigCluster { nodos, pasos, dt, timeout: Duration::from_secs(10) };
        let res = ejecutar_cluster_local(&cuerpos, &cfg, Some(bin))
            .expect("cluster multi-proceso debe completar sin errores");
        comparar_historiales(&ref_seq, &res.historial, 1e-9);
        let e_ref = energia_total(&ref_seq.last().expect("ultimo").cuerpos);
        assert!((res.energia_final - e_ref).abs() <= 1e-9 * e_ref.abs().max(1.0));
    }
}

#[test]
fn escalabilidad_y_exportacion_csv_json() {
    let cuerpos = generar_sistema_n(120);
    let pasos = 5;
    let dt = 1800.0;

    let mut tiempos = Vec::new();
    let mut ultimo_hist = None;
    for &nodos in &[1usize, 2, 4] {
        let cfg = ConfigCluster { nodos, pasos, dt, timeout: Duration::from_secs(10) };
        let res = ejecutar_cluster_local(&cuerpos, &cfg, None)
            .expect("cluster en hilos TCP debe completar");
        assert_eq!(res.historial.len(), pasos + 1);
        tiempos.push((nodos, res.duracion_ms));
        ultimo_hist = Some(res.historial);
    }

    let t1 = tiempos[0].1.max(0.001);
    for (p, tp) in &tiempos {
        let speedup = t1 / tp.max(0.001);
        let eficiencia = speedup / (*p as f64);
        assert!(speedup.is_finite() && eficiencia.is_finite());
    }

    let hist = ultimo_hist.expect("historial generado");
    let dir = std::env::temp_dir().join("fractal_cluster_test");
    let csv = dir.join("trayectoria.csv");
    let json = dir.join("estado.json");
    exportar_csv(&csv, &hist).expect("exportar CSV");
    exportar_json(&json, &hist, dt).expect("exportar JSON");
    assert!(std::fs::read_to_string(&csv).expect("leer csv").contains("paso,tiempo_s"));
    assert!(std::fs::read_to_string(&json).expect("leer json").contains("cluster_resultado"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tolerancia_fallos_timeout_sin_trabajadores() {
    let cuerpos = generar_sistema_n(4);
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind temporal");
    let cfg = ConfigCluster { nodos: 2, pasos: 5, dt: 600.0, timeout: Duration::from_millis(250) };
    let err = ejecutar_coordinador_en_listener(&listener, &cuerpos, &cfg)
        .expect_err("debe fallar por timeout si no se conectan trabajadores");
    assert!(err.contains("timeout"), "mensaje de error inesperado: {err}");
}
