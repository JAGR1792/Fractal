//! Hilo de fondo para ejecutar subpasos de física sin bloquear `egui::update`.
//!
//! Mantiene el presupuesto por fotograma (`PRESUPUESTO_FISICA_FRAME`) y usa
//! el integrador paralelo cuando la feature `paralelo` está activa.

use crate::escenario::geometria_robusta;
use fractal_fisica::prelude::*;
use std::collections::HashSet;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

const MAX_COLISIONES_POR_PASO: usize = 32;

/// Parámetros de un lote de subpasos enviado al hilo de física.
pub struct PedidoPaso {
    pub generacion: u64,
    pub cuerpos: Vec<Cuerpo>,
    pub dt: f64,
    pub pasos: usize,
    pub modelo: ModeloFuerzas,
    pub integrador: Integrador,
    pub presupuesto: Duration,
    pub max_estela: usize,
    pub alcance_ref: f64,
}

/// Snapshot intermedio para registrar estelas sin bloquear el hilo de interfaz.
pub struct MuestraEstela {
    pub cuerpos: Vec<Cuerpo>,
    pub cm: Vec3,
    pub escapados: HashSet<usize>,
}

/// Resultado de un lote procesado en el hilo de fondo.
pub struct ResultadoPaso {
    pub generacion: u64,
    pub cuerpos: Vec<Cuerpo>,
    pub tiempo_delta: f64,
    pub hubo_colision: bool,
    pub muestras: Vec<MuestraEstela>,
    pub max_estela: usize,
    pub alcance_ref: f64,
}

/// Trabajador persistente de física con comunicación por canales `mpsc`.
pub struct MotorHilo {
    tx: Sender<PedidoPaso>,
    rx: Receiver<ResultadoPaso>,
    en_vuelo: bool,
}

impl MotorHilo {
    /// Inicia el hilo de fondo de física y devuelve su manejador.
    pub fn nuevo() -> Self {
        let (tx_ped, rx_ped) = mpsc::channel::<PedidoPaso>();
        let (tx_res, rx_res) = mpsc::channel::<ResultadoPaso>();
        let _ = thread::Builder::new().name("fractal-fisica-bg".into()).spawn(move || {
            while let Ok(pedido) = rx_ped.recv() {
                let resultado = ejecutar_lote(pedido);
                if tx_res.send(resultado).is_err() {
                    break;
                }
            }
        });
        Self { tx: tx_ped, rx: rx_res, en_vuelo: false }
    }

    /// Envía un lote al hilo de fondo si no hay otro en vuelo.
    pub fn enviar(&mut self, pedido: PedidoPaso) -> bool {
        if self.en_vuelo {
            return false;
        }
        if self.tx.send(pedido).is_ok() {
            self.en_vuelo = true;
            true
        } else {
            false
        }
    }

    /// Recibe un resultado listo de forma no bloqueante.
    pub fn recibir(&mut self) -> Option<ResultadoPaso> {
        match self.rx.try_recv() {
            Ok(res) => {
                self.en_vuelo = false;
                Some(res)
            }
            Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => None,
        }
    }

    /// Indica si hay un lote actualmente en ejecución o pendiente de recoger.
    pub fn en_vuelo(&self) -> bool {
        self.en_vuelo
    }

    /// Descarta cualquier resultado ya encolado tras un cambio manual o reinicio.
    pub fn invalidar_en_vuelo(&mut self) {
        while self.rx.try_recv().is_ok() {
            self.en_vuelo = false;
        }
    }
}

fn ejecutar_lote(pedido: PedidoPaso) -> ResultadoPaso {
    let mut cuerpos = pedido.cuerpos;
    let mut tiempo_delta = 0.0;
    let mut hubo_colision = false;
    let mut muestras = Vec::new();
    let cada_muestra = (pedido.pasos / 4).max(1);
    let inicio = Instant::now();

    for step in 0..pedido.pasos {
        if step > 0 && inicio.elapsed() >= pedido.presupuesto {
            break;
        }
        if cuerpos.is_empty() {
            tiempo_delta += pedido.dt;
            continue;
        }
        avanzar_un_subpaso(&mut cuerpos, pedido.dt, &pedido.modelo, pedido.integrador);
        let mut resueltas = 0usize;
        while resueltas < MAX_COLISIONES_POR_PASO && resolver_colisiones_activo(&mut cuerpos) > 0 {
            hubo_colision = true;
            resueltas += 1;
        }
        enfriar_y_purgar(&mut cuerpos, pedido.dt);
        tiempo_delta += pedido.dt;
        if step % cada_muestra == 0 || step + 1 == pedido.pasos {
            let (cm, _, esc_idx) = geometria_robusta(&cuerpos);
            let escapados: HashSet<usize> = esc_idx.into_iter().collect();
            muestras.push(MuestraEstela { cuerpos: cuerpos.clone(), cm, escapados });
        }
    }

    ResultadoPaso {
        generacion: pedido.generacion,
        cuerpos,
        tiempo_delta,
        hubo_colision,
        muestras,
        max_estela: pedido.max_estela,
        alcance_ref: pedido.alcance_ref,
    }
}

fn avanzar_un_subpaso(
    cuerpos: &mut [Cuerpo],
    dt: f64,
    modelo: &ModeloFuerzas,
    integrador: Integrador,
) {
    match integrador {
        Integrador::VelocityVerlet => paso_con_modelo_paralelo(cuerpos, dt, modelo),
        Integrador::Rk4 => paso_rk4(cuerpos, dt, modelo),
    }
}

fn resolver_colisiones_activo(cuerpos: &mut Vec<Cuerpo>) -> usize {
    if cfg!(feature = "paralelo") {
        resolver_colisiones_paralelo(cuerpos)
    } else {
        resolver_colisiones(cuerpos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motor_hilo_ejecuta_y_devuelve_lote() {
        let mut motor = MotorHilo::nuevo();
        let cuerpos = vec![
            Cuerpo::nuevo("sol", "Sol", MASA_SOL, RADIO_SOL, Vec3::cero(), Vec3::cero()),
            Cuerpo::nuevo(
                "tierra",
                "Tierra",
                MASA_TIERRA,
                RADIO_TIERRA,
                Vec3::new(UA, 0.0, 0.0),
                Vec3::new(0.0, 29_780.0, 0.0),
            ),
        ];
        assert!(motor.enviar(PedidoPaso {
            generacion: 1,
            cuerpos,
            dt: 600.0,
            pasos: 4,
            modelo: ModeloFuerzas::solo_newton(),
            integrador: Integrador::VelocityVerlet,
            presupuesto: Duration::from_millis(50),
            max_estela: 500,
            alcance_ref: UA,
        }));
        assert!(motor.en_vuelo());

        let mut recibido = None;
        for _ in 0..100 {
            if let Some(res) = motor.recibir() {
                recibido = Some(res);
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        let res = recibido.expect("el hilo de fondo debió responder");
        assert_eq!(res.generacion, 1);
        assert!((res.tiempo_delta - 2400.0).abs() < 1e-9);
        assert!(!res.muestras.is_empty());
        assert!(!motor.en_vuelo());
    }
}
