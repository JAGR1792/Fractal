//! Datos físicos reales de planetas, escala logarítmica, inclinación axial y rotación.
//!
//! Todos los radios y períodos se expresan en SI (metros y segundos). Para la
//! visualización se aplica escala logarítmica independiente de la distancia
//! cámara-planeta (los planetas solo varían con el zoom, no con la perspectiva
//! exponencial).

use fractal_fisica::prelude::{DIA, Vec3};
use std::f64::consts::TAU;

/// Datos astronómicos reales de un cuerpo del Sistema Solar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DatosPlaneta {
    /// Identificador canónico en minúsculas.
    pub id: &'static str,
    /// Radio medio físico en metros (IAU / NASA).
    pub radio_real_m: f64,
    /// Período orbital sidéreo en segundos (0.0 para la estrella central).
    pub periodo_orbital_s: f64,
    /// Período de rotación sidéreo en segundos (negativo = retrógrado).
    pub periodo_rotacion_s: f64,
    /// Oblicuidad o inclinación del eje respecto a la normal orbital (grados).
    pub inclinacion_eje_grados: f64,
    /// `true` si posee sistema de anillos prominente (Saturno).
    pub tiene_anillos: bool,
}

/// Propiedades resueltas para cualquier cuerpo de la simulación.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PropiedadesCuerpo {
    pub radio_real_m: f64,
    pub periodo_orbital_s: f64,
    pub periodo_rotacion_s: f64,
    pub inclinacion_eje_grados: f64,
    pub tiene_anillos: bool,
}

/// Catálogo oficial con radios, períodos orbitales, rotación e inclinación axial reales (NASA / IAU).
pub const DATOS_PLANETARIOS: &[DatosPlaneta] = &[
    DatosPlaneta {
        id: "sol",
        radio_real_m: 6.957e8,
        periodo_orbital_s: 0.0,
        periodo_rotacion_s: 25.38 * DIA,
        inclinacion_eje_grados: 7.25,
        tiene_anillos: false,
    },
    DatosPlaneta {
        id: "mercurio",
        radio_real_m: 2.4397e6,
        periodo_orbital_s: 87.969 * DIA,
        periodo_rotacion_s: 58.646 * DIA,
        inclinacion_eje_grados: 0.034,
        tiene_anillos: false,
    },
    DatosPlaneta {
        id: "venus",
        radio_real_m: 6.0518e6,
        periodo_orbital_s: 224.701 * DIA,
        periodo_rotacion_s: -243.025 * DIA,
        inclinacion_eje_grados: 177.36,
        tiene_anillos: false,
    },
    DatosPlaneta {
        id: "tierra",
        radio_real_m: 6.371e6,
        periodo_orbital_s: 365.256 * DIA,
        periodo_rotacion_s: 86_164.1,
        inclinacion_eje_grados: 23.44,
        tiene_anillos: false,
    },
    DatosPlaneta {
        id: "luna",
        radio_real_m: 1.7374e6,
        periodo_orbital_s: 27.322 * DIA,
        periodo_rotacion_s: 27.322 * DIA,
        inclinacion_eje_grados: 6.68,
        tiene_anillos: false,
    },
    DatosPlaneta {
        id: "marte",
        radio_real_m: 3.3895e6,
        periodo_orbital_s: 686.980 * DIA,
        periodo_rotacion_s: 88_642.7,
        inclinacion_eje_grados: 25.19,
        tiene_anillos: false,
    },
    DatosPlaneta {
        id: "jupiter",
        radio_real_m: 6.9911e7,
        periodo_orbital_s: 4_332.59 * DIA,
        periodo_rotacion_s: 35_730.0,
        inclinacion_eje_grados: 3.13,
        tiene_anillos: false,
    },
    DatosPlaneta {
        id: "saturno",
        radio_real_m: 5.8232e7,
        periodo_orbital_s: 10_759.22 * DIA,
        periodo_rotacion_s: 38_052.0,
        inclinacion_eje_grados: 26.73,
        tiene_anillos: true,
    },
    DatosPlaneta {
        id: "urano",
        radio_real_m: 2.5362e7,
        periodo_orbital_s: 30_688.5 * DIA,
        periodo_rotacion_s: -62_064.0,
        inclinacion_eje_grados: 97.77,
        tiene_anillos: false,
    },
    DatosPlaneta {
        id: "neptuno",
        radio_real_m: 2.4622e7,
        periodo_orbital_s: 60_195.0 * DIA,
        periodo_rotacion_s: 57_996.0,
        inclinacion_eje_grados: 28.32,
        tiene_anillos: false,
    },
];

/// Normaliza un identificador de cuerpo al nombre canónico en español.
pub fn id_canonico(id: &str) -> &str {
    match id.trim().to_ascii_lowercase().as_str() {
        "sun" | "sol" => "sol",
        "mercury" | "mercurio" => "mercurio",
        "venus" => "venus",
        "earth" | "tierra" => "tierra",
        "moon" | "luna" => "luna",
        "mars" | "marte" => "marte",
        "jupiter" => "jupiter",
        "saturn" | "saturno" => "saturno",
        "uranus" | "urano" => "urano",
        "neptune" | "neptuno" => "neptuno",
        _ => id,
    }
}

/// Busca los datos reales de un cuerpo por su `id` (español o inglés).
pub fn datos_planeta(id: &str) -> Option<&'static DatosPlaneta> {
    let clave = id_canonico(id);
    DATOS_PLANETARIOS.iter().find(|d| d.id == clave)
}

/// Obtiene propiedades resueltas para cualquier cuerpo (real si existe en catálogo, o fallback).
pub fn propiedades_cuerpo(id: &str, radio_fallback_m: f64) -> PropiedadesCuerpo {
    if let Some(d) = datos_planeta(id) {
        PropiedadesCuerpo {
            radio_real_m: d.radio_real_m,
            periodo_orbital_s: d.periodo_orbital_s,
            periodo_rotacion_s: d.periodo_rotacion_s,
            inclinacion_eje_grados: d.inclinacion_eje_grados,
            tiene_anillos: d.tiene_anillos,
        }
    } else {
        PropiedadesCuerpo {
            radio_real_m: radio_fallback_m.max(1.0),
            periodo_orbital_s: 0.0,
            periodo_rotacion_s: DIA,
            inclinacion_eje_grados: 15.0,
            tiene_anillos: false,
        }
    }
}

/// Normalización logarítmica de radios físicos al rango `[0, 1]`.
pub fn radio_logaritmico_normalizado(radio_m: f64, r_min: f64, r_max: f64) -> f64 {
    let r = radio_m.max(1.0);
    let lo = r_min.max(1.0);
    let hi = r_max.max(lo);
    if hi <= lo * 1.01 {
        return 0.5;
    }
    ((r.ln() - lo.ln()) / (hi.ln() - lo.ln())).clamp(0.0, 1.0)
}

/// Rango `(min, max)` de radios reales del conjunto de cuerpos.
pub fn rango_radios_reales(ids_y_radios: impl IntoIterator<Item = (String, f64)>) -> (f64, f64) {
    let mut min_r = f64::INFINITY;
    let mut max_r = 0.0_f64;
    for (id, r_esc) in ids_y_radios {
        let r = propiedades_cuerpo(&id, r_esc).radio_real_m;
        min_r = min_r.min(r);
        max_r = max_r.max(r);
    }
    if !min_r.is_finite() || max_r <= 0.0 { (1.0, 1.0) } else { (min_r, max_r) }
}

/// Radio visual en píxeles usando escala logarítmica y el zoom global.
///
/// No recibe la distancia de la cámara al planeta: el tamaño en pantalla
/// es independiente de la distancia para evitar la cámara exponencial.
pub fn radio_pantalla_planeta(
    radio_m: f64,
    rango_radios: (f64, f64),
    zoom: f64,
    min_lado_px: f32,
    sistema_grande: bool,
) -> f32 {
    let t = radio_logaritmico_normalizado(radio_m, rango_radios.0, rango_radios.1) as f32;
    let escala_vp = (min_lado_px / 760.0).clamp(0.35, 1.45);
    let (base_min, base_max) = if sistema_grande {
        (3.8 * escala_vp, 17.0 * escala_vp)
    } else {
        (6.5 * escala_vp, 19.0 * escala_vp)
    };
    let r_base = base_min + (base_max - base_min) * t;
    let z = zoom.max(1e-6);
    let factor_zoom = if z >= 1.0 { 1.0 + 0.9 * z.ln() } else { 1.0 / (1.0 + 0.35 * (-z.ln())) };
    (r_base * factor_zoom as f32).clamp(2.5, (min_lado_px * 0.44).max(3.0))
}

/// Período visual de rotación (segundos de reloj por vuelta) en escala logarítmica.
///
/// Comprime el rango real (de 9.9 h en Júpiter a 243 días en Venus) para que
/// todos los cuerpos giren de forma visible y coherente manteniendo el orden real.
pub fn periodo_visual_rotacion_s(periodo_real_s: f64) -> f64 {
    const T_REF_JUPITER: f64 = 35_730.0;
    let abs_p = periodo_real_s.abs().max(60.0);
    let ratio = (abs_p / T_REF_JUPITER).max(1.0);
    let lento_menor =
        if abs_p < T_REF_JUPITER { (abs_p / T_REF_JUPITER).sqrt().max(0.35) } else { 1.0 };
    2.2 * lento_menor * (1.0 + 1.55 * ratio.ln())
}

/// Escala logarítmica normalizada del período orbital real (respecto a Mercurio..Neptuno).
pub fn periodo_orbital_logaritmico(periodo_orbital_s: f64) -> f64 {
    if periodo_orbital_s <= 0.0 {
        return 0.0;
    }
    let t_min = 87.969 * DIA;
    let t_max = 60_195.0 * DIA;
    ((periodo_orbital_s.max(t_min).ln() - t_min.ln()) / (t_max.ln() - t_min.ln())).clamp(0.0, 1.0)
}

/// Ángulo acumulado de rotación propia en `[0, TAU)` alrededor del polo norte del planeta.
///
/// Convención IAU: la oblicuidad axial (> 90° en Venus y Urano) ya invierte el
/// polo norte respecto a `+Z`, de modo que una rotación positiva alrededor del
/// propio eje norte produce automáticamente rotación retrógrada vista desde `+Z`.
pub fn angulo_rotacion_rad(periodo_real_s: f64, reloj_rotacion_s: f64) -> f64 {
    let t_vis = periodo_visual_rotacion_s(periodo_real_s).max(0.1);
    let vueltas = (reloj_rotacion_s / t_vis).rem_euclid(1.0);
    vueltas * TAU
}

/// Base ortonormal `[eje_x, eje_y, eje_norte]` de un planeta con inclinación axial y giro.
///
/// El eje norte parte de `+Z` y se inclina `inclinacion_grados` hacia `+Y`; luego
/// `eje_x` y `eje_y` rotan `angulo_rad` en el plano ecuatorial del planeta.
pub fn base_axial_planeta(inclinacion_grados: f64, angulo_rad: f64) -> [Vec3; 3] {
    let tilt = inclinacion_grados.to_radians();
    let st = tilt.sin();
    let ct = tilt.cos();

    // Polo norte inclinado en el plano YZ.
    let eje_norte = Vec3::new(0.0, st, ct).normalizar().unwrap_or(Vec3::new(0.0, 0.0, 1.0));
    // Ejes base del ecuador antes del giro propio.
    let eq_x = Vec3::new(1.0, 0.0, 0.0);
    let eq_y = Vec3::new(0.0, ct, -st);

    let (sa, ca) = angulo_rad.sin_cos();
    let eje_x = eq_x.escalar(ca).sumar(&eq_y.escalar(sa)).normalizar().unwrap_or(eq_x);
    let eje_y = eje_norte.cruz(&eje_x).normalizar().unwrap_or(eq_y);
    [eje_x, eje_y, eje_norte]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogo_completo_con_radios_periodos_e_inclinaciones() {
        for id in [
            "sol", "mercurio", "venus", "tierra", "luna", "marte", "jupiter", "saturno", "urano",
            "neptuno",
        ] {
            let d = datos_planeta(id).unwrap_or_else(|| panic!("falta {id}"));
            assert!(d.radio_real_m > 0.0);
            assert!(d.periodo_rotacion_s != 0.0);
            assert!(d.inclinacion_eje_grados >= 0.0 && d.inclinacion_eje_grados <= 180.0);
        }
        assert!(datos_planeta("earth").is_some());
        assert!(datos_planeta("saturn").is_some());
        assert!(datos_planeta("saturno").unwrap().tiene_anillos);
    }

    #[test]
    fn escala_logaritmica_es_monotona_e_independiente_de_distancia() {
        let rango = (1.7374e6, 6.957e8);
        let r_merc = radio_pantalla_planeta(2.4397e6, rango, 1.0, 800.0, true);
        let r_tier = radio_pantalla_planeta(6.371e6, rango, 1.0, 800.0, true);
        let r_jup = radio_pantalla_planeta(6.9911e7, rango, 1.0, 800.0, true);
        let r_sol = radio_pantalla_planeta(6.957e8, rango, 1.0, 800.0, true);
        assert!(r_merc < r_tier && r_tier < r_jup && r_jup < r_sol);
        // Al hacer zoom 1000x, el radio crece de forma controlada y sin explotar.
        let r_zoom = radio_pantalla_planeta(6.371e6, rango, 1000.0, 800.0, true);
        assert!(r_zoom > r_tier && r_zoom <= 800.0 * 0.44);
    }

    #[test]
    fn rotacion_avanza_y_respeta_inclinacion_y_retrogrados() {
        let tierra = datos_planeta("tierra").unwrap();
        let venus = datos_planeta("venus").unwrap();
        let urano = datos_planeta("urano").unwrap();

        let a0 = angulo_rotacion_rad(tierra.periodo_rotacion_s, 0.0);
        let a1 = angulo_rotacion_rad(tierra.periodo_rotacion_s, 1.0);
        assert_eq!(a0, 0.0);
        assert!(a1 > 0.0 && a1 < TAU);

        // Orden de velocidades angulares reales: Júpiter más rápido que Tierra, Tierra más que Venus.
        let jup = datos_planeta("jupiter").unwrap();
        assert!(
            periodo_visual_rotacion_s(jup.periodo_rotacion_s)
                < periodo_visual_rotacion_s(tierra.periodo_rotacion_s)
        );
        assert!(
            periodo_visual_rotacion_s(tierra.periodo_rotacion_s)
                < periodo_visual_rotacion_s(venus.periodo_rotacion_s)
        );

        // Eje inclinado de la Tierra ~23.44° y Urano > 90° (apunta por debajo del ecuador eclíptico).
        let base_t = base_axial_planeta(tierra.inclinacion_eje_grados, 0.3);
        let cos_t = base_t[2].z;
        assert!((cos_t - 23.44_f64.to_radians().cos()).abs() < 1e-12);
        let base_u = base_axial_planeta(urano.inclinacion_eje_grados, 0.3);
        assert!(base_u[2].z < 0.0, "Urano tiene oblicuidad > 90°");
        let base_v = base_axial_planeta(venus.inclinacion_eje_grados, 0.3);
        assert!(base_v[2].z < -0.99, "Venus tiene eje casi invertido (177.36°)");
    }
}
