//! Cálculo de aceleraciones gravitacionales.
//!
//! # Modelo
//!
//! Implementa la ley de gravitación universal de Newton:
//!
//! ```text
//! a_i = Σ_{j≠i} G * m_j / |r_ij|³ * r_ij
//! ```
//!
//! donde `r_ij = r_j - r_i` es el vector que apunta de `i` hacia `j`.
//!
//! # ¿Por qué O(N²) directo?
//!
//! Para el Sistema Solar (N=9) y escenarios educativos (N<100),
//! la fuerza bruta es más rápida que Barnes-Hut o FMM por bajo overhead.
//! Ver ADR-0001 y plan Etapa 7.

use crate::constantes::G;
use crate::cuerpo::Cuerpo;
use crate::vector::Vec3;

fn aceleracion_cuerpo(cuerpos: &[Cuerpo], i: usize) -> Vec3 {
    let mut acc = Vec3::cero();
    let pos_i = cuerpos[i].posicion;
    for (j, cj) in cuerpos.iter().enumerate() {
        if i == j {
            continue; // un cuerpo no se atrae a sí mismo
        }

        // vector de i hacia j
        let r_ij = cj.posicion.restar(&pos_i);
        let distancia = r_ij.norma();

        // evitar división por cero en colisiones exactas
        if distancia < 1.0 {
            continue;
        }

        // a_i += G * m_j / |r_ij|³ * r_ij
        let factor = G * cj.masa / (distancia * distancia * distancia);
        acc += r_ij.escalar(factor);
    }
    acc
}

/// Calcula la aceleración gravitacional de cada cuerpo del sistema.
///
/// # Algoritmo
///
/// Para cada cuerpo `i`, suma las contribuciones de todos los demás `j`:
///
/// ```text
/// a_i += G * m_j / |r_ij|³ * r_ij
/// ```
///
/// # Complejidad
///
/// * Tiempo: O(N²) donde N es el número de cuerpos
/// * Memoria: O(N) para el vector de resultado
///
/// # Argumentos
///
/// * `cuerpos` — slice de cuerpos con masa, posición y velocidad actual
///
/// # Retorna
///
/// * `Vec<Vec3>` — aceleración de cada cuerpo en m/s², en el mismo orden que `cuerpos`
///
/// # Ejemplo
///
/// ```
/// use fractal_fisica::cuerpo::Cuerpo;
/// use fractal_fisica::gravedad::calcular_aceleraciones;
/// use fractal_fisica::vector::Vec3;
///
/// let cuerpos = vec![
///     Cuerpo::nuevo("sol", "Sol", 1.989e30, 6.957e8, Vec3::cero(), Vec3::cero()),
///     Cuerpo::nuevo("tierra", "Tierra", 5.972e24, 6.371e6,
///         Vec3::new(1.496e11, 0.0, 0.0), Vec3::new(0.0, 29780.0, 0.0)),
/// ];
/// let a = calcular_aceleraciones(&cuerpos);
/// assert_eq!(a.len(), 2);
/// // La aceleración del Sol es despreciable pero no cero
/// assert!(a[0].norma() > 0.0);
/// // La Tierra siente la atracción del Sol
/// assert!(a[1].norma() > 0.0);
/// ```
pub fn calcular_aceleraciones(cuerpos: &[Cuerpo]) -> Vec<Vec3> {
    (0..cuerpos.len()).map(|i| aceleracion_cuerpo(cuerpos, i)).collect()
}

/// Calcula las aceleraciones gravitacionales solo para el subrango `[inicio, fin)`.
///
/// Útil para particionar el cómputo en nodos distribuidos manteniendo el mismo
/// orden fijo de suma (`0..N`) que [`calcular_aceleraciones`].
pub fn calcular_aceleraciones_rango(cuerpos: &[Cuerpo], inicio: usize, fin: usize) -> Vec<Vec3> {
    let fin_acotado = fin.min(cuerpos.len());
    if inicio >= fin_acotado {
        return Vec::new();
    }
    #[cfg(feature = "paralelo")]
    {
        use rayon::prelude::*;
        (inicio..fin_acotado).into_par_iter().map(|i| aceleracion_cuerpo(cuerpos, i)).collect()
    }
    #[cfg(not(feature = "paralelo"))]
    {
        (inicio..fin_acotado).map(|i| aceleracion_cuerpo(cuerpos, i)).collect()
    }
}

/// Calcula las aceleraciones gravitacionales en paralelo entre hilos cuando la
/// feature `paralelo` está activa.
///
/// Si la feature `paralelo` está desactivada, delega en [`calcular_aceleraciones`].
/// Garantiza determinismo numérico sumando las contribuciones `j = 0..N` en orden fijo.
pub fn calcular_aceleraciones_paralelo(cuerpos: &[Cuerpo]) -> Vec<Vec3> {
    #[cfg(feature = "paralelo")]
    {
        use rayon::prelude::*;
        (0..cuerpos.len()).into_par_iter().map(|i| aceleracion_cuerpo(cuerpos, i)).collect()
    }
    #[cfg(not(feature = "paralelo"))]
    {
        calcular_aceleraciones(cuerpos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sistema_de_un_cuerpo_no_acelera() {
        let cuerpos =
            vec![Cuerpo::nuevo("sol", "Sol", 1.989e30, 6.957e8, Vec3::cero(), Vec3::cero())];
        let a = calcular_aceleraciones(&cuerpos);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0], Vec3::cero());
    }

    #[test]
    fn dos_cuerpos_se_atraen_mutuamente() {
        let cuerpos = vec![
            Cuerpo::nuevo("a", "A", 1e30, 1e8, Vec3::cero(), Vec3::cero()),
            Cuerpo::nuevo("b", "B", 1e24, 1e6, Vec3::new(1e11, 0.0, 0.0), Vec3::cero()),
        ];
        let a = calcular_aceleraciones(&cuerpos);
        // A atrae hacia B (dirección +X)
        assert!(a[0].x > 0.0);
        // B atrae hacia A (dirección -X)
        assert!(a[1].x < 0.0);
        // Tercera ley: magnitudes proporcionales a masas
        let razon = a[1].norma() / a[0].norma();
        assert!((razon - 1e30 / 1e24).abs() < 1e-6);
    }

    #[test]
    fn simetra_de_fuerzas_tercera_ley() {
        let cuerpos = vec![
            Cuerpo::nuevo("a", "A", 1e30, 1e8, Vec3::cero(), Vec3::cero()),
            Cuerpo::nuevo("b", "B", 1e24, 1e6, Vec3::new(1e11, 0.0, 0.0), Vec3::cero()),
        ];
        let a = calcular_aceleraciones(&cuerpos);
        // a_a * m_a = -a_b * m_b  (conservación de momento)
        let momento_total = a[0].escalar(cuerpos[0].masa) + a[1].escalar(cuerpos[1].masa);
        assert!(momento_total.norma() < 1e-10);
    }

    fn sistema_prueba(n: usize) -> Vec<Cuerpo> {
        (0..n)
            .map(|i| {
                let ang = (i as f64) * 0.37;
                let r = 1.0e11 * (1.0 + (i % 7) as f64 * 0.45);
                let z = ((i % 5) as f64 - 2.0) * 1.2e10;
                let masa = 1.0e24 * (1.0 + (i % 11) as f64 * 2.5);
                let vel = 22_000.0 / (1.0 + (i % 7) as f64 * 0.3);
                Cuerpo::nuevo(
                    &format!("c{i}"),
                    &format!("Cuerpo {i}"),
                    masa,
                    6.0e6,
                    Vec3::new(r * ang.cos(), r * ang.sin(), z),
                    Vec3::new(-vel * ang.sin(), vel * ang.cos(), 150.0 * ((i % 3) as f64 - 1.0)),
                )
            })
            .collect()
    }

    #[test]
    fn paralelo_equivale_a_secuencial() {
        use crate::integrador::{paso_velocity_verlet, paso_velocity_verlet_paralelo};
        use crate::metricas::energia_total;

        let cuerpos = sistema_prueba(64);
        let seq = calcular_aceleraciones(&cuerpos);
        let par = calcular_aceleraciones_paralelo(&cuerpos);
        assert_eq!(seq.len(), par.len());
        for (a, b) in seq.iter().zip(par.iter()) {
            assert!((a.x - b.x).abs() < 1e-9);
            assert!((a.y - b.y).abs() < 1e-9);
            assert!((a.z - b.z).abs() < 1e-9);
        }

        let mut sim_seq = cuerpos.clone();
        let mut sim_par = cuerpos;
        for _ in 0..10 {
            paso_velocity_verlet(&mut sim_seq, 3600.0);
            paso_velocity_verlet_paralelo(&mut sim_par, 3600.0);
        }
        let e_seq = energia_total(&sim_seq);
        let e_par = energia_total(&sim_par);
        assert!((e_seq - e_par).abs() <= 1e-9 * e_seq.abs().max(1.0));
    }

    #[test]
    fn rango_equivale_a_global() {
        let cuerpos = sistema_prueba(25);
        let global = calcular_aceleraciones(&cuerpos);
        let mut combinado = Vec::new();
        for (ini, fin) in [(0, 7), (7, 15), (15, 25)] {
            combinado.extend(calcular_aceleraciones_rango(&cuerpos, ini, fin));
        }
        assert_eq!(combinado.len(), global.len());
        for (a, b) in global.iter().zip(combinado.iter()) {
            assert!((a.x - b.x).abs() < 1e-12);
            assert!((a.y - b.y).abs() < 1e-12);
            assert!((a.z - b.z).abs() < 1e-12);
        }
    }
}
