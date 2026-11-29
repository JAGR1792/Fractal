//! Modos de vista (2D, 3D y Dividida), disposición y renderizado desacoplado.
//!
//! - `Solo2D`: recupera el diseño 2D previo a `94c43a3` (fondo limpio, malla
//!   XY suavemente deformada hacia las masas, proyección ortográfica `f64`).
//! - `Solo3D`: vista 3D libre con cielo esférico, pozo gravitatorio Φ, esferas
//!   rotatorias con inclinación axial y anillos de Saturno.
//! - `Dividida`: vista 3D principal con recuadro 2D en la esquina inferior derecha.

use crate::camara::{Camara2D, Camara3D};
use crate::escenario::geometria_robusta;
use crate::estelas::{MarcoEstela2D, OpcionesEstela, RegistroEstelas};
use crate::fondo;
use crate::mision::{self, EstadoMision};
use crate::planetas::{
    angulo_rotacion_rad, base_axial_planeta, id_canonico, propiedades_cuerpo,
    radio_pantalla_planeta, rango_radios_reales,
};
use crate::texturas::{CatalogoTexturas, ParametrosEsfera, color_planeta, tam_lod_esfera};
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};
use fractal_fisica::prelude::{Cuerpo, Vec3};
use std::collections::HashSet;
use std::f64::consts::TAU;

/// Modos de presentación disponibles en el panel central.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModoVista {
    Solo2D,
    Solo3D,
    Dividida,
}

/// Panel receptor de eventos de ratón dentro del viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DestinoEntrada {
    Panel2D,
    Panel3D,
}

/// Rectángulos asignados a cada vista para un frame dado.
#[derive(Debug, Clone, Copy)]
pub struct LayoutVistas {
    pub rect_3d: Option<Rect>,
    pub rect_2d: Option<Rect>,
    pub es_recuadro_2d: bool,
}

/// Parámetros agrupados para dibujar las vistas sin exceder límites de argumentos.
pub struct ContextoRender<'a> {
    pub cuerpos: &'a [Cuerpo],
    pub estelas: &'a RegistroEstelas,
    pub camara_3d: &'a Camara3D,
    pub camara_2d: &'a Camara2D,
    pub texturas: &'a mut CatalogoTexturas,
    pub mision: &'a EstadoMision,
    pub seleccionado: Option<usize>,
    pub alcance_sistema: f64,
    pub mostrar_malla: bool,
    pub modo_presentacion: bool,
    pub reloj_rotacion: f64,
}

/// Calcula la geometría de los subpaneles 2D y 3D según el modo elegido.
pub fn calcular_layout(rect_central: Rect, modo: ModoVista) -> LayoutVistas {
    match modo {
        ModoVista::Solo2D => {
            LayoutVistas { rect_3d: None, rect_2d: Some(rect_central), es_recuadro_2d: false }
        }
        ModoVista::Solo3D => {
            LayoutVistas { rect_3d: Some(rect_central), rect_2d: None, es_recuadro_2d: false }
        }
        ModoVista::Dividida => {
            let margen = 12.0;
            let ancho =
                (rect_central.width() * 0.28).clamp(200.0, 380.0).min(rect_central.width() * 0.45);
            let alto = (rect_central.height() * 0.32)
                .clamp(160.0, 280.0)
                .min(rect_central.height() * 0.45);
            let max = Pos2::new(rect_central.right() - margen, rect_central.bottom() - margen);
            let min = Pos2::new(max.x - ancho, max.y - alto);
            LayoutVistas {
                rect_3d: Some(rect_central),
                rect_2d: Some(Rect::from_min_max(min, max)),
                es_recuadro_2d: true,
            }
        }
    }
}

/// Determina qué vista recibe los eventos de ratón bajo `pos`.
pub fn objetivo_puntero(layout: &LayoutVistas, pos: Pos2) -> DestinoEntrada {
    if let Some(r2) = layout.rect_2d
        && r2.contains(pos)
    {
        return DestinoEntrada::Panel2D;
    }
    if layout.rect_3d.is_some() { DestinoEntrada::Panel3D } else { DestinoEntrada::Panel2D }
}

/// Calcula el centro de referencia (baricentro ligado o cuerpo seguido).
pub fn centro_seguimiento(cuerpos: &[Cuerpo], seguir: bool, seleccionado: Option<usize>) -> Vec3 {
    if seguir
        && let Some(i) = seleccionado
        && let Some(c) = cuerpos.get(i)
        && !c.es_escombro()
    {
        return c.posicion;
    }
    geometria_robusta(cuerpos).0
}

/// Deformación XY de un nodo de la malla 2D restaurada (estilo previo a `94c43a3`).
pub fn deformar_nodo_malla_2d(
    x: f64,
    y: f64,
    cuerpos: &[Cuerpo],
    centro: Vec3,
    alcance: f64,
) -> Vec3 {
    let soft = (alcance * 0.12).max(1.0);
    let amp = alcance * 0.32;
    let max_disp = alcance * 0.28;
    let m_max = cuerpos.iter().map(|c| c.masa).fold(0.0_f64, f64::max).max(1.0);
    let mut dx = 0.0_f64;
    let mut dy = 0.0_f64;
    for c in cuerpos {
        if c.es_escombro() {
            continue;
        }
        let peso = (c.masa / m_max).powf(0.35).max(0.12);
        let rx = (c.posicion.x - centro.x) - x;
        let ry = (c.posicion.y - centro.y) - y;
        let r2 = rx * rx + ry * ry + soft * soft;
        let w = peso * amp * (alcance * alcance) / r2;
        let inv = w / r2.sqrt();
        dx += rx * inv;
        dy += ry * inv;
    }
    let mag = (dx * dx + dy * dy).sqrt();
    if mag > max_disp && mag > 0.0 {
        dx *= max_disp / mag;
        dy *= max_disp / mag;
    }
    Vec3::new(x + dx, y + dy, 0.0)
}

/// Renderiza la vista completa según `layout`.
pub fn dibujar_layout(
    ctx: &egui::Context,
    painter: &egui::Painter,
    layout: &LayoutVistas,
    render: &mut ContextoRender<'_>,
) {
    if let Some(rect_3d) = layout.rect_3d {
        dibujar_vista_3d(ctx, &painter.with_clip_rect(rect_3d), rect_3d, render);
    }
    if let Some(rect_2d) = layout.rect_2d {
        dibujar_vista_2d(
            ctx,
            &painter.with_clip_rect(rect_2d),
            rect_2d,
            layout.es_recuadro_2d,
            render,
        );
    }
}

fn dibujar_vista_2d(
    ctx: &egui::Context,
    painter: &egui::Painter,
    rect: Rect,
    es_recuadro: bool,
    r: &mut ContextoRender<'_>,
) {
    fondo::dibujar_2d(painter, rect);

    let (baricentro, _, escapados_vec) = geometria_robusta(r.cuerpos);
    let escapados: HashSet<usize> = escapados_vec.into_iter().collect();
    // El recuadro 2D en vista dividida conserva siempre el panorama orbital baricéntrico.
    let vista = if es_recuadro {
        baricentro
    } else {
        centro_seguimiento(r.cuerpos, r.camara_3d.seguir_seleccion, r.seleccionado)
    };

    if r.mostrar_malla {
        dibujar_malla_2d(painter, rect, r.cuerpos, vista, r.camara_2d, r.alcance_sistema);
    }

    r.estelas.dibujar_2d(
        painter,
        rect,
        r.cuerpos,
        r.camara_2d,
        MarcoEstela2D {
            baricentro,
            vista,
            opciones: OpcionesEstela {
                alcance_sistema: r.alcance_sistema,
                modo_presentacion: r.modo_presentacion,
            },
        },
    );

    let rango = rango_radios_reales(r.cuerpos.iter().map(|c| (c.id.clone(), c.radio)));
    let min_lado = rect.width().min(rect.height());
    let grande = r.cuerpos.len() >= 6;
    let base_cenital = crate::camara::BaseCamara {
        ojo: Vec3::new(0.0, 0.0, 1.0),
        derecha: Vec3::new(1.0, 0.0, 0.0),
        arriba: Vec3::new(0.0, 1.0, 0.0),
        adelante: Vec3::new(0.0, 0.0, -1.0),
    };
    let pos_sol = posicion_estrella(r.cuerpos);

    for (i, c) in r.cuerpos.iter().enumerate() {
        if escapados.contains(&i) && !c.es_escombro() {
            continue;
        }
        let rel = c.posicion.restar(&vista);
        let centro = r.camara_2d.proyectar(rel, r.alcance_sistema, rect);
        if !rect.expand(40.0).contains(centro) {
            continue;
        }
        let props = propiedades_cuerpo(&c.id, c.radio);
        let radio_px = if c.es_escombro() {
            2.6 + 3.0 * (c.calor.clamp(0.0, 1.0) as f32)
        } else {
            radio_pantalla_planeta(props.radio_real_m, rango, r.camara_2d.zoom, min_lado, grande)
        };
        if c.es_escombro() {
            dibujar_escombro(painter, centro, radio_px, c.calor);
            continue;
        }
        let ang = angulo_rotacion_rad(props.periodo_rotacion_s, r.reloj_rotacion);
        let dir_sol = direccion_hacia_sol(c.posicion, pos_sol);
        let tex = r.texturas.obtener_esfera_rotada(
            ctx,
            &format!("2d-{i}-{}", c.id),
            &c.id,
            i,
            &ParametrosEsfera {
                tam_px: tam_lod_esfera(radio_px),
                base_camara: base_cenital,
                ejes_planeta: base_axial_planeta(props.inclinacion_eje_grados, ang),
                dir_sol_mundo: dir_sol,
                es_emissive: es_estrella_visual(&c.id, c.masa),
                angulo_rad: ang,
            },
        );
        dibujar_disco_cuerpo(painter, tex.id(), centro, radio_px, r.seleccionado == Some(i));
        if !es_recuadro || radio_px >= 6.0 || r.seleccionado == Some(i) {
            painter.text(
                centro + Vec2::new(0.0, radio_px + 7.0),
                egui::Align2::CENTER_TOP,
                &c.nombre,
                egui::FontId::proportional(if es_recuadro { 10.0 } else { 12.0 }),
                Color32::from_gray(205),
            );
        }
    }

    if es_recuadro {
        painter.rect_stroke(
            rect,
            4.0,
            Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(120, 165, 220, 160)),
            egui::StrokeKind::Inside,
        );
        painter.text(
            rect.left_top() + Vec2::new(8.0, 6.0),
            egui::Align2::LEFT_TOP,
            "Vista 2D · Órbitas",
            egui::FontId::proportional(11.0),
            Color32::from_rgba_unmultiplied(210, 225, 245, 210),
        );
    } else {
        dibujar_pie_modo(painter, rect, "2D", r);
    }
}

fn dibujar_vista_3d(
    ctx: &egui::Context,
    painter: &egui::Painter,
    rect: Rect,
    r: &mut ContextoRender<'_>,
) {
    let base_cam = r.camara_3d.base();
    fondo::dibujar_3d(painter, rect, &base_cam, r.camara_3d.fov_vertical_rad);

    let (baricentro, _, escapados_vec) = geometria_robusta(r.cuerpos);
    let escapados: HashSet<usize> = escapados_vec.into_iter().collect();

    if r.mostrar_malla {
        dibujar_pozo_3d(painter, rect, r.cuerpos, r.camara_3d, baricentro, r.alcance_sistema);
    }

    r.estelas.dibujar_3d(
        painter,
        rect,
        r.cuerpos,
        r.camara_3d,
        baricentro,
        OpcionesEstela {
            alcance_sistema: r.alcance_sistema,
            modo_presentacion: r.modo_presentacion,
        },
    );

    let mut ordenados: Vec<(usize, Pos2, f64)> = r
        .cuerpos
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            let (p, cz) = r.camara_3d.proyectar_punto(c.posicion, rect, r.alcance_sistema)?;
            let z_log = r.camara_3d.profundidad_logaritmica(cz, r.alcance_sistema);
            Some((i, p, z_log))
        })
        .collect();
    ordenados.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));

    let rango = rango_radios_reales(r.cuerpos.iter().map(|c| (c.id.clone(), c.radio)));
    let min_lado = rect.width().min(rect.height());
    let grande = r.cuerpos.len() >= 6;
    let zoom_3d = r.camara_3d.zoom_efectivo();
    let pos_sol = posicion_estrella(r.cuerpos);

    for (i, centro, _cz) in ordenados {
        let c = &r.cuerpos[i];
        if escapados.contains(&i) && !c.es_escombro() {
            dibujar_marcador_escape(painter, rect, centro, c, i);
            continue;
        }
        let props = propiedades_cuerpo(&c.id, c.radio);
        let radio_px = if c.es_escombro() {
            3.0 + 3.5 * (c.calor.clamp(0.0, 1.0) as f32)
        } else {
            radio_pantalla_planeta(props.radio_real_m, rango, zoom_3d, min_lado, grande)
        };
        if c.es_escombro() {
            dibujar_escombro(painter, centro, radio_px, c.calor);
            continue;
        }
        if !rect.expand(radio_px * 2.5 + 32.0).contains(centro) {
            continue;
        }

        let ang = angulo_rotacion_rad(props.periodo_rotacion_s, r.reloj_rotacion);
        let ejes = base_axial_planeta(props.inclinacion_eje_grados, ang);
        let dir_sol = direccion_hacia_sol(c.posicion, pos_sol);
        let es_sol = es_estrella_visual(&c.id, c.masa);

        if props.tiene_anillos && radio_px >= 4.0 {
            dibujar_anillos(painter, centro, radio_px, &ejes, &base_cam, true);
        }
        if es_sol {
            painter.circle_filled(
                centro,
                radio_px * 1.45,
                Color32::from_rgba_unmultiplied(255, 200, 90, 36),
            );
        }
        let tex = r.texturas.obtener_esfera_rotada(
            ctx,
            &format!("3d-{i}-{}", c.id),
            &c.id,
            i,
            &ParametrosEsfera {
                tam_px: tam_lod_esfera(radio_px),
                base_camara: base_cam,
                ejes_planeta: ejes,
                dir_sol_mundo: dir_sol,
                es_emissive: es_sol,
                angulo_rad: ang,
            },
        );
        dibujar_disco_cuerpo(painter, tex.id(), centro, radio_px, r.seleccionado == Some(i));
        if props.tiene_anillos && radio_px >= 4.0 {
            dibujar_anillos(painter, centro, radio_px, &ejes, &base_cam, false);
        }
        if r.seleccionado == Some(i) || radio_px >= 24.0 {
            dibujar_eje_rotacion(painter, centro, radio_px, ejes[2], &base_cam);
        }
        painter.text(
            centro + Vec2::new(0.0, radio_px + 9.0),
            egui::Align2::CENTER_TOP,
            &c.nombre,
            egui::FontId::proportional(12.0),
            Color32::from_gray(205),
        );
    }

    if let Some(track_rect) = mision::rect_ground_track(rect, r.mision.mostrar_ground_track) {
        mision::fondo_track(painter, track_rect);
        mision::dibujar_ground_track(painter, track_rect.shrink(14.0), &r.mision.track);
    }
    dibujar_pie_modo(painter, rect, "3D · Cámara libre", r);
}

fn dibujar_malla_2d(
    painter: &egui::Painter,
    rect: Rect,
    cuerpos: &[Cuerpo],
    centro: Vec3,
    cam: &Camara2D,
    alcance_sistema: f64,
) {
    let n = 28;
    let alcance = alcance_sistema * 1.45;
    let stroke = Stroke::new(1.15_f32, Color32::from_rgba_unmultiplied(90, 140, 195, 115));
    let mut nodos = vec![Vec3::cero(); (n + 1) * (n + 1)];
    for iy in 0..=n {
        let y = -alcance + (2.0 * alcance) * (iy as f64) / (n as f64);
        for ix in 0..=n {
            let x = -alcance + (2.0 * alcance) * (ix as f64) / (n as f64);
            nodos[iy * (n + 1) + ix] = deformar_nodo_malla_2d(x, y, cuerpos, centro, alcance);
        }
    }
    for iy in 0..=n {
        for ix in 0..n {
            let a = nodos[iy * (n + 1) + ix];
            let b = nodos[iy * (n + 1) + ix + 1];
            if let Some(seg) = cam.recortar_y_proyectar_segmento(a, b, alcance_sistema, rect) {
                painter.line_segment(seg, stroke);
            }
        }
    }
    for ix in 0..=n {
        for iy in 0..n {
            let a = nodos[iy * (n + 1) + ix];
            let b = nodos[(iy + 1) * (n + 1) + ix];
            if let Some(seg) = cam.recortar_y_proyectar_segmento(a, b, alcance_sistema, rect) {
                painter.line_segment(seg, stroke);
            }
        }
    }
}

fn dibujar_pozo_3d(
    painter: &egui::Painter,
    rect: Rect,
    cuerpos: &[Cuerpo],
    cam: &Camara3D,
    baricentro: Vec3,
    alcance_sistema: f64,
) {
    let n = 28usize;
    let alcance = alcance_sistema * 1.25;
    let soft = (alcance * 0.08).max(1.0);
    let m_tot: f64 = cuerpos.iter().filter(|c| !c.es_escombro()).map(|c| c.masa).sum();
    if m_tot <= 0.0 {
        return;
    }
    let escala_phi = m_tot / (alcance * 0.35).max(soft);

    let mut nodos = vec![(Vec3::cero(), 0.0_f64); (n + 1) * (n + 1)];
    for iy in 0..=n {
        let y = -alcance + (2.0 * alcance) * (iy as f64) / (n as f64);
        for ix in 0..=n {
            let x = -alcance + (2.0 * alcance) * (ix as f64) / (n as f64);
            let mut phi = 0.0;
            for c in cuerpos {
                if c.es_escombro() {
                    continue;
                }
                let rx = (c.posicion.x - baricentro.x) - x;
                let ry = (c.posicion.y - baricentro.y) - y;
                phi -= c.masa / (rx * rx + ry * ry + soft * soft).sqrt();
            }
            let prof = (-phi / escala_phi).clamp(0.0, 1.35);
            let p_mundo = baricentro.sumar(&Vec3::new(x, y, -prof * alcance * 0.45));
            nodos[iy * (n + 1) + ix] = (p_mundo, prof);
        }
    }

    let color_prof = |p: f64| -> Color32 {
        let t = (p / 1.2).clamp(0.0, 1.0) as f32;
        Color32::from_rgba_unmultiplied(
            (70.0 + 160.0 * t) as u8,
            (130.0 + 40.0 * (1.0 - t)) as u8,
            (200.0 * (1.0 - 0.55 * t)) as u8,
            (75.0 + 90.0 * t) as u8,
        )
    };

    for iy in 0..=n {
        for ix in 0..n {
            let (a, pa) = nodos[iy * (n + 1) + ix];
            let (b, pb) = nodos[iy * (n + 1) + ix + 1];
            if let Some(seg) = cam.recortar_y_proyectar_segmento(a, b, rect, alcance_sistema) {
                painter.line_segment(seg, Stroke::new(1.1_f32, color_prof(0.5 * (pa + pb))));
            }
        }
    }
    for ix in 0..=n {
        for iy in 0..n {
            let (a, pa) = nodos[iy * (n + 1) + ix];
            let (b, pb) = nodos[(iy + 1) * (n + 1) + ix];
            if let Some(seg) = cam.recortar_y_proyectar_segmento(a, b, rect, alcance_sistema) {
                painter.line_segment(seg, Stroke::new(1.1_f32, color_prof(0.5 * (pa + pb))));
            }
        }
    }
}

fn dibujar_disco_cuerpo(
    painter: &egui::Painter,
    tex_id: egui::TextureId,
    centro: Pos2,
    radio_px: f32,
    seleccionado: bool,
) {
    let img_rect = Rect::from_center_size(centro, Vec2::splat(radio_px * 2.0));
    painter.image(
        tex_id,
        img_rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );
    if seleccionado {
        painter.circle_stroke(centro, radio_px + 4.0, Stroke::new(2.0_f32, Color32::WHITE));
    } else {
        painter.circle_stroke(
            centro,
            radio_px + 0.8,
            Stroke::new(1.0_f32, Color32::from_white_alpha(65)),
        );
    }
}

fn dibujar_anillos(
    painter: &egui::Painter,
    centro: Pos2,
    radio_px: f32,
    ejes: &[Vec3; 3],
    base_cam: &crate::camara::BaseCamara,
    trasera: bool,
) {
    let pasos = 40;
    for banda in [1.45_f32, 1.85_f32] {
        let mut pts = Vec::new();
        for k in 0..=pasos {
            let a = (k as f64 / pasos as f64) * TAU;
            let p_eq = ejes[0].escalar(a.cos()).sumar(&ejes[1].escalar(a.sin()));
            let prof = p_eq.punto(&base_cam.adelante);
            let pertenece = if trasera { prof >= 0.0 } else { prof <= 0.0 };
            if pertenece {
                let x = p_eq.punto(&base_cam.derecha) as f32 * radio_px * banda;
                let y = p_eq.punto(&base_cam.arriba) as f32 * radio_px * banda;
                pts.push(Pos2::new(centro.x + x, centro.y - y));
            } else if pts.len() >= 2 {
                painter.add(egui::Shape::line(
                    std::mem::take(&mut pts),
                    Stroke::new(
                        (radio_px * 0.14).clamp(1.2, 4.0),
                        Color32::from_rgba_unmultiplied(220, 200, 155, 145),
                    ),
                ));
            } else {
                pts.clear();
            }
        }
        if pts.len() >= 2 {
            painter.add(egui::Shape::line(
                pts,
                Stroke::new(
                    (radio_px * 0.14).clamp(1.2, 4.0),
                    Color32::from_rgba_unmultiplied(220, 200, 155, 145),
                ),
            ));
        }
    }
}

fn dibujar_eje_rotacion(
    painter: &egui::Painter,
    centro: Pos2,
    radio_px: f32,
    eje_norte: Vec3,
    base_cam: &crate::camara::BaseCamara,
) {
    let dx = (eje_norte.punto(&base_cam.derecha) as f32) * radio_px * 1.45;
    let dy = -(eje_norte.punto(&base_cam.arriba) as f32) * radio_px * 1.45;
    let p_n = Pos2::new(centro.x + dx, centro.y + dy);
    let p_s = Pos2::new(centro.x - dx, centro.y - dy);
    painter.line_segment(
        [p_s, p_n],
        Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(150, 220, 255, 150)),
    );
}

fn dibujar_escombro(painter: &egui::Painter, centro: Pos2, radio_px: f32, calor: f64) {
    let t = calor.clamp(0.0, 1.0) as f32;
    let col = Color32::from_rgba_unmultiplied(
        255,
        (40.0 + 180.0 * t * t) as u8,
        (20.0 + 40.0 * t) as u8,
        (60.0 + 195.0 * t) as u8,
    );
    let halo = radio_px * (1.4 + 0.8 * t);
    painter.circle_filled(
        centro,
        halo,
        Color32::from_rgba_unmultiplied(col.r(), col.g() / 2, 0, (col.a() / 3).max(20)),
    );
    painter.circle_filled(centro, radio_px, col);
}

fn dibujar_marcador_escape(
    painter: &egui::Painter,
    rect: Rect,
    centro: Pos2,
    c: &Cuerpo,
    indice: usize,
) {
    let dir = (centro - rect.center()).normalized();
    let borde = rect.center() + dir * (rect.width().min(rect.height()) * 0.46);
    painter.circle_filled(borde, 5.0, color_planeta(&c.id, indice));
    painter.text(
        borde + Vec2::new(0.0, 10.0),
        egui::Align2::CENTER_TOP,
        format!("{} ↗", c.nombre),
        egui::FontId::proportional(11.0),
        Color32::from_rgb(255, 170, 120),
    );
}

fn dibujar_pie_modo(painter: &egui::Painter, rect: Rect, etiqueta: &str, r: &ContextoRender<'_>) {
    let integ = r.mision.integrador.etiqueta();
    painter.text(
        rect.left_bottom() + Vec2::new(12.0, -14.0),
        egui::Align2::LEFT_BOTTOM,
        format!(
            "{etiqueta} · {} · {integ} · WASD/QE vuelo · P presentación · G pozo · 2/3/4 vista",
            r.camara_3d.preset.etiqueta()
        ),
        egui::FontId::proportional(12.0),
        Color32::from_gray(145),
    );
}

fn es_estrella_visual(id: &str, masa: f64) -> bool {
    id_canonico(id) == "sol" || masa >= 1.0e29
}

fn posicion_estrella(cuerpos: &[Cuerpo]) -> Vec3 {
    cuerpos
        .iter()
        .max_by(|a, b| a.masa.partial_cmp(&b.masa).unwrap_or(std::cmp::Ordering::Equal))
        .map(|c| c.posicion)
        .unwrap_or_else(Vec3::cero)
}

fn direccion_hacia_sol(pos: Vec3, pos_sol: Vec3) -> Vec3 {
    let fallback = Vec3::new(0.4, -0.7, 0.5).normalizar().unwrap_or(Vec3::new(0.0, -1.0, 0.0));
    pos_sol.restar(&pos).normalizar().unwrap_or(fallback)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cambio_entre_vistas_2d_3d_y_dividida() {
        let central = Rect::from_min_max(Pos2::ZERO, Pos2::new(1200.0, 800.0));
        let l2 = calcular_layout(central, ModoVista::Solo2D);
        assert!(l2.rect_3d.is_none() && l2.rect_2d == Some(central) && !l2.es_recuadro_2d);

        let l3 = calcular_layout(central, ModoVista::Solo3D);
        assert!(l3.rect_2d.is_none() && l3.rect_3d == Some(central) && !l3.es_recuadro_2d);

        let ld = calcular_layout(central, ModoVista::Dividida);
        let r3 = ld.rect_3d.expect("3d en dividida");
        let r2 = ld.rect_2d.expect("2d en dividida");
        assert!(ld.es_recuadro_2d);
        assert!(r3.contains_rect(r2));
        // No se solapa con el ground track en la esquina inferior izquierda.
        let track = mision::rect_ground_track(central, true).unwrap();
        assert!(!r2.intersects(track));
        assert_eq!(objetivo_puntero(&ld, r2.center()), DestinoEntrada::Panel2D);
        assert_eq!(objetivo_puntero(&ld, Pos2::new(100.0, 100.0)), DestinoEntrada::Panel3D);
    }

    #[test]
    fn malla_2d_restaurada_deforma_hacia_masa() {
        let cuerpos = vec![Cuerpo::nuevo(
            "sol",
            "Sol",
            1.989e30,
            6.957e8,
            Vec3::new(1.0e10, 0.0, 0.0),
            Vec3::cero(),
        )];
        let p = deformar_nodo_malla_2d(0.0, 0.0, &cuerpos, Vec3::cero(), 1.0e11);
        assert!(p.x > 0.0, "el nodo debe deformarse en XY hacia la masa ({})", p.x);
        assert_eq!(p.z, 0.0);
    }
}
