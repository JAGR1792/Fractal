//! Nodo trabajador distribuido del cluster Fractal.

use crate::protocolo::{
    MensajeCoordinador, MensajeNodo, configurar_timeouts, enviar_mensaje, particionar_rango,
    recibir_mensaje,
};
use fractal_fisica::prelude::*;
use std::net::TcpStream;
use std::thread;
use std::time::Duration;

/// Conecta con el coordinador reintentando brevemente mientras arranca el socket.
pub fn conectar_con_reintentos(direccion: &str, timeout: Duration) -> Result<TcpStream, String> {
    let mut ultimo_error = String::new();
    for intento in 0..30 {
        match TcpStream::connect(direccion) {
            Ok(stream) => {
                configurar_timeouts(&stream, timeout)?;
                return Ok(stream);
            }
            Err(e) => {
                ultimo_error = format!("intento {}: {e}", intento + 1);
                thread::sleep(Duration::from_millis(80));
            }
        }
    }
    Err(format!("no se pudo conectar al coordinador {direccion}: {ultimo_error}"))
}

/// Ejecuta el ciclo completo de un trabajador hasta recibir [`MensajeCoordinador::Finalizar`].
pub fn ejecutar_trabajador(
    direccion: &str,
    rango_esperado: Option<usize>,
    total_esperado: Option<usize>,
    timeout: Duration,
) -> Result<(), String> {
    let mut stream = conectar_con_reintentos(direccion, timeout)?;

    let (rango, total_nodos) = match recibir_mensaje::<MensajeCoordinador>(&mut stream)? {
        MensajeCoordinador::Hola { rango, total_nodos } => (rango, total_nodos),
        otro => {
            return Err(format!("se esperaba saludo Hola del coordinador, llegó {otro:?}"));
        }
    };

    if let Some(esperado) = rango_esperado
        && esperado != rango
    {
        let msg = format!("rango asignado ({rango}) difiere del esperado ({esperado})");
        let _ = enviar_mensaje(&mut stream, &MensajeNodo::Error { mensaje: msg.clone() });
        return Err(msg);
    }
    if let Some(esperado_n) = total_esperado
        && esperado_n != total_nodos
    {
        let msg = format!("total de nodos ({total_nodos}) difiere del esperado ({esperado_n})");
        let _ = enviar_mensaje(&mut stream, &MensajeNodo::Error { mensaje: msg.clone() });
        return Err(msg);
    }

    enviar_mensaje(&mut stream, &MensajeNodo::Listo { rango })?;
    bucle_trabajador(&mut stream, rango, total_nodos)
}

fn bucle_trabajador(
    stream: &mut TcpStream,
    rango: usize,
    total_nodos: usize,
) -> Result<(), String> {
    let mut a0_local: Vec<Vec3> = Vec::new();
    loop {
        match recibir_mensaje::<MensajeCoordinador>(stream)? {
            MensajeCoordinador::FasePosiciones { dt, cuerpos, .. } => {
                let (inicio, fin) = particionar_rango(cuerpos.len(), rango, total_nodos);
                a0_local = calcular_aceleraciones_rango(&cuerpos, inicio, fin);
                let mut posiciones = Vec::with_capacity(fin.saturating_sub(inicio));
                for (offset, i) in (inicio..fin).enumerate() {
                    let c = &cuerpos[i];
                    let pos = c.posicion + c.velocidad * dt + a0_local[offset] * (0.5 * dt * dt);
                    posiciones.push(pos);
                }
                enviar_mensaje(
                    stream,
                    &MensajeNodo::PosicionesParciales { rango, inicio, posiciones },
                )?;
            }
            MensajeCoordinador::FaseVelocidades { dt, cuerpos, .. } => {
                let (inicio, fin) = particionar_rango(cuerpos.len(), rango, total_nodos);
                let a1_local = calcular_aceleraciones_rango(&cuerpos, inicio, fin);
                if a0_local.len() != a1_local.len() {
                    let msg = format!(
                        "desfase de partición en trabajador {rango}: {} vs {}",
                        a0_local.len(),
                        a1_local.len()
                    );
                    let _ = enviar_mensaje(stream, &MensajeNodo::Error { mensaje: msg.clone() });
                    return Err(msg);
                }
                let mut parciales = Vec::with_capacity(fin.saturating_sub(inicio));
                for (offset, i) in (inicio..fin).enumerate() {
                    let mut c = cuerpos[i].clone();
                    c.velocidad += (a0_local[offset] + a1_local[offset]) * (0.5 * dt);
                    parciales.push(c);
                }
                enviar_mensaje(
                    stream,
                    &MensajeNodo::CuerposParciales { rango, inicio, cuerpos: parciales },
                )?;
            }
            MensajeCoordinador::Finalizar => return Ok(()),
            MensajeCoordinador::Hola { .. } => {
                return Err("saludo Hola duplicado durante la simulación".into());
            }
        }
    }
}
