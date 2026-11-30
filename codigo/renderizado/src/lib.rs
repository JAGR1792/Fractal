//! Punto de entrada de fractal-renderizado.
//!
//! Biblioteca pura: interpolación + culling. Sin wgpu/wasm-bindgen aquí
//! para que `cargo test` corra en nativo. El binding WASM vive en
//! `aplicaciones/web` (wasm-pack) y llama a estas funciones.
//!
//! La feature opcional `paralelo` habilita `rayon` en nativo. Permanece
//! desactivada por defecto porque en WASM `rayon` requiere `wasm-bindgen-rayon`
//! y `SharedArrayBuffer` en navegador.

pub mod culling;
pub mod interpolador;

/// Re-exportaciones convenientes para culling e interpolación.
pub mod prelude {
    pub use crate::culling::{
        Frustum, esfera_visible, filtrar_visibles, filtrar_visibles_paralelo,
    };
    pub use crate::interpolador::{interpolar_posiciones, interpolar_posiciones_paralelo};
}
