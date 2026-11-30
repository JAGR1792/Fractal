//! Biblioteca del cluster distribuido multi-proceso de Fractal.
//!
//! Implementa un modelo coordinador-trabajadores sobre TCP con Velocity Verlet
//! en dos fases (posiciones y velocidades), garantizando equivalencia numérica con
//! la ejecución secuencial de `fractal-fisica`.

pub mod coordinador;
pub mod io;
pub mod nodo;
pub mod protocolo;
