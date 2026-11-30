//! Colisiones inelásticas → fragmentos ardientes (estilo Universe Sandbox).
//!
//! Si dos esferas físicas se solapan (`dist < r_i + r_j`):
//! * el cuerpo menor (o ambos si son comparables) se destroza en escombros
//! * los escombros salen con Δv radial, `calor` alto, y se enfrían hasta desaparecer

use crate::cuerpo::Cuerpo;
use crate::vector::Vec3;
use std::sync::atomic::{AtomicU64, Ordering};

/// Densidad rocosa de referencia para estimar radio a partir de masa (kg/m³).
const DENSIDAD_ROCA: f64 = 3_000.0;
/// Densidad típica de escombro fundido (un poco menor).
const DENSIDAD_ESCOMBRO: f64 = 2_200.0;
/// Límite máximo de escombros activos simultáneamente para evitar crecimiento sin cota.
const MAX_ESCOMBROS: usize = 96;
/// Umbral mínimo de masa (kg) para considerar un cuerpo como estrella.
const MASA_ESTRELLA_MIN: f64 = 1.0e29;

static SECUENCIA_ESCOMBRO: AtomicU64 = AtomicU64::new(1);

/// Indica si un cuerpo es una estrella (por identificador o masa estelar).
pub fn es_estrella(c: &Cuerpo) -> bool {
    matches!(c.id.to_ascii_lowercase().as_str(), "sol" | "sun") || c.masa >= MASA_ESTRELLA_MIN
}

/// Radio de una esfera uniforme con masa y densidad dadas (en metros).
///
/// Devuelve `1.0` m si los parámetros no son finitos o son no positivos.
pub fn radio_desde_masa(masa: f64, densidad: f64) -> f64 {
    if !masa.is_finite() || masa <= 0.0 || !densidad.is_finite() {
        return 1.0;
    }
    let vol = masa / densidad.max(1.0);
    (vol * 3.0 / (4.0 * std::f64::consts::PI)).cbrt().max(1.0)
}

fn es_vec_finito(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

fn absorber_en_mayor(mayor: Cuerpo, masa_sum: f64, v_cm: Vec3) -> Cuerpo {
    let dens = densidad_estimada(&mayor);
    let mut sobreviviente = mayor;
    sobreviviente.masa = masa_sum;
    sobreviviente.velocidad = if es_vec_finito(v_cm) { v_cm } else { Vec3::cero() };
    sobreviviente.radio = radio_desde_masa(sobreviviente.masa, dens);
    sobreviviente
}

fn densidad_estimada(c: &Cuerpo) -> f64 {
    let vol = 4.0 / 3.0 * std::f64::consts::PI * c.radio.powi(3);
    if vol <= 0.0 || !vol.is_finite() {
        return DENSIDAD_ROCA;
    }
    (c.masa / vol).clamp(200.0, 20_000.0)
}

struct ParametrosEscombros<'a> {
    origen: Vec3,
    v_cm: Vec3,
    eje: Vec3,
    masa_total: f64,
    v_rel: f64,
    radio_exclusion: f64,
    n: usize,
    etiqueta: &'a str,
}

fn par_colisiona(ci: &Cuerpo, cj: &Cuerpo) -> bool {
    if ci.es_escombro() && cj.es_escombro() {
        return false;
    }
    if (ci.es_escombro() && ci.calor > 0.92 && !es_estrella(cj))
        || (cj.es_escombro() && cj.calor > 0.92 && !es_estrella(ci))
    {
        return false;
    }
    let d = ci.posicion.distancia(&cj.posicion);
    let limite = ci.radio + cj.radio;
    d.is_finite() && limite.is_finite() && limite > 0.0 && d < limite
}

fn detectar_par_colision(cuerpos: &[Cuerpo]) -> Option<(usize, usize)> {
    let n = cuerpos.len();
    for i in 0..n {
        for j in (i + 1)..n {
            if par_colisiona(&cuerpos[i], &cuerpos[j]) {
                return Some((i, j));
            }
        }
    }
    None
}

/// Detecta todos los pares de cuerpos solapados en paralelo cuando la feature `paralelo`
/// está habilitada.
///
/// Devuelve los índices `(i, j)` con `i < j` ordenados lexicográficamente para garantizar
/// determinismo frente al orden de planificación de hilos.
pub fn detectar_pares_colision_paralelo(cuerpos: &[Cuerpo]) -> Vec<(usize, usize)> {
    let n = cuerpos.len();
    if n < 2 {
        return Vec::new();
    }
    #[cfg(feature = "paralelo")]
    {
        use rayon::prelude::*;
        let mut pares: Vec<(usize, usize)> = (0..n)
            .into_par_iter()
            .flat_map_iter(|i| {
                ((i + 1)..n)
                    .filter(move |&j| par_colisiona(&cuerpos[i], &cuerpos[j]))
                    .map(move |j| (i, j))
            })
            .collect();
        pares.sort_unstable();
        pares
    }
    #[cfg(not(feature = "paralelo"))]
    {
        let mut pares = Vec::new();
        for i in 0..n {
            for j in (i + 1)..n {
                if par_colisiona(&cuerpos[i], &cuerpos[j]) {
                    pares.push((i, j));
                }
            }
        }
        pares
    }
}

/// Detecta pares solapados y resuelve absorción estelar o fragmentación planetaria.
///
/// Devuelve cuántas colisiones se resolvieron en esta pasada (0 o 1).
pub fn resolver_colisiones(cuerpos: &mut Vec<Cuerpo>) -> usize {
    if cuerpos.len() < 2 {
        return 0;
    }
    let Some((i, j)) = detectar_par_colision(cuerpos) else {
        return 0;
    };
    aplicar_colision_par(cuerpos, i, j)
}

/// Variante que paraleliza la fase de detección de colisiones (`detectar_pares_colision_paralelo`)
/// antes de aplicar la resolución sin mutación concurrente compartida.
pub fn resolver_colisiones_paralelo(cuerpos: &mut Vec<Cuerpo>) -> usize {
    if cuerpos.len() < 2 {
        return 0;
    }
    let pares = detectar_pares_colision_paralelo(cuerpos);
    let Some(&(i, j)) = pares.first() else {
        return 0;
    };
    aplicar_colision_par(cuerpos, i, j)
}

fn aplicar_colision_par(cuerpos: &mut Vec<Cuerpo>, i: usize, j: usize) -> usize {
    let (ia, ib) = if cuerpos[i].masa >= cuerpos[j].masa { (i, j) } else { (j, i) };
    let mayor = cuerpos[ia].clone();
    let menor = cuerpos[ib].clone();

    let mut nuevos: Vec<Cuerpo> = Vec::with_capacity(cuerpos.len() + 14);
    for (k, c) in cuerpos.iter().enumerate() {
        if k != ia && k != ib {
            nuevos.push(c.clone());
        }
    }

    let masa_sum = (mayor.masa + menor.masa).max(1.0);
    let punto_raw = mayor
        .posicion
        .escalar(menor.masa)
        .sumar(&menor.posicion.escalar(mayor.masa))
        .escalar(1.0 / masa_sum);
    let punto = if es_vec_finito(punto_raw) { punto_raw } else { Vec3::cero() };
    let v_cm_raw = mayor
        .velocidad
        .escalar(mayor.masa)
        .sumar(&menor.velocidad.escalar(menor.masa))
        .escalar(1.0 / masa_sum);
    let v_cm = if es_vec_finito(v_cm_raw) { v_cm_raw } else { Vec3::cero() };
    let dir =
        menor.posicion.restar(&mayor.posicion).normalizar().unwrap_or(Vec3::new(1.0, 0.0, 0.0));
    let v_rel = menor.velocidad.restar(&mayor.velocidad).norma();
    let v_rel = if v_rel.is_finite() { v_rel.max(100.0) } else { 100.0 };
    let razon = mayor.masa / menor.masa.max(1.0);

    if es_estrella(&mayor) {
        // Absorción limpia por estrella: conserva masa y momento lineal sin fragmentar.
        nuevos.push(absorber_en_mayor(mayor, masa_sum, v_cm));
    } else if razon > 40.0 {
        // Impacto contra gigante planetario: sobrevive el mayor y el menor se fragmenta fuera.
        let absorbida = menor.masa * 0.65;
        let escombro_masa = (menor.masa - absorbida).max(1.0);
        let dens = densidad_estimada(&mayor);
        let mut sobreviviente = mayor;
        sobreviviente.masa += absorbida;
        sobreviviente.radio = radio_desde_masa(sobreviviente.masa, dens);
        let impulso = dir.escalar(v_rel * 0.02 * (menor.masa / sobreviviente.masa));
        if es_vec_finito(impulso) {
            sobreviviente.velocidad += impulso;
        }
        let radio_excl = sobreviviente.radio * 1.35;
        let pos_sobrev = sobreviviente.posicion;
        nuevos.push(sobreviviente);

        let activos_frag = nuevos.iter().filter(|c| c.es_escombro()).count();
        let cupo = MAX_ESCOMBROS.saturating_sub(activos_frag);
        if cupo >= 4 && !menor.es_escombro() {
            spawn_escombros(
                &mut nuevos,
                ParametrosEscombros {
                    origen: pos_sobrev,
                    v_cm,
                    eje: dir,
                    masa_total: escombro_masa,
                    v_rel,
                    radio_exclusion: radio_excl,
                    n: cupo.min(10),
                    etiqueta: &menor.id,
                },
            );
        }
    } else if menor.es_escombro() && !mayor.es_escombro() {
        // Un escombro ya enfriado contra un planeta comparable se absorbe sin crear cascada.
        nuevos.push(absorber_en_mayor(mayor, masa_sum, v_cm));
    } else {
        // Colisión planeta contra planeta: destrucción mutua en nube de escombros sin solapes.
        let activos_frag = nuevos.iter().filter(|c| c.es_escombro()).count();
        let cupo = MAX_ESCOMBROS.saturating_sub(activos_frag);
        if cupo >= 4 {
            spawn_escombros(
                &mut nuevos,
                ParametrosEscombros {
                    origen: punto,
                    v_cm,
                    eje: dir,
                    masa_total: masa_sum,
                    v_rel,
                    radio_exclusion: (mayor.radio + menor.radio) * 0.6,
                    n: cupo.min(14),
                    etiqueta: "impacto",
                },
            );
        }
    }

    *cuerpos = nuevos;
    1
}

fn spawn_escombros(out: &mut Vec<Cuerpo>, p: ParametrosEscombros<'_>) {
    let n = p.n.max(4);
    let masa_frag = (p.masa_total / n as f64).max(1.0);
    let radio = radio_desde_masa(masa_frag, DENSIDAD_ESCOMBRO);
    if !masa_frag.is_finite() || !radio.is_finite() || masa_frag <= 0.0 || radio <= 0.0 {
        return;
    }
    let kick = (p.v_rel * 0.35 + 500.0).min(25_000.0);
    let seq = SECUENCIA_ESCOMBRO.fetch_add(1, Ordering::Relaxed);
    let ort = p
        .eje
        .cruz(&Vec3::new(0.0, 0.0, 1.0))
        .normalizar()
        .or_else(|| p.eje.cruz(&Vec3::new(0.0, 1.0, 0.0)).normalizar())
        .unwrap_or(Vec3::new(0.0, 1.0, 0.0));
    let bin = p.eje.cruz(&ort);
    // Anillo con circunferencia suficiente para que ningún par de hermanos nazca solapado.
    let r_anillo =
        ((n as f64) * radio * 1.65 / std::f64::consts::PI).max(p.radio_exclusion + radio * 2.5);

    for k in 0..n {
        let t = (k as f64) / (n as f64) * std::f64::consts::TAU;
        let radial = ort
            .escalar(t.cos())
            .sumar(&bin.escalar(t.sin()))
            .sumar(&p.eje.escalar(0.15))
            .normalizar()
            .unwrap_or(ort);
        let jitter = (((k * 17 + 3) % 10) as f64 / 10.0) * 0.4 + 0.8;
        let v = p.v_cm.sumar(&radial.escalar(kick * jitter));
        let dist = r_anillo + ((k % 3) as f64) * radio * 2.2;
        let offset = radial.escalar(dist);
        let id = format!("frag_{}_{seq}_{k}", p.etiqueta);
        let mut c = Cuerpo::nuevo(&id, "Escombro", masa_frag, radio, p.origen.sumar(&offset), v);
        c.calor = 1.0;
        out.push(c);
    }
}

/// Enfría fragmentos y elimina los que se apagaron (masa sale del sistema).
///
/// `dt` en segundos de simulación. Devuelve cuántos se borraron.
pub fn enfriar_y_purgar(cuerpos: &mut Vec<Cuerpo>, dt: f64) -> usize {
    if !dt.is_finite() || dt <= 0.0 {
        return 0;
    }
    let tau = 80_000.0_f64;
    for c in cuerpos.iter_mut() {
        if c.calor > 0.0 {
            c.calor = (c.calor - dt / tau).max(0.0);
            let factor = (1.0 - 0.35 * (dt / tau).clamp(0.0, 0.5)).clamp(0.5, 1.0);
            c.masa = (c.masa * factor).max(1.0);
            c.radio = radio_desde_masa(c.masa, DENSIDAD_ESCOMBRO);
        }
    }
    let antes = cuerpos.len();
    cuerpos.retain(|c| c.calor == 0.0 || c.calor > 0.04);
    cuerpos.retain(|c| !(c.id.starts_with("frag_") && c.calor <= 0.04));
    antes.saturating_sub(cuerpos.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::integrador::paso_velocity_verlet;

    #[test]
    fn absorcion_por_estrella_desaparece_sin_fragmentacion() {
        let m_sol = 1.989e30;
        let m_tierra = 5.972e24;
        let v_sol = Vec3::new(12.0, -5.0, 1.0);
        let v_tierra = Vec3::new(-4_000.0, 29_780.0, 250.0);
        let mut cuerpos = vec![
            Cuerpo::nuevo("sol", "Sol", m_sol, 6.957e8, Vec3::cero(), v_sol),
            Cuerpo::nuevo(
                "tierra",
                "Tierra",
                m_tierra,
                6.371e6,
                Vec3::new(1.0e8, 0.0, 0.0), // dentro del Sol
                v_tierra,
            ),
        ];
        let p_antes = cuerpos[0].momento().sumar(&cuerpos[1].momento());
        assert_eq!(resolver_colisiones(&mut cuerpos), 1);
        assert_eq!(cuerpos.len(), 1);
        assert_eq!(cuerpos[0].id, "sol");
        assert!((cuerpos[0].masa - (m_sol + m_tierra)).abs() < 1.0);
        let p_despues = cuerpos[0].momento();
        assert!(
            p_antes.distancia(&p_despues) < 1e-6 * p_antes.norma().max(1.0),
            "el momento lineal debe conservarse en la absorción estelar"
        );
        assert!(!cuerpos.iter().any(|c| c.es_escombro()));
        assert_eq!(resolver_colisiones(&mut cuerpos), 0);
    }

    #[test]
    fn colision_contra_gigante_gaseoso_fragmenta_sin_congelar() {
        let mut cuerpos = vec![
            Cuerpo::nuevo("jupiter", "Júpiter", 1.898e27, 6.9911e7, Vec3::cero(), Vec3::cero()),
            Cuerpo::nuevo(
                "mercurio",
                "Mercurio",
                3.285e23,
                2.4397e6,
                Vec3::new(5.0e7, 0.0, 0.0),
                Vec3::new(-2_000.0, 500.0, 0.0),
            ),
        ];
        assert_eq!(resolver_colisiones(&mut cuerpos), 1);
        assert!(cuerpos.iter().any(|c| c.id == "jupiter"));
        assert!(cuerpos.iter().any(|c| c.es_escombro()));
        for a in 0..cuerpos.len() {
            for b in (a + 1)..cuerpos.len() {
                let d = cuerpos[a].posicion.distancia(&cuerpos[b].posicion);
                assert!(
                    d >= cuerpos[a].radio + cuerpos[b].radio,
                    "solape tras impacto contra gigante: {d}"
                );
            }
        }
        assert_eq!(resolver_colisiones(&mut cuerpos), 0);
        for _ in 0..100 {
            paso_velocity_verlet(&mut cuerpos, 20.0);
            assert_eq!(resolver_colisiones(&mut cuerpos), 0);
            enfriar_y_purgar(&mut cuerpos, 20.0);
        }
    }

    #[test]
    fn colision_dos_planetas_no_congela_y_genera_escombros() {
        // Reproduce exactamente las condiciones de `colision_demo.json` (Marte vs Tierra).
        let mut cuerpos = vec![
            Cuerpo::nuevo(
                "marte",
                "Mundo A",
                6.39e23,
                3.3895e6,
                Vec3::new(-2.5e7, 0.0, 0.0),
                Vec3::new(1200.0, 80.0, 0.0),
            ),
            Cuerpo::nuevo(
                "tierra",
                "Mundo B",
                5.972e24,
                6.371e6,
                Vec3::new(2.8e7, 0.0, 0.0),
                Vec3::new(-900.0, -40.0, 0.0),
            ),
        ];
        let dt = 20.0;
        let mut colisiones = 0usize;
        for _ in 0..2000 {
            paso_velocity_verlet(&mut cuerpos, dt);
            let mut sub = 0usize;
            while resolver_colisiones(&mut cuerpos) > 0 {
                sub += 1;
                colisiones += 1;
                assert!(sub <= 4, "bucle de colisión sin salida ({sub})");
            }
            enfriar_y_purgar(&mut cuerpos, dt);
            if colisiones > 0 {
                break;
            }
        }
        assert!(colisiones > 0, "debió ocurrir la colisión entre planetas");
        assert!(cuerpos.len() >= 8 && cuerpos.iter().all(|c| c.es_escombro()));

        // Verifica que los escombros no nacieron solapados ni congelan pasos posteriores.
        for a in 0..cuerpos.len() {
            for b in (a + 1)..cuerpos.len() {
                let d = cuerpos[a].posicion.distancia(&cuerpos[b].posicion);
                assert!(d >= cuerpos[a].radio + cuerpos[b].radio, "escombros solapados: {d}");
            }
        }
        for _ in 0..200 {
            paso_velocity_verlet(&mut cuerpos, dt);
            assert_eq!(resolver_colisiones(&mut cuerpos), 0);
            enfriar_y_purgar(&mut cuerpos, dt);
        }
    }

    #[test]
    fn dos_iguales_se_destrozan() {
        let mut cuerpos = vec![
            Cuerpo::nuevo(
                "a",
                "A",
                1e22,
                1e6,
                Vec3::new(-5e5, 0.0, 0.0),
                Vec3::new(100.0, 0.0, 0.0),
            ),
            Cuerpo::nuevo(
                "b",
                "B",
                1e22,
                1e6,
                Vec3::new(5e5, 0.0, 0.0),
                Vec3::new(-100.0, 0.0, 0.0),
            ),
        ];
        assert_eq!(resolver_colisiones(&mut cuerpos), 1);
        assert!(cuerpos.iter().all(|c| c.id.starts_with("frag_")));
        assert!(cuerpos.len() >= 8);
        assert_eq!(resolver_colisiones(&mut cuerpos), 0);
    }

    #[test]
    fn enfriar_elimina_escombros() {
        let mut c = Cuerpo::nuevo("frag_x_0", "Escombro", 1e10, 100.0, Vec3::cero(), Vec3::cero());
        c.calor = 0.05;
        let mut cuerpos = vec![c];
        enfriar_y_purgar(&mut cuerpos, 200_000.0);
        assert!(cuerpos.is_empty());
    }

    #[test]
    fn escombro_enfriado_contra_planeta_no_regenera_cascada() {
        let mut escombro =
            Cuerpo::nuevo("frag_viejo_0", "Escombro", 5e20, 4e5, Vec3::cero(), Vec3::cero());
        escombro.calor = 0.5;
        let planeta =
            Cuerpo::nuevo("planeta", "Planeta", 1e21, 5e5, Vec3::new(1e5, 0.0, 0.0), Vec3::cero());
        let mut cuerpos = vec![planeta, escombro];
        assert_eq!(resolver_colisiones(&mut cuerpos), 1);
        assert_eq!(cuerpos.len(), 1);
        assert_eq!(cuerpos[0].id, "planeta");
        assert!(!cuerpos.iter().any(|c| c.es_escombro()));
    }

    #[test]
    fn casos_limite_radio_y_coordenadas_no_finitas() {
        assert_eq!(radio_desde_masa(f64::NAN, DENSIDAD_ROCA), 1.0);
        assert_eq!(radio_desde_masa(f64::INFINITY, DENSIDAD_ROCA), 1.0);
        assert_eq!(radio_desde_masa(-10.0, DENSIDAD_ROCA), 1.0);

        let mut cuerpos = vec![
            Cuerpo::nuevo("a", "A", 1e20, 1e5, Vec3::new(f64::NAN, 0.0, 0.0), Vec3::cero()),
            Cuerpo::nuevo("b", "B", 1e20, 1e5, Vec3::cero(), Vec3::cero()),
        ];
        assert_eq!(resolver_colisiones(&mut cuerpos), 0);
        assert_eq!(enfriar_y_purgar(&mut cuerpos, -1.0), 0);
        assert_eq!(enfriar_y_purgar(&mut cuerpos, f64::NAN), 0);
    }

    #[test]
    fn colision_paralelo_equivale_a_secuencial() {
        let base = vec![
            Cuerpo::nuevo(
                "a",
                "A",
                1e22,
                1e6,
                Vec3::new(-5e5, 0.0, 0.0),
                Vec3::new(100.0, 0.0, 0.0),
            ),
            Cuerpo::nuevo(
                "b",
                "B",
                1e22,
                1e6,
                Vec3::new(5e5, 0.0, 0.0),
                Vec3::new(-100.0, 0.0, 0.0),
            ),
            Cuerpo::nuevo("c", "C", 1e21, 5e5, Vec3::new(5e7, 0.0, 0.0), Vec3::cero()),
        ];
        let mut seq = base.clone();
        let mut par = base;
        assert_eq!(resolver_colisiones(&mut seq), 1);
        assert_eq!(resolver_colisiones_paralelo(&mut par), 1);
        assert_eq!(seq.len(), par.len());
        for (x, y) in seq.iter().zip(par.iter()) {
            assert!((x.masa - y.masa).abs() < 1e-6);
            assert!(x.posicion.distancia(&y.posicion) < 1e-6);
            assert!(x.velocidad.distancia(&y.velocidad) < 1e-6);
        }
    }
}
