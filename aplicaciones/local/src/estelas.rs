//! Estelas orbitales continuas en marco baricéntrico `f64`.
//!
//! Las estelas se almacenan respecto al baricentro del núcleo ligado en doble
//! precisión (`Vec3`), nunca relativas a la selección de cámara ni truncadas a
//! `f32`. Al dibujar, cada segmento se recorta y proyecta con la cámara activa
//! (2D o 3D), evitando huecos, saltos al cambiar de vista/selección o
//! desapariciones al hacer zoom extremo.

use crate::camara::{Camara2D, Camara3D};
use crate::escenario::TrayectoriaPeriodica;
use crate::texturas::color_planeta;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke};
use fractal_fisica::prelude::{Cuerpo, Vec3};
use std::collections::{HashMap, HashSet, VecDeque};

/// Almacén de estelas por identificador de cuerpo.
#[derive(Debug, Clone, Default)]
pub struct RegistroEstelas {
    por_cuerpo: HashMap<String, VecDeque<Vec3>>,
}

impl RegistroEstelas {
    /// Crea un registro vacío.
    pub fn nuevo() -> Self {
        Self::default()
    }

    /// Elimina todas las estelas acumuladas.
    pub fn limpiar(&mut self) {
        self.por_cuerpo.clear();
    }

    /// Registra la posición actual de los cuerpos ligados respecto a `baricentro`.
    pub fn registrar_paso(
        &mut self,
        cuerpos: &[Cuerpo],
        baricentro: Vec3,
        escapados: &HashSet<usize>,
        max_puntos: usize,
        alcance_ref: f64,
    ) {
        let activos: HashSet<&str> = cuerpos.iter().map(|c| c.id.as_str()).collect();
        self.por_cuerpo.retain(|id, _| activos.contains(id.as_str()));

        let limite = max_puntos.max(8);
        let umbral_min = (alcance_ref * 1.0e-5).max(1.0);
        for (i, c) in cuerpos.iter().enumerate() {
            if escapados.contains(&i) || c.es_escombro() {
                continue;
            }
            let rel = c.posicion.restar(&baricentro);
            let cola = self.por_cuerpo.entry(c.id.clone()).or_default();
            let agregar = match cola.back() {
                None => true,
                Some(prev) => prev.distancia(&rel) >= umbral_min,
            };
            if agregar {
                cola.push_back(rel);
                while cola.len() > limite {
                    cola.pop_front();
                }
            }
        }
    }

    /// Precarga el período completo de una coreografía periódica en `f64`.
    pub fn precargar_desde_trayectoria(&mut self, cuerpos: &[Cuerpo], tray: &TrayectoriaPeriodica) {
        self.limpiar();
        let n = cuerpos.len().min(3);
        if tray.muestras.is_empty() || n == 0 {
            return;
        }
        let mut cx = 0.0_f64;
        let mut cy = 0.0_f64;
        for m in &tray.muestras {
            for (x, y) in m.xy.iter().take(n) {
                cx += *x;
                cy += *y;
            }
        }
        let denom = (tray.muestras.len() * n) as f64;
        cx /= denom;
        cy /= denom;
        for (i, c) in cuerpos.iter().enumerate().take(n) {
            let cola = self.por_cuerpo.entry(c.id.clone()).or_default();
            for m in &tray.muestras {
                let (x, y) = m.xy[i];
                cola.push_back(Vec3::new(x - cx, y - cy, 0.0));
            }
        }
    }

    /// Devuelve la cola de puntos registrados para `id`.
    #[cfg(test)]
    pub fn puntos_de(&self, id: &str) -> Option<&VecDeque<Vec3>> {
        self.por_cuerpo.get(id)
    }

    /// Dibuja todas las estelas continuas en la vista 2D.
    pub fn dibujar_2d(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        cuerpos: &[Cuerpo],
        cam: &Camara2D,
        marco: MarcoEstela2D,
    ) {
        let centro_rel_bari = marco.vista.restar(&marco.baricentro);
        for (i, c) in cuerpos.iter().enumerate() {
            if c.es_escombro() {
                continue;
            }
            let Some(cola) = self.por_cuerpo.get(&c.id) else {
                continue;
            };
            if cola.is_empty() {
                continue;
            }
            let base = color_planeta(&c.id, i);
            let actual_rel = c.posicion.restar(&marco.baricentro);
            dibujar_cola(
                painter,
                cola,
                Some(actual_rel),
                base,
                marco.opciones.modo_presentacion,
                |a, b| {
                    cam.recortar_y_proyectar_segmento(
                        a.restar(&centro_rel_bari),
                        b.restar(&centro_rel_bari),
                        marco.opciones.alcance_sistema,
                        rect,
                    )
                },
            );
        }
    }

    /// Dibuja todas las estelas continuas en la vista 3D con recorte cercano/lejano.
    pub fn dibujar_3d(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        cuerpos: &[Cuerpo],
        cam: &Camara3D,
        baricentro: Vec3,
        opciones: OpcionesEstela,
    ) {
        for (i, c) in cuerpos.iter().enumerate() {
            if c.es_escombro() {
                continue;
            }
            let Some(cola) = self.por_cuerpo.get(&c.id) else {
                continue;
            };
            if cola.is_empty() {
                continue;
            }
            let base = color_planeta(&c.id, i);
            let actual_rel = c.posicion.restar(&baricentro);
            dibujar_cola(
                painter,
                cola,
                Some(actual_rel),
                base,
                opciones.modo_presentacion,
                |a, b| {
                    cam.recortar_y_proyectar_segmento(
                        a.sumar(&baricentro),
                        b.sumar(&baricentro),
                        rect,
                        opciones.alcance_sistema,
                    )
                },
            );
        }
    }
}

/// Opciones compartidas para el trazado de estelas.
#[derive(Debug, Clone, Copy)]
pub struct OpcionesEstela {
    pub alcance_sistema: f64,
    pub modo_presentacion: bool,
}

/// Marco de referencia para proyectar estelas en 2D sin desfase al seguir un cuerpo.
#[derive(Debug, Clone, Copy)]
pub struct MarcoEstela2D {
    pub baricentro: Vec3,
    pub vista: Vec3,
    pub opciones: OpcionesEstela,
}

fn dibujar_cola<F>(
    painter: &egui::Painter,
    cola: &VecDeque<Vec3>,
    punto_final: Option<Vec3>,
    base: Color32,
    modo_presentacion: bool,
    mut proyectar_seg: F,
) where
    F: FnMut(Vec3, Vec3) -> Option<[Pos2; 2]>,
{
    let n = cola.len();
    let total_segs = n.saturating_sub(1) + usize::from(punto_final.is_some());
    if total_segs == 0 {
        return;
    }
    let grosor = if modo_presentacion { 2.2_f32 } else { 1.6_f32 };
    for k in 0..n.saturating_sub(1) {
        if let Some(seg) = proyectar_seg(cola[k], cola[k + 1]) {
            let t = (k as f32) / (total_segs.max(1) as f32);
            let col = color_segmento(base, t, modo_presentacion);
            painter.line_segment(seg, Stroke::new(grosor, col));
        }
    }
    if let (Some(ultimo), Some(fin)) = (cola.back().copied(), punto_final)
        && ultimo.distancia(&fin) > 1.0e-3
        && let Some(seg) = proyectar_seg(ultimo, fin)
    {
        let col = color_segmento(base, 1.0, modo_presentacion);
        painter.line_segment(seg, Stroke::new(grosor, col));
    }
}

fn color_segmento(base: Color32, t: f32, modo_presentacion: bool) -> Color32 {
    let alpha =
        if modo_presentacion { (28.0 + 210.0 * t * t) as u8 } else { (55.0 + 135.0 * t) as u8 };
    Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), alpha)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fractal_fisica::prelude::{G, MASA_SOL, UA};

    fn cuerpos_prueba() -> Vec<Cuerpo> {
        let v = (G * MASA_SOL / UA).sqrt();
        vec![
            Cuerpo::nuevo("sol", "Sol", MASA_SOL, 6.957e8, Vec3::cero(), Vec3::cero()),
            Cuerpo::nuevo(
                "tierra",
                "Tierra",
                5.972e24,
                6.371e6,
                Vec3::new(UA, 0.0, 0.0),
                Vec3::new(0.0, v, 0.0),
            ),
        ]
    }

    #[test]
    fn estela_continua_sin_huecos_ni_escombros() {
        let mut reg = RegistroEstelas::nuevo();
        let mut cuerpos = cuerpos_prueba();
        let vacio = HashSet::new();
        for paso in 0..40 {
            let ang = (paso as f64) * 0.05;
            cuerpos[1].posicion = Vec3::new(UA * ang.cos(), UA * ang.sin(), 0.0);
            reg.registrar_paso(&cuerpos, Vec3::cero(), &vacio, 200, UA);
        }
        let pts = reg.puntos_de("tierra").expect("estela tierra");
        assert_eq!(pts.len(), 40);
        for w in 0..pts.len() - 1 {
            let d = pts[w].distancia(&pts[w + 1]);
            assert!(d > 0.0 && d < UA * 0.1, "paso inesperado: {d}");
        }

        // Escombros no generan estela.
        cuerpos.push(Cuerpo::nuevo(
            "frag_1",
            "Escombro",
            1e12,
            1e3,
            Vec3::new(UA, 1e8, 0.0),
            Vec3::cero(),
        ));
        reg.registrar_paso(&cuerpos, Vec3::cero(), &vacio, 200, UA);
        assert!(reg.puntos_de("frag_1").is_none());
    }

    #[test]
    fn estela_invariante_al_cambiar_camara_y_zoom_extremo() {
        let mut reg = RegistroEstelas::nuevo();
        let mut cuerpos = cuerpos_prueba();
        let vacio = HashSet::new();
        for paso in 0..30 {
            let ang = (paso as f64) * 0.03;
            cuerpos[1].posicion = Vec3::new(UA * ang.cos(), UA * ang.sin(), 0.0);
            reg.registrar_paso(&cuerpos, Vec3::cero(), &vacio, 500, UA);
        }
        let cola_antes: Vec<Vec3> = reg.puntos_de("tierra").unwrap().iter().copied().collect();

        // Cambios extremos de cámara no alteran los puntos almacenados ni rompen proyección.
        let mut cam3d = Camara3D::nueva(UA);
        let rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(1280.0, 800.0));
        cam3d.yaw = 2.1;
        cam3d.pitch = 0.2;
        cam3d.objetivo_base = cuerpos[1].posicion;
        cam3d.distancia = 8.0e6;
        let visibles_cerca: usize = cola_antes
            .windows(2)
            .filter(|w| cam3d.recortar_y_proyectar_segmento(w[0], w[1], rect, UA).is_some())
            .count();
        assert!(visibles_cerca > 0, "debe seguir dibujando la estela incluso cerca del planeta");

        let cam2d = Camara2D {
            zoom: 1.0e4,
            desplazamiento: [cuerpos[1].posicion.x, cuerpos[1].posicion.y],
        };
        let visibles_2d: usize = cola_antes
            .windows(2)
            .filter(|w| {
                cam2d.recortar_y_proyectar_segmento(w[0], w[1], rect_alcance(), rect).is_some()
            })
            .count();
        assert!(visibles_2d > 0);
        assert_eq!(cola_antes.len(), reg.puntos_de("tierra").unwrap().len());
    }

    #[test]
    fn tramo_final_2d_conecta_con_planeta_cuando_vista_desplazada() {
        let mut reg = RegistroEstelas::nuevo();
        let mut cuerpos = cuerpos_prueba();
        let vacio = HashSet::new();
        reg.registrar_paso(&cuerpos, Vec3::cero(), &vacio, 100, UA);
        // Avanza la Tierra un paso sin registrar nuevo punto aún.
        cuerpos[1].posicion = Vec3::new(UA * 0.999, UA * 0.04, 0.0);

        let baricentro = Vec3::cero();
        let vista = cuerpos[1].posicion; // siguiendo al planeta en 2D
        let centro_rel_bari = vista.restar(&baricentro);
        let cam2d = Camara2D::default();
        let rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(800.0, 600.0));

        let ultimo = *reg.puntos_de("tierra").unwrap().back().unwrap();
        let actual_rel = cuerpos[1].posicion.restar(&baricentro);
        let seg = cam2d
            .recortar_y_proyectar_segmento(
                ultimo.restar(&centro_rel_bari),
                actual_rel.restar(&centro_rel_bari),
                UA * 1.5,
                rect,
            )
            .expect("tramo final visible");
        let pos_planeta = cam2d.proyectar(cuerpos[1].posicion.restar(&vista), UA * 1.5, rect);
        assert!(
            (seg[1] - pos_planeta).length() < 1e-3,
            "el tramo final debe terminar exactamente sobre el planeta"
        );
    }

    fn rect_alcance() -> f64 {
        UA * 1.5
    }
}
