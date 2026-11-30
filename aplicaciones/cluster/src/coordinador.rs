//! Coordinador (rank 0) que reparte particiones, sincroniza pasos y ensambla el estado global.

use crate::nodo::ejecutar_trabajador;
use crate::protocolo::{
    MensajeCoordinador, MensajeNodo, configurar_timeouts, enviar_mensaje, particionar_rango,
    recibir_mensaje,
};
use fractal_fisica::prelude::*;
use std::io::ErrorKind;
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// Parámetros de ejecución de una simulación distribuida.
#[derive(Debug, Clone)]
pub struct ConfigCluster {
    /// Número de nodos trabajadores (`P >= 1`).
    pub nodos: usize,
    /// Cantidad total de pasos de integración a simular.
    pub pasos: usize,
    /// Paso temporal en segundos (SI).
    pub dt: f64,
    /// Timeout máximo por operación de red / handshake.
    pub timeout: Duration,
}

/// Resultado consolidado de una simulación en el cluster.
#[derive(Debug, Clone)]
pub struct ResultadoCluster {
    /// Secuencia completa de estados desde `t = 0` hasta `t = pasos * dt`.
    pub historial: Vec<Estado>,
    /// Duración de reloj de la fase de simulación en milisegundos.
    pub duracion_ms: f64,
    /// Energía total inicial (J).
    pub energia_inicial: f64,
    /// Energía total final (J).
    pub energia_final: f64,
}

struct ConexionNodo {
    rango: usize,
    stream: TcpStream,
}

fn aceptar_trabajadores(
    listener: &TcpListener,
    nodos: usize,
    timeout: Duration,
) -> Result<Vec<ConexionNodo>, String> {
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("no se pudo configurar listener no bloqueante: {e}"))?;
    let inicio = Instant::now();
    let mut conexiones = Vec::with_capacity(nodos);

    while conexiones.len() < nodos {
        if inicio.elapsed() >= timeout {
            return Err(format!(
                "timeout esperando trabajadores: conectaron {} de {nodos} en {:?}",
                conexiones.len(),
                timeout
            ));
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                configurar_timeouts(&stream, timeout)?;
                let rango = conexiones.len();
                enviar_mensaje(
                    &mut stream,
                    &MensajeCoordinador::Hola { rango, total_nodos: nodos },
                )?;
                match recibir_mensaje::<MensajeNodo>(&mut stream)? {
                    MensajeNodo::Listo { rango: r } if r == rango => {
                        conexiones.push(ConexionNodo { rango, stream });
                    }
                    MensajeNodo::Error { mensaje } => {
                        return Err(format!("trabajador {rango} reportó error: {mensaje}"));
                    }
                    otro => {
                        return Err(format!(
                            "respuesta inesperada de trabajador {rango}: {otro:?}"
                        ));
                    }
                }
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(10));
            }
            Err(e) => return Err(format!("error aceptando conexión TCP: {e}")),
        }
    }
    Ok(conexiones)
}

fn ejecutar_paso_distribuido(
    conexiones: &mut [ConexionNodo],
    estado_actual: &mut [Cuerpo],
    paso: usize,
    dt: f64,
    total_nodos: usize,
) -> Result<(), String> {
    let snapshot_pos = estado_actual.to_vec();
    for conn in conexiones.iter_mut() {
        enviar_mensaje(
            &mut conn.stream,
            &MensajeCoordinador::FasePosiciones { paso, dt, cuerpos: snapshot_pos.clone() },
        )?;
    }

    let n = estado_actual.len();
    for conn in conexiones.iter_mut() {
        match recibir_mensaje::<MensajeNodo>(&mut conn.stream)? {
            MensajeNodo::PosicionesParciales { rango, inicio, posiciones } => {
                let (esp_ini, esp_fin) = particionar_rango(n, rango, total_nodos);
                if rango != conn.rango
                    || inicio != esp_ini
                    || posiciones.len() != esp_fin.saturating_sub(esp_ini)
                {
                    return Err(format!("partición inconsistente en fase 1 de nodo {rango}"));
                }
                for (k, pos) in posiciones.into_iter().enumerate() {
                    estado_actual[inicio + k].posicion = pos;
                }
            }
            MensajeNodo::Error { mensaje } => {
                return Err(format!("error en trabajador {}: {mensaje}", conn.rango));
            }
            otro => return Err(format!("mensaje inesperado en fase 1: {otro:?}")),
        }
    }

    let snapshot_vel = estado_actual.to_vec();
    for conn in conexiones.iter_mut() {
        enviar_mensaje(
            &mut conn.stream,
            &MensajeCoordinador::FaseVelocidades { paso, dt, cuerpos: snapshot_vel.clone() },
        )?;
    }

    for conn in conexiones.iter_mut() {
        match recibir_mensaje::<MensajeNodo>(&mut conn.stream)? {
            MensajeNodo::CuerposParciales { rango, inicio, cuerpos } => {
                let (esp_ini, esp_fin) = particionar_rango(n, rango, total_nodos);
                if rango != conn.rango
                    || inicio != esp_ini
                    || cuerpos.len() != esp_fin.saturating_sub(esp_ini)
                {
                    return Err(format!("partición inconsistente en fase 2 de nodo {rango}"));
                }
                for (k, c) in cuerpos.into_iter().enumerate() {
                    estado_actual[inicio + k] = c;
                }
            }
            MensajeNodo::Error { mensaje } => {
                return Err(format!("error en trabajador {}: {mensaje}", conn.rango));
            }
            otro => return Err(format!("mensaje inesperado en fase 2: {otro:?}")),
        }
    }

    Ok(())
}

/// Ejecuta el rol de coordinador sobre un `TcpListener` ya enlazado.
pub fn ejecutar_coordinador_en_listener(
    listener: &TcpListener,
    cuerpos_iniciales: &[Cuerpo],
    cfg: &ConfigCluster,
) -> Result<ResultadoCluster, String> {
    if cfg.nodos == 0 {
        return Err("el número de nodos debe ser al menos 1".into());
    }
    if !cfg.dt.is_finite() || cfg.dt <= 0.0 {
        return Err("el paso dt debe ser finito y positivo".into());
    }

    let mut conexiones = aceptar_trabajadores(listener, cfg.nodos, cfg.timeout)?;
    let energia_inicial = energia_total(cuerpos_iniciales);
    let mut estado_actual = cuerpos_iniciales.to_vec();
    let mut historial = Vec::with_capacity(cfg.pasos + 1);
    historial.push(Estado::nuevo(0.0, &estado_actual));

    let t0 = Instant::now();
    let mut resultado_pasos = Ok(());
    for paso in 1..=cfg.pasos {
        if let Err(e) =
            ejecutar_paso_distribuido(&mut conexiones, &mut estado_actual, paso, cfg.dt, cfg.nodos)
        {
            resultado_pasos = Err(e);
            break;
        }
        historial.push(Estado::nuevo((paso as f64) * cfg.dt, &estado_actual));
    }
    let duracion_ms = t0.elapsed().as_secs_f64() * 1000.0;

    for conn in conexiones.iter_mut() {
        let _ = enviar_mensaje(&mut conn.stream, &MensajeCoordinador::Finalizar);
    }
    resultado_pasos?;

    let energia_final = energia_total(&estado_actual);
    Ok(ResultadoCluster { historial, duracion_ms, energia_inicial, energia_final })
}

/// Lanza un cluster completo en `127.0.0.1` usando procesos reales (`Some(ejecutable)`)
/// o hilos TCP independientes (`None`, ideal para tests unitarios rápidos).
pub fn ejecutar_cluster_local(
    cuerpos_iniciales: &[Cuerpo],
    cfg: &ConfigCluster,
    ejecutable_worker: Option<&Path>,
) -> Result<ResultadoCluster, String> {
    if cfg.nodos == 0 {
        return Err("el número de nodos debe ser al menos 1".into());
    }
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("no se pudo abrir listener local TCP: {e}"))?;
    let addr = listener
        .local_addr()
        .map_err(|e| format!("no se pudo leer dirección local TCP: {e}"))?
        .to_string();

    if let Some(bin) = ejecutable_worker {
        let mut hijos = lanzar_procesos_trabajadores(bin, &addr, cfg)?;
        let res = ejecutar_coordinador_en_listener(&listener, cuerpos_iniciales, cfg);
        esperar_procesos_hijos(&mut hijos, res.is_ok())?;
        res
    } else {
        let mut hilos = Vec::with_capacity(cfg.nodos);
        for _ in 0..cfg.nodos {
            let dir = addr.clone();
            let timeout = cfg.timeout;
            let total = cfg.nodos;
            hilos
                .push(thread::spawn(move || ejecutar_trabajador(&dir, None, Some(total), timeout)));
        }
        let res = ejecutar_coordinador_en_listener(&listener, cuerpos_iniciales, cfg);
        for (idx, h) in hilos.into_iter().enumerate() {
            match h.join() {
                Ok(Ok(())) => {}
                Ok(Err(e)) if res.is_ok() => {
                    return Err(format!("trabajador {idx} falló: {e}"));
                }
                Err(_) => return Err(format!("hilo trabajador {idx} entró en panic")),
                Ok(Err(_)) => {}
            }
        }
        res
    }
}

fn lanzar_procesos_trabajadores(
    bin: &Path,
    addr: &str,
    cfg: &ConfigCluster,
) -> Result<Vec<Child>, String> {
    let mut hijos = Vec::with_capacity(cfg.nodos);
    let timeout_s = cfg.timeout.as_secs_f64().max(1.0);
    for r in 0..cfg.nodos {
        let child = Command::new(bin)
            .args([
                "--modo",
                "trabajador",
                "--coordinador",
                addr,
                "--rango",
                &r.to_string(),
                "--total-nodos",
                &cfg.nodos.to_string(),
                "--timeout-s",
                &format!("{timeout_s:.2}"),
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| format!("error lanzando proceso trabajador {r}: {e}"))?;
        hijos.push(child);
    }
    Ok(hijos)
}

fn esperar_procesos_hijos(hijos: &mut [Child], exigir_exito: bool) -> Result<(), String> {
    for (idx, hijo) in hijos.iter_mut().enumerate() {
        if !exigir_exito {
            let _ = hijo.kill();
        }
        let estado =
            hijo.wait().map_err(|e| format!("error esperando salida de trabajador {idx}: {e}"))?;
        if exigir_exito && !estado.success() {
            return Err(format!("trabajador {idx} salió con estado {estado}"));
        }
    }
    Ok(())
}
