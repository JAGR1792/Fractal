//! Sistema de cámara libre 3D y cámara 2D con precisión `f64` y zoom infinito.
//!
//! Diseñada con origen flotante (se resta la posición del ojo en `f64` antes de
//! proyectar a píxeles `f32`) y planos de recorte dinámicos `[cerca, lejos]`
//! proporcionales a la distancia, evitando parpadeos o desaparición de cuerpos a
//! escalas que van desde metros sobre la superficie hasta distancias interestelares.

use eframe::egui::{Pos2, Rect, Vec2};
use fractal_fisica::prelude::Vec3;
use std::f64::consts::FRAC_PI_2;

/// Distancia mínima de cámara (1 metro): permite acercarse a la superficie.
pub const DISTANCIA_MIN_M: f64 = 1.0;
/// Distancia máxima práctica (sin límite efectivo para sistemas planetarios).
pub const DISTANCIA_MAX_M: f64 = 1.0e22;
/// Campo de visión vertical de la cámara 3D en grados.
pub const FOV_VERTICAL_GRADOS: f64 = 50.0;
/// Límite de pitch para evitar gimbal lock en los polos.
const PITCH_MAX: f64 = 1.54;

/// Presets de cámara 3D (cenital / oblicua / perfil).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresetCamara {
    Cenital,
    Oblicua,
    Perfil,
}

impl PresetCamara {
    /// Etiqueta legible para la UI.
    pub fn etiqueta(self) -> &'static str {
        match self {
            Self::Cenital => "Cenital",
            Self::Oblicua => "Oblicua",
            Self::Perfil => "Perfil",
        }
    }

    /// Ángulos `(yaw, pitch)` en radianes con `+Z` perpendicular al plano orbital XY.
    pub fn angulos(self) -> (f64, f64) {
        match self {
            Self::Cenital => (-FRAC_PI_2, 1.48),
            Self::Oblicua => (-0.95, 0.52),
            Self::Perfil => (-FRAC_PI_2, 0.08),
        }
    }
}

/// Base ortonormal de la cámara 3D en coordenadas del mundo (`f64`).
#[derive(Debug, Clone, Copy)]
pub struct BaseCamara {
    pub ojo: Vec3,
    pub derecha: Vec3,
    pub arriba: Vec3,
    pub adelante: Vec3,
}

/// Cámara orbital y de vuelo libre en 3D con zoom infinito en `f64`.
#[derive(Debug, Clone)]
pub struct Camara3D {
    /// Punto ancla (baricentro o cuerpo seguido).
    pub objetivo_base: Vec3,
    /// Desplazamiento libre introducido por paneo o vuelo WASD/QE (m).
    pub desplazamiento_libre: Vec3,
    pub yaw: f64,
    pub pitch: f64,
    /// Distancia ojo-objetivo en metros (`DISTANCIA_MIN_M..=DISTANCIA_MAX_M`).
    pub distancia: f64,
    /// Distancia de encuadre inicial para calcular el factor de zoom relativo.
    pub distancia_referencia: f64,
    pub fov_vertical_rad: f64,
    pub preset: PresetCamara,
    pub seguir_seleccion: bool,
    pub orbitar_auto: bool,
}

impl Camara3D {
    /// Crea una cámara encuadrando un sistema de radio `alcance_sistema` (m).
    pub fn nueva(alcance_sistema: f64) -> Self {
        let fov = FOV_VERTICAL_GRADOS.to_radians();
        let dist = distancia_encuadre(alcance_sistema, fov);
        let (yaw, pitch) = PresetCamara::Oblicua.angulos();
        Self {
            objetivo_base: Vec3::cero(),
            desplazamiento_libre: Vec3::cero(),
            yaw,
            pitch,
            distancia: dist,
            distancia_referencia: dist,
            fov_vertical_rad: fov,
            preset: PresetCamara::Oblicua,
            seguir_seleccion: false,
            orbitar_auto: false,
        }
    }

    /// Objetivo efectivo en el mundo (ancla + desplazamiento libre).
    pub fn objetivo(&self) -> Vec3 {
        self.objetivo_base.sumar(&self.desplazamiento_libre)
    }

    /// Factor de zoom adimensional respecto al encuadre completo del escenario.
    pub fn zoom_efectivo(&self) -> f64 {
        (self.distancia_referencia / self.distancia.max(DISTANCIA_MIN_M)).max(1e-12)
    }

    /// Planos de recorte dinámicos `(cerca, lejos)` en metros adaptados a la escala actual.
    pub fn planos_recorte(&self, alcance_sistema: f64) -> (f64, f64) {
        let cerca = (self.distancia * 1.0e-4).clamp(1.0e-3, 1.0e9);
        let lejos =
            (self.distancia * 1.0e6).max(alcance_sistema.max(1.0) * 1.0e5).max(cerca * 1.0e6);
        (cerca, lejos)
    }

    /// Profundidad normalizada logarítmica en `[0, 1]` para estabilidad numérica.
    pub fn profundidad_logaritmica(&self, cz: f64, alcance_sistema: f64) -> f64 {
        let (cerca, lejos) = self.planos_recorte(alcance_sistema);
        let num = (1.0 + (cz / cerca).max(0.0)).ln();
        let den = (1.0 + lejos / cerca).ln().max(1e-9);
        (num / den).clamp(0.0, 1.0)
    }

    /// Calcula posición del ojo y ejes ortonormales en mundo (`+Z` arriba).
    pub fn base(&self) -> BaseCamara {
        let obj = self.objetivo();
        let (sp, cp) = self.pitch.sin_cos();
        let (sy, cy) = self.yaw.sin_cos();
        let dir_ojo = Vec3::new(cp * cy, cp * sy, sp);
        let ojo = obj.sumar(&dir_ojo.escalar(self.distancia));
        let adelante = dir_ojo.escalar(-1.0).normalizar().unwrap_or(Vec3::new(0.0, 1.0, 0.0));
        let arriba_mundo = Vec3::new(0.0, 0.0, 1.0);
        let derecha = adelante.cruz(&arriba_mundo).normalizar().unwrap_or(Vec3::new(1.0, 0.0, 0.0));
        let arriba = derecha.cruz(&adelante).normalizar().unwrap_or(arriba_mundo);
        BaseCamara { ojo, derecha, arriba, adelante }
    }

    /// Transforma un punto del mundo a coordenadas de cámara `(cx, cy, cz)` en `f64`.
    pub fn a_espacio_camara(&self, punto: Vec3) -> (f64, f64, f64) {
        let base = self.base();
        let rel = punto.restar(&base.ojo);
        (rel.punto(&base.derecha), rel.punto(&base.arriba), rel.punto(&base.adelante))
    }

    /// Proyecta un punto del mundo a píxeles de pantalla y profundidad `cz`.
    pub fn proyectar_punto(
        &self,
        punto: Vec3,
        rect: Rect,
        alcance_sistema: f64,
    ) -> Option<(Pos2, f64)> {
        let (cx, cy, cz) = self.a_espacio_camara(punto);
        let (cerca, lejos) = self.planos_recorte(alcance_sistema);
        if cz < cerca || cz > lejos || !cx.is_finite() || !cy.is_finite() || !cz.is_finite() {
            return None;
        }
        let p = self.proyectar_desde_camara(cx, cy, cz, rect);
        if p.x.is_finite() && p.y.is_finite() { Some((p, cz)) } else { None }
    }

    /// Recorta un segmento 3D en `f64` contra los planos `[cerca, lejos]` y el viewport, y lo proyecta.
    pub fn recortar_y_proyectar_segmento(
        &self,
        a: Vec3,
        b: Vec3,
        rect: Rect,
        alcance_sistema: f64,
    ) -> Option<[Pos2; 2]> {
        let base = self.base();
        let ra = a.restar(&base.ojo);
        let rb = b.restar(&base.ojo);
        let mut p0 = (ra.punto(&base.derecha), ra.punto(&base.arriba), ra.punto(&base.adelante));
        let mut p1 = (rb.punto(&base.derecha), rb.punto(&base.arriba), rb.punto(&base.adelante));
        let (cerca, lejos) = self.planos_recorte(alcance_sistema);

        if !recortar_plano_z(&mut p0, &mut p1, cerca, true) {
            return None;
        }
        if !recortar_plano_z(&mut p0, &mut p1, lejos, false) {
            return None;
        }
        let s0 = self.proyectar_desde_camara_f64(p0.0, p0.1, p0.2, rect);
        let s1 = self.proyectar_desde_camara_f64(p1.0, p1.1, p1.2, rect);
        recortar_segmento_2d(s0, s1, rect.expand(48.0))
    }

    fn proyectar_desde_camara(&self, cx: f64, cy: f64, cz: f64, rect: Rect) -> Pos2 {
        let (sx, sy) = self.proyectar_desde_camara_f64(cx, cy, cz, rect);
        Pos2::new(sx as f32, sy as f32)
    }

    fn proyectar_desde_camara_f64(&self, cx: f64, cy: f64, cz: f64, rect: Rect) -> (f64, f64) {
        let h = (rect.height() as f64).max(1.0);
        let focal = (0.5 * h) / (0.5 * self.fov_vertical_rad).tan();
        let x_px = rect.center().x as f64 + (cx / cz) * focal;
        let y_px = rect.center().y as f64 - (cy / cz) * focal;
        (x_px, y_px)
    }

    /// Orbita libremente alrededor del objetivo actual.
    pub fn orbitar(&mut self, dyaw: f64, dpitch: f64) {
        self.yaw += dyaw;
        self.pitch = (self.pitch + dpitch).clamp(-PITCH_MAX, PITCH_MAX);
    }

    /// Paneo en el plano de la cámara proporcional a la distancia actual.
    pub fn panear_pantalla(&mut self, delta_px: Vec2, rect: Rect) {
        let h = (rect.height() as f64).max(1.0);
        let altura_mundo = 2.0 * self.distancia * (0.5 * self.fov_vertical_rad).tan();
        let metros_por_px = altura_mundo / h;
        let base = self.base();
        let paso = base
            .derecha
            .escalar(-(delta_px.x as f64) * metros_por_px)
            .sumar(&base.arriba.escalar((delta_px.y as f64) * metros_por_px));
        self.desplazamiento_libre = self.desplazamiento_libre.sumar(&paso);
    }

    /// Desplazamiento libre (vuelo WASD/QE) en el marco de la cámara.
    pub fn desplazar_libre(
        &mut self,
        adelante: f64,
        derecha: f64,
        arriba: f64,
        dt_s: f64,
        factor_vel: f64,
    ) {
        if adelante == 0.0 && derecha == 0.0 && arriba == 0.0 {
            return;
        }
        let base = self.base();
        let rapidez = self.distancia.max(DISTANCIA_MIN_M) * 0.85 * factor_vel * dt_s.max(0.0);
        let delta = base
            .adelante
            .escalar(adelante * rapidez)
            .sumar(&base.derecha.escalar(derecha * rapidez))
            .sumar(&base.arriba.escalar(arriba * rapidez));
        self.desplazamiento_libre = self.desplazamiento_libre.sumar(&delta);
    }

    /// Acerca (>1) o aleja (<1) la cámara de forma continua sin tope práctico.
    pub fn aplicar_zoom(&mut self, factor: f64) {
        if factor.is_finite() && factor > 0.0 {
            self.distancia = (self.distancia / factor).clamp(DISTANCIA_MIN_M, DISTANCIA_MAX_M);
        }
    }

    /// Coloca la cámara justo sobre la superficie del cuerpo para vista en primera persona.
    pub fn acercar_a_superficie(&mut self, radio_fisico_m: f64) {
        self.desplazamiento_libre = Vec3::cero();
        self.distancia = (radio_fisico_m.max(100.0) * 1.18).clamp(DISTANCIA_MIN_M, DISTANCIA_MAX_M);
    }

    /// Aplica un preset de orientación.
    pub fn aplicar_preset(&mut self, preset: PresetCamara) {
        self.preset = preset;
        let (yaw, pitch) = preset.angulos();
        self.yaw = yaw;
        self.pitch = pitch;
    }

    /// Restaura posición, encuadre y preset por defecto.
    pub fn reset(&mut self, alcance_sistema: f64) {
        let dist = distancia_encuadre(alcance_sistema, self.fov_vertical_rad);
        self.distancia = dist;
        self.distancia_referencia = dist;
        self.desplazamiento_libre = Vec3::cero();
        self.seguir_seleccion = false;
        self.aplicar_preset(self.preset);
    }
}

/// Cámara ortográfica 2D en `f64` para el plano orbital XY.
#[derive(Debug, Clone)]
pub struct Camara2D {
    /// Desplazamiento en metros respecto al centro de vista.
    pub desplazamiento: [f64; 2],
    /// Factor de zoom ortográfico (`1e-5..=1e12`).
    pub zoom: f64,
}

impl Default for Camara2D {
    fn default() -> Self {
        Self { desplazamiento: [0.0, 0.0], zoom: 1.0 }
    }
}

impl Camara2D {
    /// Escala píxeles/metro en función del alcance del sistema y del viewport.
    pub fn escala_px_por_m(&self, alcance_sistema: f64, rect: Rect) -> f64 {
        let mitad = alcance_sistema.max(1.0);
        let sx = (rect.width() as f64) * 0.45 / mitad;
        let sy = (rect.height() as f64) * 0.45 / mitad;
        sx.min(sy).max(1e-30) * self.zoom
    }

    /// Proyecta un vector relativo al centro de vista (en metros `f64`) a píxeles `f64`.
    pub fn proyectar_f64(&self, rel: Vec3, alcance_sistema: f64, rect: Rect) -> (f64, f64) {
        let s = self.escala_px_por_m(alcance_sistema, rect);
        let x = rect.center().x as f64 + (rel.x - self.desplazamiento[0]) * s;
        let y = rect.center().y as f64 - (rel.y - self.desplazamiento[1]) * s;
        (x, y)
    }

    /// Proyecta a `Pos2`.
    pub fn proyectar(&self, rel: Vec3, alcance_sistema: f64, rect: Rect) -> Pos2 {
        let (x, y) = self.proyectar_f64(rel, alcance_sistema, rect);
        Pos2::new(x as f32, y as f32)
    }

    /// Recorta un segmento 2D en `f64` contra el rectángulo visible y lo convierte a `Pos2`.
    pub fn recortar_y_proyectar_segmento(
        &self,
        a_rel: Vec3,
        b_rel: Vec3,
        alcance_sistema: f64,
        rect: Rect,
    ) -> Option<[Pos2; 2]> {
        let a = self.proyectar_f64(a_rel, alcance_sistema, rect);
        let b = self.proyectar_f64(b_rel, alcance_sistema, rect);
        recortar_segmento_2d(a, b, rect.expand(48.0))
    }

    /// Hace zoom manteniendo invariante el punto del mundo bajo `cursor`.
    pub fn aplicar_zoom_hacia_cursor(
        &mut self,
        factor: f64,
        cursor: Pos2,
        alcance_sistema: f64,
        rect: Rect,
    ) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        let s_antes = self.escala_px_por_m(alcance_sistema, rect);
        let mx = self.desplazamiento[0] + (cursor.x as f64 - rect.center().x as f64) / s_antes;
        let my = self.desplazamiento[1] - (cursor.y as f64 - rect.center().y as f64) / s_antes;

        self.zoom = (self.zoom * factor).clamp(1.0e-5, 1.0e12);
        let s_despues = self.escala_px_por_m(alcance_sistema, rect);
        self.desplazamiento[0] = mx - (cursor.x as f64 - rect.center().x as f64) / s_despues;
        self.desplazamiento[1] = my + (cursor.y as f64 - rect.center().y as f64) / s_despues;
    }

    /// Paneo en píxeles convertido a metros `f64`.
    pub fn panear_pantalla(&mut self, delta_px: Vec2, alcance_sistema: f64, rect: Rect) {
        let s = self.escala_px_por_m(alcance_sistema, rect);
        self.desplazamiento[0] -= (delta_px.x as f64) / s;
        self.desplazamiento[1] += (delta_px.y as f64) / s;
    }

    /// Restaura zoom y desplazamiento.
    pub fn reset(&mut self) {
        self.desplazamiento = [0.0, 0.0];
        self.zoom = 1.0;
    }
}

fn distancia_encuadre(alcance_sistema: f64, fov_rad: f64) -> f64 {
    let ext = alcance_sistema.max(1.0) * 1.15;
    (ext / (0.5 * fov_rad).tan()).clamp(DISTANCIA_MIN_M, DISTANCIA_MAX_M)
}

fn recortar_plano_z(
    p0: &mut (f64, f64, f64),
    p1: &mut (f64, f64, f64),
    plano: f64,
    mantener_mayor: bool,
) -> bool {
    let d0 = if mantener_mayor { p0.2 - plano } else { plano - p0.2 };
    let d1 = if mantener_mayor { p1.2 - plano } else { plano - p1.2 };
    if d0 < 0.0 && d1 < 0.0 {
        return false;
    }
    if d0 >= 0.0 && d1 >= 0.0 {
        return true;
    }
    let t = d0 / (d0 - d1);
    let ix = p0.0 + (p1.0 - p0.0) * t;
    let iy = p0.1 + (p1.1 - p0.1) * t;
    if d0 < 0.0 {
        *p0 = (ix, iy, plano);
    } else {
        *p1 = (ix, iy, plano);
    }
    true
}

/// Recorte Liang-Barsky en `f64` para evitar desbordes de coordenadas al proyectar a `f32`.
pub fn recortar_segmento_2d(a: (f64, f64), b: (f64, f64), rect: Rect) -> Option<[Pos2; 2]> {
    if !a.0.is_finite() || !a.1.is_finite() || !b.0.is_finite() || !b.1.is_finite() {
        return None;
    }
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let mut t0 = 0.0_f64;
    let mut t1 = 1.0_f64;
    let pruebas = [
        (-dx, a.0 - rect.left() as f64),
        (dx, rect.right() as f64 - a.0),
        (-dy, a.1 - rect.top() as f64),
        (dy, rect.bottom() as f64 - a.1),
    ];
    for (p, q) in pruebas {
        if p.abs() < 1e-18 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return None;
                }
                if r > t0 {
                    t0 = r;
                }
            } else {
                if r < t0 {
                    return None;
                }
                if r < t1 {
                    t1 = r;
                }
            }
        }
    }
    Some([
        Pos2::new((a.0 + t0 * dx) as f32, (a.1 + t0 * dy) as f32),
        Pos2::new((a.0 + t1 * dx) as f32, (a.1 + t1 * dy) as f32),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_infinito_mantiene_precision_desde_superficie_hasta_escala_cosmica() {
        let alcance = 4.5e12;
        let mut cam = Camara3D::nueva(alcance);
        let rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(1280.0, 800.0));

        // Alejar hasta 1e17 m.
        for _ in 0..80 {
            cam.aplicar_zoom(0.5);
        }
        assert!(cam.distancia > 1.0e15);
        assert!(cam.proyectar_punto(Vec3::cero(), rect, alcance).is_some());

        // Acercar hasta superficie terrestre (6.371e6 m) y hasta 10 m.
        cam.acercar_a_superficie(6.371e6);
        let tierra = Vec3::new(1.496e11, 0.0, 0.0);
        let marte = Vec3::new(2.279e11, 0.0, 0.0);
        let sol = Vec3::cero();
        cam.objetivo_base = tierra;
        // Mirar desde cerca de la Tierra hacia el Sol / Marte en primera persona.
        cam.yaw = 0.0;
        cam.pitch = 0.0;
        let (cerca, lejos) = cam.planos_recorte(alcance);
        assert!(cerca < 1000.0 && lejos > 1.0e13);
        assert!(cam.proyectar_punto(sol, rect, alcance).is_some());
        assert!(cam.proyectar_punto(tierra, rect, alcance).is_some());
        // Si miramos hacia +X (Marte), también se proyecta con precisión sin NaN.
        cam.yaw = std::f64::consts::PI;
        assert!(cam.proyectar_punto(marte, rect, alcance).is_some());

        // Zoom extremo a 5 metros del objetivo.
        cam.distancia = 5.0;
        let (p_obj, _) = cam.proyectar_punto(tierra, rect, alcance).expect("objetivo visible");
        assert!((p_obj.x - rect.center().x).abs() < 1e-3);
        assert!((p_obj.y - rect.center().y).abs() < 1e-3);
    }

    #[test]
    fn recorte_3d_maneja_segmentos_cruzando_plano_cercano() {
        let mut cam = Camara3D::nueva(1.0e9);
        cam.objetivo_base = Vec3::cero();
        cam.yaw = 0.0;
        cam.pitch = 0.0;
        cam.distancia = 100.0;
        let rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(800.0, 600.0));
        // Un punto detrás del ojo (x = +200) y otro delante (x = -50).
        let seg = cam.recortar_y_proyectar_segmento(
            Vec3::new(200.0, 0.0, 0.0),
            Vec3::new(-50.0, 10.0, 0.0),
            rect,
            1.0e9,
        );
        assert!(seg.is_some());
        let [a, b] = seg.unwrap();
        assert!(a.x.is_finite() && b.x.is_finite());
    }

    #[test]
    fn camara_2d_zoom_cursor_y_recorte_extremo() {
        let mut cam2d = Camara2D::default();
        let rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(1000.0, 800.0));
        let alcance = 1.0e12;
        let punto = Vec3::new(1.496e11, 0.5e11, 0.0);
        let p_antes = cam2d.proyectar(punto, alcance, rect);
        cam2d.aplicar_zoom_hacia_cursor(1.5, p_antes, alcance, rect);
        let p_paso = cam2d.proyectar(punto, alcance, rect);
        assert!((p_antes.x - p_paso.x).abs() < 1e-3);
        assert!((p_antes.y - p_paso.y).abs() < 1e-3);

        cam2d.aplicar_zoom_hacia_cursor(10_000.0, p_antes, alcance, rect);
        let p_despues = cam2d.proyectar(punto, alcance, rect);
        assert!((p_antes.x - p_despues.x).abs() < 1.0);
        assert!((p_antes.y - p_despues.y).abs() < 1.0);

        // Segmento gigantesco a zoom 1e8 pasando por el centro visible sigue recortándose en f64.
        cam2d.zoom = 1.0e8;
        let cy = cam2d.desplazamiento[1];
        let seg = cam2d.recortar_y_proyectar_segmento(
            Vec3::new(-1.0e12, cy, 0.0),
            Vec3::new(2.0e12, cy, 0.0),
            alcance,
            rect,
        );
        assert!(seg.is_some());
        let [s0, s1] = seg.unwrap();
        assert!(s0.x.is_finite() && s1.x.is_finite());
    }

    #[test]
    fn vuelo_libre_y_paneo_mueven_objetivo() {
        let mut cam = Camara3D::nueva(1.0e9);
        let rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(1000.0, 600.0));
        cam.panear_pantalla(Vec2::new(100.0, -50.0), rect);
        assert!(cam.desplazamiento_libre.norma() > 0.0);
        let antes = cam.desplazamiento_libre;
        cam.desplazar_libre(1.0, 0.0, 0.0, 0.1, 1.0);
        assert!(cam.desplazamiento_libre.restar(&antes).norma() > 0.0);
    }
}
