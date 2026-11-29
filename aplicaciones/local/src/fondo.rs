//! Fondo espacial para vistas 2D y 3D.
//!
//! - Vista 2D: fondo sobrio previo a `94c43a3` con estrellas sutiles fijas.
//! - Vista 3D: cielo estrellado esférico que acompaña libremente órbita y vuelo.

use crate::camara::BaseCamara;
use eframe::egui::{self, Color32, Pos2, Rect};
use fractal_fisica::prelude::Vec3;
use std::f64::consts::TAU;
use std::sync::OnceLock;

#[derive(Clone, Copy)]
struct Estrella3D {
    dir: Vec3,
    brillo: f32,
    tam: f32,
}

fn catalogo_3d() -> &'static [Estrella3D] {
    static CAT: OnceLock<Vec<Estrella3D>> = OnceLock::new();
    CAT.get_or_init(|| {
        let mut s: u32 = 0xA11CE;
        let mut rnd = || {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            (s >> 8) as f64 / (0x00FF_FFFF as f64)
        };
        let mut out = Vec::with_capacity(380);
        for _ in 0..380 {
            let z = rnd() * 2.0 - 1.0;
            let phi = rnd() * TAU;
            let r_xy = (1.0 - z * z).max(0.0).sqrt();
            let b = rnd() as f32;
            out.push(Estrella3D {
                dir: Vec3::new(r_xy * phi.cos(), r_xy * phi.sin(), z),
                brillo: 0.22 + b * 0.72,
                tam: if b > 0.93 {
                    1.5
                } else if b > 0.72 {
                    1.05
                } else {
                    0.7
                },
            });
        }
        out
    })
}

/// Fondo 2D limpio restaurado (estilo previo a `94c43a3`).
pub fn dibujar_2d(painter: &egui::Painter, rect: Rect) {
    painter.rect_filled(rect, 0.0, Color32::from_rgb(12, 14, 22));
}

/// Cielo estrellado 3D esférico independiente de la distancia de cámara.
pub fn dibujar_3d(painter: &egui::Painter, rect: Rect, base: &BaseCamara, fov_rad: f64) {
    painter.rect_filled(rect, 0.0, Color32::from_rgb(3, 4, 10));
    let h = (rect.height() as f64).max(1.0);
    let focal = (0.5 * h) / (0.5 * fov_rad).tan();
    let cx_rect = rect.center().x as f64;
    let cy_rect = rect.center().y as f64;

    for e in catalogo_3d() {
        let cz = e.dir.punto(&base.adelante);
        if cz <= 0.05 {
            continue;
        }
        let cx = e.dir.punto(&base.derecha);
        let cy = e.dir.punto(&base.arriba);
        let p =
            Pos2::new((cx_rect + (cx / cz) * focal) as f32, (cy_rect - (cy / cz) * focal) as f32);
        if !rect.contains(p) {
            continue;
        }
        let a = (e.brillo * 220.0).clamp(30.0, 220.0) as u8;
        painter.circle_filled(p, e.tam, Color32::from_rgba_unmultiplied(220, 228, 255, a));
    }
}
