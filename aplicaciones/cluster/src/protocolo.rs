//! Protocolo binario con prefijo de longitud + JSON sobre TCP y particionado de cuerpos.

use fractal_fisica::prelude::*;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

/// Límite de seguridad por mensaje (64 MiB).
const MAX_MENSAJE_BYTES: usize = 64 * 1024 * 1024;

/// Mensajes enviados del coordinador (rank 0) hacia cada nodo trabajador.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MensajeCoordinador {
    /// Saludo inicial que asigna rango y tamaño del cluster.
    Hola {
        /// Índice del nodo dentro de `0..total_nodos`.
        rango: usize,
        /// Número total de nodos trabajadores.
        total_nodos: usize,
    },
    /// Fase 1 de Velocity Verlet: calcular `a0` y actualizar posiciones de la partición.
    FasePosiciones {
        /// Índice de paso actual.
        paso: usize,
        /// Paso temporal en segundos.
        dt: f64,
        /// Estado completo del sistema al inicio del paso.
        cuerpos: Vec<Cuerpo>,
    },
    /// Fase 2 de Velocity Verlet: calcular `a1` y actualizar velocidades de la partición.
    FaseVelocidades {
        /// Índice de paso actual.
        paso: usize,
        /// Paso temporal en segundos.
        dt: f64,
        /// Estado con posiciones actualizadas tras la fase 1.
        cuerpos: Vec<Cuerpo>,
    },
    /// Cierre ordenado del trabajador tras finalizar todos los pasos.
    Finalizar,
}

/// Respuestas enviadas por cada nodo trabajador hacia el coordinador.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MensajeNodo {
    /// Confirmación de conexión y rango asignado.
    Listo {
        /// Rango confirmado del trabajador.
        rango: usize,
    },
    /// Posiciones actualizadas del subrango `[inicio, inicio + posiciones.len())`.
    PosicionesParciales {
        /// Rango del trabajador emisor.
        rango: usize,
        /// Índice global de inicio de su bloque.
        inicio: usize,
        /// Nuevas posiciones en metros (SI).
        posiciones: Vec<Vec3>,
    },
    /// Cuerpos completos actualizados de la partición al cerrar el paso.
    CuerposParciales {
        /// Rango del trabajador emisor.
        rango: usize,
        /// Índice global de inicio de su bloque.
        inicio: usize,
        /// Cuerpos actualizados del bloque.
        cuerpos: Vec<Cuerpo>,
    },
    /// Reporte explícito de error en el trabajador.
    Error {
        /// Descripción legible del fallo.
        mensaje: String,
    },
}

/// Calcula el rango contiguo `[inicio, fin)` asignado al nodo `rango` entre `total_nodos`.
pub fn particionar_rango(total_cuerpos: usize, rango: usize, total_nodos: usize) -> (usize, usize) {
    if total_nodos == 0 || rango >= total_nodos || total_cuerpos == 0 {
        return (0, 0);
    }
    let base = total_cuerpos / total_nodos;
    let resto = total_cuerpos % total_nodos;
    let inicio = rango * base + rango.min(resto);
    let tam = base + usize::from(rango < resto);
    (inicio, inicio + tam)
}

/// Aplica timeouts de lectura y escritura sobre un socket TCP en modo bloqueante.
pub fn configurar_timeouts(stream: &TcpStream, timeout: Duration) -> Result<(), String> {
    stream
        .set_nonblocking(false)
        .map_err(|e| format!("error restaurando modo bloqueante TCP: {e}"))?;
    stream
        .set_read_timeout(Some(timeout))
        .map_err(|e| format!("error configurando read_timeout: {e}"))?;
    stream
        .set_write_timeout(Some(timeout))
        .map_err(|e| format!("error configurando write_timeout: {e}"))?;
    let _ = stream.set_nodelay(true);
    Ok(())
}

/// Serializa y envía un mensaje precedido por su longitud `u32` en big-endian.
pub fn enviar_mensaje<T: Serialize>(stream: &mut TcpStream, msg: &T) -> Result<(), String> {
    let carga =
        serde_json::to_vec(msg).map_err(|e| format!("error serializando mensaje TCP: {e}"))?;
    if carga.len() > MAX_MENSAJE_BYTES {
        return Err(format!("mensaje excede el límite ({} bytes)", carga.len()));
    }
    let len_be = (carga.len() as u32).to_be_bytes();
    stream.write_all(&len_be).map_err(|e| format!("error escribiendo cabecera TCP: {e}"))?;
    stream.write_all(&carga).map_err(|e| format!("error escribiendo carga TCP: {e}"))?;
    stream.flush().map_err(|e| format!("error vaciando buffer TCP: {e}"))?;
    Ok(())
}

/// Lee un mensaje con prefijo `u32` big-endian desde el stream TCP.
pub fn recibir_mensaje<T: DeserializeOwned>(stream: &mut TcpStream) -> Result<T, String> {
    let mut len_buf = [0u8; 4];
    stream
        .read_exact(&mut len_buf)
        .map_err(|e| format!("error leyendo cabecera TCP (posible timeout): {e}"))?;
    let len = u32::from_be_bytes(len_buf) as usize;
    if len == 0 || len > MAX_MENSAJE_BYTES {
        return Err(format!("longitud de mensaje inválida: {len} bytes"));
    }
    let mut carga = vec![0u8; len];
    stream
        .read_exact(&mut carga)
        .map_err(|e| format!("error leyendo carga TCP (posible timeout): {e}"))?;
    serde_json::from_slice(&carga).map_err(|e| format!("error deserializando mensaje TCP: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn particionado_cubre_todos_los_indices_sin_solapes() {
        let total = 11;
        let nodos = 4;
        let mut cubiertos = Vec::new();
        for r in 0..nodos {
            let (ini, fin) = particionar_rango(total, r, nodos);
            for idx in ini..fin {
                cubiertos.push(idx);
            }
        }
        assert_eq!(cubiertos, (0..total).collect::<Vec<_>>());
    }
}
