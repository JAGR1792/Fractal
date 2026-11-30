//! Fractal Local — escritorio egui/eframe con física in-process.
//!
//! Sin Axum, sin Vue, sin WASM: `fractal-fisica` corre en el mismo proceso.
//! Vistas 2D (restaurada), 3D (esferas rotatorias + pozo Φ) y Dividida, con
//! cámara libre 3D de zoom infinito, datos planetarios reales y estelas continuas.

mod camara;
mod escenario;
mod estelas;
mod fondo;
mod mision;
mod motor_hilo;
mod planetas;
mod texturas;
mod vista;

use camara::{Camara2D, Camara3D, PresetCamara};
use eframe::egui::{self, Color32, Pos2, Rect, Sense};
use escenario::{
    EscenarioCargado, EscenarioMeta, TrayectoriaPeriodica, geometria_robusta, geometria_sistema,
    muestrear_trayectoria,
};
use estelas::RegistroEstelas;
use fractal_fisica::prelude::*;
use mision::EstadoMision;
use motor_hilo::{MotorHilo, PedidoPaso};
use planetas::{
    datos_planeta, periodo_orbital_logaritmico, propiedades_cuerpo, radio_pantalla_planeta,
    rango_radios_reales,
};
use std::collections::HashSet;
use std::time::{Duration, Instant};
use texturas::CatalogoTexturas;
use vista::{ContextoRender, DestinoEntrada, LayoutVistas, ModoVista};

/// Presupuesto temporal máximo por fotograma para los subpasos de física en vivo.
const PRESUPUESTO_FISICA_FRAME: Duration = Duration::from_millis(8);

fn main() -> eframe::Result {
    let opciones = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1320.0, 820.0])
            .with_title("Fractal Local"),
        ..Default::default()
    };
    eframe::run_native(
        "Fractal Local",
        opciones,
        Box::new(|cc| Ok(Box::new(AppFractal::nueva(cc)))),
    )
}

struct AppFractal {
    catalogo: Vec<EscenarioMeta>,
    escenario_id: String,
    escenario_nombre: String,
    cuerpos: Vec<Cuerpo>,
    estelas: RegistroEstelas,
    tiempo: f64,
    reloj_rotacion: f64,
    pausado: bool,
    velocidad: f32,
    mostrar_malla: bool,
    dt: f64,
    escala: f64,
    modo: ModoVista,
    camara_3d: Camara3D,
    camara_2d: Camara2D,
    seleccionado: Option<usize>,
    texturas: CatalogoTexturas,
    span_suave: f64,
    escapados: Vec<String>,
    auto_camara: bool,
    modo_presentacion: bool,
    trayectoria: Option<TrayectoriaPeriodica>,
    fase_orbita: f64,
    fisica_real: bool,
    span_tope: f64,
    pausa_por_eyeccion: bool,
    mision: EstadoMision,
    ultimo_error: Option<String>,
    arrastre_activo: Option<DestinoEntrada>,
    motor_hilo: MotorHilo,
    generacion_fisica: u64,
}

impl AppFractal {
    fn nueva(_cc: &eframe::CreationContext<'_>) -> Self {
        let catalogo = escenario::listar_escenarios();
        let preferido = catalogo
            .iter()
            .find(|m| m.id == "sistema_solar")
            .or_else(|| catalogo.iter().find(|m| m.id == "leo_hohmann"))
            .or_else(|| catalogo.iter().find(|m| m.id == "tres_cuerpos"))
            .or_else(|| catalogo.first())
            .map(|m| m.id.clone())
            .unwrap_or_else(|| "sistema_solar".into());

        let (cargado, err) = match escenario::cargar_por_id(&preferido, &catalogo) {
            Ok(e) => (e, None),
            Err(msg) => (escenario::tres_cuerpos_figure8(), Some(msg)),
        };

        let mut app = Self::desde_escenario(catalogo, cargado);
        app.ultimo_error = err;
        app
    }

    fn desde_escenario(catalogo: Vec<EscenarioMeta>, esc: EscenarioCargado) -> Self {
        let (_, span) = geometria_sistema(&esc.cuerpos);
        let periodica = esc.id.starts_with("orbit_") || esc.id == "tres_cuerpos";
        let span_ini = span.max(esc.escala).max(1.0);
        let alcance_ini = (span_ini * 1.4).max(1.0);
        let mut app = Self {
            catalogo,
            escenario_id: esc.id,
            escenario_nombre: esc.nombre,
            cuerpos: esc.cuerpos,
            estelas: RegistroEstelas::nuevo(),
            tiempo: 0.0,
            reloj_rotacion: 0.0,
            pausado: false,
            velocidad: 1.0,
            mostrar_malla: !periodica,
            dt: esc.dt,
            escala: esc.escala,
            modo: ModoVista::Dividida,
            camara_3d: Camara3D::nueva(alcance_ini),
            camara_2d: Camara2D::default(),
            seleccionado: None,
            texturas: CatalogoTexturas::nuevo(),
            span_suave: span_ini,
            escapados: Vec::new(),
            auto_camara: true,
            modo_presentacion: periodica,
            trayectoria: esc.trayectoria,
            fase_orbita: 0.0,
            fisica_real: false,
            span_tope: span_ini * 10.0,
            pausa_por_eyeccion: false,
            mision: EstadoMision::default(),
            ultimo_error: None,
            arrastre_activo: None,
            motor_hilo: MotorHilo::nuevo(),
            generacion_fisica: 1,
        };
        app.configurar_tras_carga(periodica);
        app
    }

    fn configurar_tras_carga(&mut self, periodica: bool) {
        self.mision.mostrar_ground_track = false;
        if matches!(
            self.escenario_id.as_str(),
            "leo_hohmann" | "formacion_safety" | "tierra_luna_l2" | "dos_cuerpos"
        ) {
            self.mision.mostrar_ground_track = matches!(
                self.escenario_id.as_str(),
                "leo_hohmann" | "formacion_safety" | "dos_cuerpos"
            );
            if let Some((_, veh)) = EstadoMision::indices(&self.cuerpos, None) {
                self.seleccionado = Some(veh);
            }
            if self.escenario_id == "leo_hohmann" {
                self.mision.modelo.j2 = true;
            }
        }
        if self.escenario_id == "sistema_solar" || self.escenario_id == "colision_demo" {
            self.mostrar_malla = true;
        }
        if periodica {
            self.mostrar_malla = false;
        }
        if let Some(tray) = self.trayectoria.clone() {
            muestrear_trayectoria(&tray, 0.0, &mut self.cuerpos);
            if self.modo_presentacion {
                self.estelas.precargar_desde_trayectoria(&self.cuerpos, &tray);
            }
        }
    }

    fn aplicar_escenario(&mut self, esc: EscenarioCargado) {
        let (_, span) = geometria_sistema(&esc.cuerpos);
        let periodica = esc.id.starts_with("orbit_") || esc.id == "tres_cuerpos";
        let span_ini = span.max(esc.escala).max(1.0);
        self.escenario_id = esc.id;
        self.escenario_nombre = esc.nombre;
        self.cuerpos = esc.cuerpos;
        self.estelas.limpiar();
        self.tiempo = 0.0;
        self.reloj_rotacion = 0.0;
        self.dt = esc.dt;
        self.escala = esc.escala;
        self.seleccionado = None;
        self.span_suave = span_ini;
        self.span_tope = span_ini * 10.0;
        self.escapados.clear();
        self.auto_camara = true;
        self.modo_presentacion = periodica;
        self.trayectoria = esc.trayectoria;
        self.fase_orbita = 0.0;
        self.fisica_real = false;
        self.pausa_por_eyeccion = false;
        self.mision = EstadoMision::default();
        self.ultimo_error = None;
        self.arrastre_activo = None;
        self.texturas.limpiar_esferas();
        self.camara_3d.reset((span_ini * 1.4).max(1.0));
        self.camara_2d.reset();
        self.invalidar_fisica_fondo();
        self.configurar_tras_carga(periodica);
    }

    fn invalidar_fisica_fondo(&mut self) {
        self.generacion_fisica = self.generacion_fisica.wrapping_add(1);
        self.motor_hilo.invalidar_en_vuelo();
    }

    fn recoger_fisica_fondo(&mut self) {
        while let Some(res) = self.motor_hilo.recibir() {
            if res.generacion != self.generacion_fisica {
                continue;
            }
            self.cuerpos = res.cuerpos;
            self.tiempo += res.tiempo_delta;
            if res.hubo_colision {
                self.seleccionado = None;
                self.camara_3d.seguir_seleccion = false;
            }
            for muestra in res.muestras {
                self.estelas.registrar_paso(
                    &muestra.cuerpos,
                    muestra.cm,
                    &muestra.escapados,
                    res.max_estela,
                    res.alcance_ref,
                );
            }
            if let Some(i) = self.seleccionado
                && i >= self.cuerpos.len()
            {
                self.seleccionado = None;
            }
            self.mision.registrar_track(&self.cuerpos, self.seleccionado, self.tiempo);
            self.actualizar_span_suave();
        }
    }

    fn avanzar_en_fondo(&mut self, pasos: usize) {
        if !self.dt.is_finite() || self.dt <= 0.0 || pasos == 0 {
            return;
        }
        if !self.fisica_real && self.trayectoria.is_some() {
            self.avanzar(pasos);
            return;
        }
        self.recoger_fisica_fondo();
        if self.pausado || self.motor_hilo.en_vuelo() {
            return;
        }
        if self.cuerpos.is_empty() {
            self.tiempo += (pasos as f64) * self.dt;
            return;
        }
        let vmax = self.cuerpos.iter().map(|c| c.velocidad.norma()).fold(0.0_f64, f64::max);
        let dt = if vmax > 5.0e4 { self.dt * (5.0e4 / vmax).clamp(0.02, 1.0) } else { self.dt };
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let max_estela = if self.modo_presentacion { 4200 } else { 2400 };
        let alcance_ref = self.alcance_sistema();
        let _ = self.motor_hilo.enviar(PedidoPaso {
            generacion: self.generacion_fisica,
            cuerpos: self.cuerpos.clone(),
            dt,
            pasos,
            modelo: self.mision.modelo,
            integrador: self.mision.integrador,
            presupuesto: PRESUPUESTO_FISICA_FRAME,
            max_estela,
            alcance_ref,
        });
    }

    fn reiniciar(&mut self) {
        match escenario::cargar_por_id(&self.escenario_id, &self.catalogo) {
            Ok(esc) => self.aplicar_escenario(esc),
            Err(err) => {
                let msg = format!("No se pudo reiniciar '{}': {err}", self.escenario_id);
                eprintln!("{msg}");
                self.ultimo_error = Some(msg);
            }
        }
    }

    fn cargar_id(&mut self, id: &str) {
        match escenario::cargar_por_id(id, &self.catalogo) {
            Ok(esc) => self.aplicar_escenario(esc),
            Err(err) => {
                let msg = format!("No se pudo cargar escenario '{id}': {err}");
                eprintln!("{msg}");
                self.ultimo_error = Some(msg);
            }
        }
    }

    fn avanzar(&mut self, pasos: usize) {
        if !self.dt.is_finite() || self.dt <= 0.0 || pasos == 0 {
            return;
        }
        if self.cuerpos.is_empty() {
            self.tiempo += (pasos as f64) * self.dt;
            return;
        }
        let max_estela = if self.modo_presentacion { 4200 } else { 2400 };
        let alcance_ref = self.alcance_sistema();
        if !self.fisica_real
            && let Some(tray) = self.trayectoria.clone()
        {
            let periodo = tray.periodo_si.max(1.0);
            let df = (pasos as f64) * self.dt / periodo;
            self.fase_orbita = (self.fase_orbita + df).rem_euclid(1.0);
            self.tiempo += (pasos as f64) * self.dt;
            let fase = self.fase_orbita;
            muestrear_trayectoria(&tray, fase, &mut self.cuerpos);
            let (cm, _, esc_idx) = geometria_robusta(&self.cuerpos);
            let esc_set: HashSet<usize> = esc_idx.into_iter().collect();
            self.estelas.registrar_paso(&self.cuerpos, cm, &esc_set, max_estela, alcance_ref);
        } else {
            let vmax = self.cuerpos.iter().map(|c| c.velocidad.norma()).fold(0.0_f64, f64::max);
            let dt = if vmax > 5.0e4 { self.dt * (5.0e4 / vmax).clamp(0.02, 1.0) } else { self.dt };
            if !dt.is_finite() || dt <= 0.0 {
                return;
            }
            let modelo = self.mision.modelo;
            let integrador = self.mision.integrador;
            let cada_muestra = (pasos / 4).max(1);
            let inicio = Instant::now();
            const MAX_COLISIONES_POR_PASO: usize = 32;
            for step in 0..pasos {
                if step > 0 && inicio.elapsed() >= PRESUPUESTO_FISICA_FRAME {
                    break;
                }
                if self.cuerpos.is_empty() {
                    self.tiempo += dt;
                    continue;
                }
                paso(&mut self.cuerpos, dt, &modelo, integrador);
                let mut resueltas = 0usize;
                while resueltas < MAX_COLISIONES_POR_PASO
                    && resolver_colisiones(&mut self.cuerpos) > 0
                {
                    self.seleccionado = None;
                    self.camara_3d.seguir_seleccion = false;
                    resueltas += 1;
                }
                enfriar_y_purgar(&mut self.cuerpos, dt);
                self.tiempo += dt;
                if step % cada_muestra == 0 || step + 1 == pasos {
                    let (cm, _, esc_idx) = geometria_robusta(&self.cuerpos);
                    let esc_set: HashSet<usize> = esc_idx.into_iter().collect();
                    self.estelas.registrar_paso(
                        &self.cuerpos,
                        cm,
                        &esc_set,
                        max_estela,
                        alcance_ref,
                    );
                }
            }
        }
        if let Some(i) = self.seleccionado
            && i >= self.cuerpos.len()
        {
            self.seleccionado = None;
        }
        self.mision.registrar_track(&self.cuerpos, self.seleccionado, self.tiempo);
        self.actualizar_span_suave();
    }

    fn actualizar_span_suave(&mut self) {
        let (_centro, span, escapados_idx) = geometria_robusta(&self.cuerpos);
        self.escapados = escapados_idx
            .iter()
            .filter_map(|&i| self.cuerpos.get(i).map(|c| c.nombre.clone()))
            .collect();
        let objetivo = span.max(self.escala * 0.05).min(self.span_tope);
        let alfa = if objetivo > self.span_suave * 1.02 {
            0.22
        } else if objetivo < self.span_suave * 0.85 {
            0.08
        } else {
            0.12
        };
        self.span_suave = (self.span_suave * (1.0 - alfa) + objetivo * alfa).min(self.span_tope);

        if self.fisica_real && !self.escapados.is_empty() && !self.pausa_por_eyeccion {
            let vmax = self.cuerpos.iter().map(|c| c.velocidad.norma()).fold(0.0_f64, f64::max);
            let disuelto = self.escapados.len() + 1 >= self.cuerpos.len() || vmax > 2.0e5;
            if disuelto || span >= self.span_tope * 0.95 {
                self.pausado = true;
                self.pausa_por_eyeccion = true;
            }
        }
    }

    fn alcance_sistema(&self) -> f64 {
        (self.span_suave * 1.4).max(1.0)
    }

    fn reset_camara(&mut self) {
        let alcance = self.alcance_sistema();
        self.camara_3d.reset(alcance);
        self.camara_2d.reset();
        self.auto_camara = true;
    }

    fn encuadrar(&mut self) {
        let alcance = self.alcance_sistema();
        if let Some(i) = self.seleccionado.filter(|&i| i < self.cuerpos.len()) {
            let c = &self.cuerpos[i];
            let props = propiedades_cuerpo(&c.id, c.radio);
            self.camara_3d.seguir_seleccion = true;
            self.camara_3d.desplazamiento_libre = Vec3::cero();
            self.camara_3d.distancia = (props.radio_real_m * 18.0).clamp(1.0e5, alcance * 0.15);
            if self.modo == ModoVista::Solo2D {
                self.camara_2d.desplazamiento = [0.0, 0.0];
                self.camara_2d.zoom =
                    (alcance / (props.radio_real_m * 25.0).max(1.0)).clamp(2.0, 1.0e8);
            }
            self.auto_camara = false;
        } else {
            self.reset_camara();
        }
    }

    fn ir_a_superficie(&mut self) {
        if let Some(i) = self.seleccionado.filter(|&i| i < self.cuerpos.len()) {
            let c = &self.cuerpos[i];
            let props = propiedades_cuerpo(&c.id, c.radio);
            self.camara_3d.seguir_seleccion = true;
            self.camara_3d.acercar_a_superficie(props.radio_real_m);
            self.auto_camara = false;
            if self.modo == ModoVista::Solo2D {
                self.modo = ModoVista::Dividida;
                self.camara_2d.reset();
            }
        }
    }

    fn escenario_siguiente(&mut self, delta: isize) {
        if self.catalogo.is_empty() {
            return;
        }
        let actual = self.catalogo.iter().position(|m| m.id == self.escenario_id).unwrap_or(0);
        let n = self.catalogo.len() as isize;
        let nuevo = ((actual as isize + delta).rem_euclid(n)) as usize;
        let id = self.catalogo[nuevo].id.clone();
        self.cargar_id(&id);
    }

    fn actualizar_ancla_camara(&mut self) {
        self.camara_3d.objetivo_base = vista::centro_seguimiento(
            &self.cuerpos,
            self.camara_3d.seguir_seleccion,
            self.seleccionado,
        );
        if self.auto_camara && !self.camara_3d.seguir_seleccion {
            self.camara_3d.desplazamiento_libre = self.camara_3d.desplazamiento_libre.escalar(0.92);
            self.camara_2d.desplazamiento[0] *= 0.92;
            self.camara_2d.desplazamiento[1] *= 0.92;
        }
    }

    fn pick_cuerpo_3d(&self, screen: Pos2, rect: Rect) -> Option<usize> {
        let alcance = self.alcance_sistema();
        let rango = rango_radios_reales(self.cuerpos.iter().map(|c| (c.id.clone(), c.radio)));
        let min_lado = rect.width().min(rect.height());
        let grande = self.cuerpos.len() >= 6;
        let zoom = self.camara_3d.zoom_efectivo();

        let mut mejor = None;
        let mut mejor_d = f32::INFINITY;
        for (i, c) in self.cuerpos.iter().enumerate() {
            if c.es_escombro() {
                continue;
            }
            let Some((p, _)) = self.camara_3d.proyectar_punto(c.posicion, rect, alcance) else {
                continue;
            };
            let props = propiedades_cuerpo(&c.id, c.radio);
            let r_px = radio_pantalla_planeta(props.radio_real_m, rango, zoom, min_lado, grande);
            let d = (p - screen).length();
            let hit = (r_px + 14.0).max(22.0);
            if d < hit && d < mejor_d {
                mejor_d = d;
                mejor = Some(i);
            }
        }
        mejor
    }

    fn pick_cuerpo_2d(&self, screen: Pos2, rect: Rect, es_recuadro: bool) -> Option<usize> {
        let alcance = self.alcance_sistema();
        let vista = if es_recuadro {
            geometria_robusta(&self.cuerpos).0
        } else {
            vista::centro_seguimiento(
                &self.cuerpos,
                self.camara_3d.seguir_seleccion,
                self.seleccionado,
            )
        };
        let rango = rango_radios_reales(self.cuerpos.iter().map(|c| (c.id.clone(), c.radio)));
        let min_lado = rect.width().min(rect.height());
        let grande = self.cuerpos.len() >= 6;

        let mut mejor = None;
        let mut mejor_d = f32::INFINITY;
        for (i, c) in self.cuerpos.iter().enumerate() {
            if c.es_escombro() {
                continue;
            }
            let p = self.camara_2d.proyectar(c.posicion.restar(&vista), alcance, rect);
            let props = propiedades_cuerpo(&c.id, c.radio);
            let r_px = radio_pantalla_planeta(
                props.radio_real_m,
                rango,
                self.camara_2d.zoom,
                min_lado,
                grande,
            );
            let d = (p - screen).length();
            let hit = (r_px + 12.0).max(20.0);
            if d < hit && d < mejor_d {
                mejor_d = d;
                mejor = Some(i);
            }
        }
        mejor
    }
}

impl eframe::App for AppFractal {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let dt_pared = ctx.input(|i| (i.stable_dt as f64).clamp(0.001, 0.05));
        if !self.pausado {
            let vmax = self.cuerpos.iter().map(|c| c.velocidad.norma()).fold(0.0_f64, f64::max);
            let tope = if vmax > 5.0e4 { 12 } else { 64 };
            let subpasos = ((8.0 * self.velocidad).round() as usize).clamp(1, tope);
            self.avanzar_en_fondo(subpasos);
            self.reloj_rotacion += dt_pared * (self.velocidad as f64);
            if self.camara_3d.orbitar_auto && self.modo != ModoVista::Solo2D {
                self.camara_3d.orbitar(0.004 * (self.velocidad as f64).clamp(0.2, 2.0), 0.0);
            }
            ctx.request_repaint();
        } else if self.camara_3d.orbitar_auto && self.modo != ModoVista::Solo2D {
            self.camara_3d.orbitar(0.003, 0.0);
            ctx.request_repaint();
        }

        self.barra_superior(ctx);
        self.panel_derecho(ctx);

        egui::CentralPanel::default().show(ctx, |ui| {
            let (respuesta, painter) =
                ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
            let rect = respuesta.rect;
            let layout = vista::calcular_layout(rect, self.modo);

            self.manejar_entrada_puntero(ui, &respuesta, &layout);
            self.actualizar_ancla_camara();

            let alcance = self.alcance_sistema();
            let mut render = ContextoRender {
                cuerpos: &self.cuerpos,
                estelas: &self.estelas,
                camara_3d: &self.camara_3d,
                camara_2d: &self.camara_2d,
                texturas: &mut self.texturas,
                mision: &self.mision,
                seleccionado: self.seleccionado,
                alcance_sistema: alcance,
                mostrar_malla: self.mostrar_malla,
                modo_presentacion: self.modo_presentacion,
                reloj_rotacion: self.reloj_rotacion,
            };
            vista::dibujar_layout(ctx, &painter, &layout, &mut render);
        });

        self.manejar_entrada_teclado(ctx, dt_pared);
    }
}

impl AppFractal {
    fn barra_superior(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("barra").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading("Fractal Local");
                ui.separator();

                let mut elegido = self.escenario_id.clone();
                egui::ComboBox::from_id_salt("escenario")
                    .selected_text(&self.escenario_nombre)
                    .width(220.0)
                    .show_ui(ui, |ui| {
                        for meta in &self.catalogo {
                            ui.selectable_value(&mut elegido, meta.id.clone(), &meta.nombre);
                        }
                    });
                if elegido != self.escenario_id {
                    self.cargar_id(&elegido);
                }

                ui.separator();
                if ui.button(if self.pausado { "▶ Continuar" } else { "⏸ Pausar" }).clicked() {
                    self.pausado = !self.pausado;
                }
                if ui.button("↺ Reiniciar").clicked() {
                    self.reiniciar();
                }
                if ui.button("⌖ Cámara").on_hover_text("Restaura cámara 2D y 3D").clicked() {
                    self.reset_camara();
                }

                ui.separator();
                ui.label("Vista");
                ui.selectable_value(&mut self.modo, ModoVista::Solo2D, "2D");
                ui.selectable_value(&mut self.modo, ModoVista::Solo3D, "3D");
                ui.selectable_value(&mut self.modo, ModoVista::Dividida, "Dividida");

                ui.separator();
                ui.label("Cámara");
                for p in [PresetCamara::Cenital, PresetCamara::Oblicua, PresetCamara::Perfil] {
                    if ui.selectable_label(self.camara_3d.preset == p, p.etiqueta()).clicked() {
                        self.camara_3d.aplicar_preset(p);
                        if p != PresetCamara::Cenital && self.modo == ModoVista::Solo2D {
                            self.modo = ModoVista::Dividida;
                        }
                    }
                }

                ui.separator();
                ui.label("Velocidad");
                ui.add(egui::Slider::new(&mut self.velocidad, 0.1..=4.0));
                ui.checkbox(&mut self.mostrar_malla, "Malla / Pozo")
                    .on_hover_text("2D: malla deformada · 3D: pozo gravitatorio Φ");
                ui.checkbox(&mut self.auto_camara, "Auto-cámara")
                    .on_hover_text("Recentra suavemente; se desactiva al mover/zoomear a mano");
                ui.checkbox(&mut self.camara_3d.seguir_seleccion, "Seguir selección");
                ui.checkbox(&mut self.modo_presentacion, "Presentación");
                ui.checkbox(&mut self.camara_3d.orbitar_auto, "Orbitar");

                if ui.button("⊡ Encuadrar").on_hover_text("Tecla C o doble clic").clicked() {
                    self.encuadrar();
                }
                if self.seleccionado.is_some()
                    && ui
                        .button("⬇ Superficie")
                        .on_hover_text("Acercarse a la superficie del planeta (V)")
                        .clicked()
                {
                    self.ir_a_superficie();
                }

                self.barra_telemetria(ui);
            });

            if let Some(err) = self.ultimo_error.clone() {
                ui.horizontal(|ui| {
                    ui.colored_label(Color32::from_rgb(255, 110, 95), format!("Error: {err}"));
                    if ui.small_button("Cerrar").clicked() {
                        self.ultimo_error = None;
                    }
                });
            }
        });
    }

    fn barra_telemetria(&mut self, ui: &mut egui::Ui) {
        if self.trayectoria.is_some() {
            let antes = self.fisica_real;
            ui.checkbox(&mut self.fisica_real, "Física real ⚠");
            if self.fisica_real && !antes {
                self.pausa_por_eyeccion = false;
                self.estelas.limpiar();
            }
            if !self.fisica_real && antes {
                self.reiniciar();
            }
        }
        ui.separator();
        ui.monospace(format!("t = {:.3e} s", self.tiempo));
        ui.monospace(format!("E = {:.5e} J", energia_total(&self.cuerpos)));
        let zoom_vis = if self.modo == ModoVista::Solo2D {
            self.camara_2d.zoom
        } else {
            self.camara_3d.zoom_efectivo()
        };
        let zoom_txt = if zoom_vis >= 1.0e4 || zoom_vis < 1.0e-2 {
            format!("zoom {zoom_vis:.2e}×")
        } else {
            format!("zoom {zoom_vis:.2}×")
        };
        ui.monospace(zoom_txt);
        if self.modo != ModoVista::Solo2D {
            let (cerca, lejos) = self.camara_3d.planos_recorte(self.alcance_sistema());
            ui.monospace(format!(
                "dist {} · clip [{:.1e}, {:.1e}] m",
                formatear_distancia_m(self.camara_3d.distancia),
                cerca,
                lejos
            ));
        }
        let (n_real, n_tex) = self.texturas.conteo();
        if n_tex > 0 {
            let col = if n_real == n_tex {
                Color32::from_rgb(120, 200, 160)
            } else {
                Color32::from_rgb(255, 180, 90)
            };
            ui.colored_label(col, format!("texturas {n_real}/{n_tex}"));
        }
        if self.pausa_por_eyeccion {
            ui.colored_label(
                Color32::from_rgb(255, 120, 100),
                "Sistema disuelto (eyección). Reinicia o desactiva Física real.",
            );
        } else if !self.escapados.is_empty() {
            ui.colored_label(
                Color32::from_rgb(255, 180, 90),
                format!("Eyección: {}", self.escapados.join(", ")),
            );
        }
    }

    fn panel_derecho(&mut self, ctx: &egui::Context) {
        egui::SidePanel::right("sandbox").default_width(290.0).resizable(true).show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                if mision::ui_panel_mision(
                    ui,
                    &mut self.mision,
                    &mut self.cuerpos,
                    self.seleccionado,
                    self.dt,
                ) {
                    self.invalidar_fisica_fondo();
                }
                ui.separator();
                ui.heading("Cuerpos y Sandbox");
                let nombres: Vec<String> = self.cuerpos.iter().map(|c| c.nombre.clone()).collect();
                for (i, nombre) in nombres.iter().enumerate() {
                    let sel = self.seleccionado == Some(i);
                    let txt = if sel { format!("● {nombre}") } else { format!("○ {nombre}") };
                    if ui.add_sized([ui.available_width(), 26.0], egui::Button::new(txt).selected(sel)).clicked()
                    {
                        self.seleccionado = Some(i);
                    }
                }
                ui.separator();
                self.panel_cuerpo_seleccionado(ui);
                ui.separator();
                ui.label("Texturas");
                for c in &self.cuerpos {
                    let ok = self.texturas.es_real(&c.id);
                    let ruta = self.texturas.ruta_de(&c.id);
                    let msg = match (ok, ruta) {
                        (true, Some(p)) => format!(
                            "✓ {} ← {}",
                            c.nombre,
                            p.file_name().and_then(|n| n.to_str()).unwrap_or("?")
                        ),
                        (_, Some(p)) => format!("✗ {} (falló {})", c.nombre, p.display()),
                        _ => format!("○ {} (procedural rotatorio)", c.nombre),
                    };
                    ui.colored_label(
                        if ok {
                            Color32::from_rgb(120, 200, 160)
                        } else {
                            Color32::from_gray(170)
                        },
                        msg,
                    );
                }
                ui.separator();
                ui.weak("Linux ratón/teclado: rueda zoom infinito · arrastre órbita 3D · Shift/medio pan · WASD/QE vuelo libre · V superficie · 2/3/4 vistas · C encuadrar · F reset");
            });
        });
    }

    fn panel_cuerpo_seleccionado(&mut self, ui: &mut egui::Ui) {
        let Some(idx) = self.seleccionado.filter(|&i| i < self.cuerpos.len()) else {
            ui.weak("Ningún cuerpo seleccionado.");
            return;
        };
        let (id, radio_esc) = {
            let c = &self.cuerpos[idx];
            (c.id.clone(), c.radio)
        };
        let props = propiedades_cuerpo(&id, radio_esc);
        let es_catalogo = datos_planeta(&id).is_some();

        ui.strong(&self.cuerpos[idx].nombre);
        ui.monospace(format!("Radio: {:.1} km", props.radio_real_m / 1_000.0));
        if props.periodo_orbital_s > 0.0 {
            ui.monospace(format!(
                "Período orb.: {:.1} d (log {:.2})",
                props.periodo_orbital_s / DIA,
                periodo_orbital_logaritmico(props.periodo_orbital_s)
            ));
        }
        let rot_horas = props.periodo_rotacion_s.abs() / 3600.0;
        let sentido = if props.periodo_rotacion_s < 0.0 { "retrógrada" } else { "prógrada" };
        ui.monospace(format!("Rotación: {rot_horas:.2} h ({sentido})"));
        ui.monospace(format!("Inclinación eje: {:.2}°", props.inclinacion_eje_grados));
        if !es_catalogo {
            ui.weak("(Valores de catálogo por defecto para cuerpo genérico)");
        }

        ui.horizontal(|ui| {
            if ui.button("Enfocar").clicked() {
                self.encuadrar();
            }
            if ui.button("Superficie (1ª pers.)").clicked() {
                self.ir_a_superficie();
            }
        });

        let mut mutado = false;
        let c = &mut self.cuerpos[idx];
        let mut log_masa = c.masa.max(1.0).log10() as f32;
        ui.label("Masa (log₁₀ kg)");
        if ui.add(egui::Slider::new(&mut log_masa, 18.0..=31.0)).changed() {
            c.masa = 10f64.powf(log_masa as f64).max(1.0);
            mutado = true;
        }
        ui.monospace(format!("m = {:.4e} kg", c.masa));

        let vel_speed = c.velocidad.norma().max(1.0) * 0.01 + 0.1;
        for (lbl, comp) in
            [("vx", &mut c.velocidad.x), ("vy", &mut c.velocidad.y), ("vz", &mut c.velocidad.z)]
        {
            ui.horizontal(|ui| {
                ui.label(lbl);
                if ui.add(egui::DragValue::new(comp).speed(vel_speed)).changed() {
                    mutado = true;
                }
            });
        }
        ui.horizontal(|ui| {
            if ui.button("v = 0").clicked() {
                c.velocidad = Vec3::cero();
                mutado = true;
            }
            if ui.button("Deseleccionar").clicked() {
                self.seleccionado = None;
                self.camara_3d.seguir_seleccion = false;
            }
        });
        if mutado {
            self.invalidar_fisica_fondo();
        }
    }

    fn manejar_entrada_puntero(
        &mut self,
        ui: &egui::Ui,
        respuesta: &egui::Response,
        layout: &LayoutVistas,
    ) {
        let alcance = self.alcance_sistema();
        let (scroll_y, pinch, shift) = ui.input(|i| {
            let s = if i.smooth_scroll_delta.y.abs() > 0.01 {
                i.smooth_scroll_delta.y
            } else {
                i.raw_scroll_delta.y
            };
            (s, i.zoom_delta(), i.modifiers.shift)
        });

        let pos_puntero = respuesta.hover_pos().or_else(|| respuesta.interact_pointer_pos());
        let destino = pos_puntero.map(|p| vista::objetivo_puntero(layout, p)).unwrap_or(
            if layout.rect_3d.is_some() {
                DestinoEntrada::Panel3D
            } else {
                DestinoEntrada::Panel2D
            },
        );

        if respuesta.hovered() && (scroll_y.abs() > 0.01 || (pinch - 1.0).abs() > 0.001) {
            let factor = if (pinch - 1.0).abs() > 0.001 {
                pinch as f64
            } else {
                let pasos = (scroll_y as f64 / 35.0).clamp(-6.0, 6.0);
                1.22_f64.powf(pasos)
            };
            match destino {
                DestinoEntrada::Panel2D => {
                    if let (Some(r2), Some(pos)) = (layout.rect_2d, pos_puntero) {
                        self.camara_2d.aplicar_zoom_hacia_cursor(factor, pos, alcance, r2);
                        self.auto_camara = false;
                    }
                }
                DestinoEntrada::Panel3D => {
                    self.camara_3d.aplicar_zoom(factor);
                    self.auto_camara = false;
                }
            }
        }

        if respuesta.drag_started() {
            self.arrastre_activo = Some(destino);
        }
        let destino_drag = self.arrastre_activo.unwrap_or(destino);

        match destino_drag {
            DestinoEntrada::Panel2D => {
                if let Some(r2) = layout.rect_2d
                    && (respuesta.dragged_by(egui::PointerButton::Primary)
                        || respuesta.dragged_by(egui::PointerButton::Middle))
                {
                    self.camara_2d.panear_pantalla(respuesta.drag_delta(), alcance, r2);
                    self.auto_camara = false;
                }
            }
            DestinoEntrada::Panel3D => {
                if let Some(r3) = layout.rect_3d {
                    if (respuesta.dragged_by(egui::PointerButton::Primary) && shift)
                        || respuesta.dragged_by(egui::PointerButton::Middle)
                    {
                        self.camara_3d.panear_pantalla(respuesta.drag_delta(), r3);
                        self.auto_camara = false;
                    } else if respuesta.dragged_by(egui::PointerButton::Primary)
                        || respuesta.dragged_by(egui::PointerButton::Secondary)
                    {
                        let d = respuesta.drag_delta();
                        self.camara_3d.orbitar(-(d.x as f64) * 0.007, (d.y as f64) * 0.007);
                    }
                }
            }
        }

        if !respuesta.dragged() {
            self.arrastre_activo = None;
        }

        if respuesta.double_clicked() {
            if destino == DestinoEntrada::Panel2D && layout.es_recuadro_2d {
                self.camara_2d.reset();
            } else {
                self.encuadrar();
            }
        }

        if respuesta.clicked()
            && let Some(pos) = respuesta.interact_pointer_pos()
        {
            self.seleccionado = match destino {
                DestinoEntrada::Panel2D => layout
                    .rect_2d
                    .and_then(|r2| self.pick_cuerpo_2d(pos, r2, layout.es_recuadro_2d)),
                DestinoEntrada::Panel3D => {
                    layout.rect_3d.and_then(|r3| self.pick_cuerpo_3d(pos, r3))
                }
            };
        }
    }

    fn manejar_entrada_teclado(&mut self, ctx: &egui::Context, dt_pared: f64) {
        if ctx.wants_keyboard_input() {
            return;
        }
        let mut vuelo = (0.0_f64, 0.0_f64, 0.0_f64);
        let mut vel_vuelo = 1.0_f64;
        let mut orbita_tec = (0.0_f64, 0.0_f64);

        ctx.input(|i| {
            if i.modifiers.shift {
                vel_vuelo = 3.0;
            } else if i.modifiers.alt {
                vel_vuelo = 0.25;
            }
            if i.key_down(egui::Key::W) {
                vuelo.0 += 1.0;
            }
            if i.key_down(egui::Key::S) {
                vuelo.0 -= 1.0;
            }
            if i.key_down(egui::Key::D) {
                vuelo.1 += 1.0;
            }
            if i.key_down(egui::Key::A) {
                vuelo.1 -= 1.0;
            }
            if i.key_down(egui::Key::E) {
                vuelo.2 += 1.0;
            }
            if i.key_down(egui::Key::Q) {
                vuelo.2 -= 1.0;
            }
            if i.key_down(egui::Key::ArrowLeft) {
                orbita_tec.0 += 1.6 * dt_pared;
            }
            if i.key_down(egui::Key::ArrowRight) {
                orbita_tec.0 -= 1.6 * dt_pared;
            }
            if i.key_down(egui::Key::ArrowUp) {
                orbita_tec.1 += 1.3 * dt_pared;
            }
            if i.key_down(egui::Key::ArrowDown) {
                orbita_tec.1 -= 1.3 * dt_pared;
            }

            if i.key_pressed(egui::Key::Space) {
                self.pausado = !self.pausado;
            }
            if i.key_pressed(egui::Key::G) {
                self.mostrar_malla = !self.mostrar_malla;
            }
            if i.key_pressed(egui::Key::R) {
                self.reiniciar();
            }
            if i.key_pressed(egui::Key::F) {
                self.reset_camara();
            }
            if i.key_pressed(egui::Key::C) {
                self.encuadrar();
            }
            if i.key_pressed(egui::Key::V) {
                self.ir_a_superficie();
            }
            if i.key_pressed(egui::Key::Equals) || i.key_pressed(egui::Key::Plus) {
                self.aplicar_zoom_teclado(1.35);
            }
            if i.key_pressed(egui::Key::Minus) {
                self.aplicar_zoom_teclado(1.0 / 1.35);
            }
            self.procesar_teclas_vista_y_escenario(i);
        });

        if vuelo != (0.0, 0.0, 0.0) {
            if self.modo == ModoVista::Solo2D {
                let paso_m = (self.alcance_sistema() / self.camara_2d.zoom.max(1e-5))
                    * 0.65
                    * vel_vuelo
                    * dt_pared;
                self.camara_2d.desplazamiento[0] += vuelo.1 * paso_m;
                self.camara_2d.desplazamiento[1] += vuelo.0 * paso_m;
                if vuelo.2 != 0.0 {
                    let z_f = (1.0 + vuelo.2 * 1.4 * dt_pared).clamp(0.5, 2.0);
                    self.camara_2d.zoom = (self.camara_2d.zoom * z_f).clamp(1.0e-5, 1.0e12);
                }
            } else {
                self.camara_3d.desplazar_libre(vuelo.0, vuelo.1, vuelo.2, dt_pared, vel_vuelo);
            }
            self.auto_camara = false;
            ctx.request_repaint();
        }
        if orbita_tec != (0.0, 0.0) {
            if self.modo == ModoVista::Solo2D {
                let paso_m =
                    (self.alcance_sistema() / self.camara_2d.zoom.max(1e-5)) * 0.55 * dt_pared;
                self.camara_2d.desplazamiento[0] -= orbita_tec.0 * paso_m;
                self.camara_2d.desplazamiento[1] += orbita_tec.1 * paso_m;
                self.auto_camara = false;
            } else {
                self.camara_3d.orbitar(orbita_tec.0, orbita_tec.1);
            }
            ctx.request_repaint();
        }
    }

    fn aplicar_zoom_teclado(&mut self, factor: f64) {
        if self.modo == ModoVista::Solo2D {
            self.camara_2d.zoom = (self.camara_2d.zoom * factor).clamp(1.0e-5, 1.0e12);
        } else {
            self.camara_3d.aplicar_zoom(factor);
        }
        self.auto_camara = false;
    }

    fn procesar_teclas_vista_y_escenario(&mut self, i: &egui::InputState) {
        if i.key_pressed(egui::Key::Num2) && !i.modifiers.shift {
            self.modo = ModoVista::Solo2D;
        }
        if i.key_pressed(egui::Key::Num3) && !i.modifiers.shift {
            self.modo = ModoVista::Solo3D;
        }
        if i.key_pressed(egui::Key::Num4) && !i.modifiers.shift {
            self.modo = ModoVista::Dividida;
        }
        if i.key_pressed(egui::Key::Num1) {
            self.camara_3d.aplicar_preset(PresetCamara::Cenital);
        }
        if i.key_pressed(egui::Key::Num2) && i.modifiers.shift {
            self.camara_3d.aplicar_preset(PresetCamara::Oblicua);
        }
        if i.key_pressed(egui::Key::Num3) && i.modifiers.shift {
            self.camara_3d.aplicar_preset(PresetCamara::Perfil);
        }
        if i.key_pressed(egui::Key::OpenBracket) || i.key_pressed(egui::Key::PageUp) {
            self.escenario_siguiente(-1);
        }
        if i.key_pressed(egui::Key::CloseBracket) || i.key_pressed(egui::Key::PageDown) {
            self.escenario_siguiente(1);
        }
        if i.key_pressed(egui::Key::P) {
            self.modo_presentacion = !self.modo_presentacion;
        }
        if i.key_pressed(egui::Key::O) {
            self.camara_3d.orbitar_auto = !self.camara_3d.orbitar_auto;
        }
    }
}

fn formatear_distancia_m(m: f64) -> String {
    if m >= UA * 0.1 {
        format!("{:.2} UA", m / UA)
    } else if m >= 1.0e9 {
        format!("{:.2} M km", m / 1.0e9)
    } else if m >= 1.0e3 {
        format!("{:.1} km", m / 1.0e3)
    } else {
        format!("{m:.1} m")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_cambia_vistas_y_acerca_a_superficie() {
        let catalogo = escenario::listar_escenarios();
        let esc = escenario::cargar_por_id("sistema_solar", &catalogo)
            .unwrap_or_else(|_| escenario::tres_cuerpos_figure8());
        let mut app = AppFractal::desde_escenario(catalogo, esc);
        assert_eq!(app.modo, ModoVista::Dividida);

        app.modo = ModoVista::Solo2D;
        assert_eq!(app.modo, ModoVista::Solo2D);
        app.modo = ModoVista::Solo3D;
        assert_eq!(app.modo, ModoVista::Solo3D);

        app.avanzar(4);
        assert!(app.tiempo > 0.0);
        if let Some(tierra_idx) = app.cuerpos.iter().position(|c| c.id == "tierra") {
            app.seleccionado = Some(tierra_idx);
            app.ir_a_superficie();
            assert!(app.camara_3d.seguir_seleccion);
            assert!(app.camara_3d.distancia < 1.0e7);
        }
    }

    #[test]
    fn formateo_distancia_cubre_metros_km_y_ua() {
        assert_eq!(formatear_distancia_m(50.0), "50.0 m");
        assert_eq!(formatear_distancia_m(12_500.0), "12.5 km");
        assert!(formatear_distancia_m(UA).ends_with("UA"));
    }

    #[test]
    fn colision_demo_fragmenta_y_sigue_avanzando_sin_congelar() {
        let catalogo = escenario::listar_escenarios();
        let esc = escenario::cargar_por_id("colision_demo", &catalogo).expect("colision_demo");
        let mut app = AppFractal::desde_escenario(catalogo, esc);
        let mut vio_escombros = false;
        let mut t_impacto = 0.0;

        for _ in 0..400 {
            let t_prev = app.tiempo;
            app.avanzar(8);
            assert!(app.tiempo > t_prev, "el reloj de simulación debe avanzar");
            if app.cuerpos.iter().any(|c| c.es_escombro()) {
                vio_escombros = true;
                t_impacto = app.tiempo;
                break;
            }
        }
        assert!(vio_escombros, "la colisión entre dos planetas debe generar escombros visibles");
        assert!(!app.pausado, "la simulación no debe pausarse ni congelarse tras el impacto");

        // Continúa avanzando después del impacto, incluso tras enfriarse y purgarse.
        for _ in 0..600 {
            let t_prev = app.tiempo;
            app.avanzar(16);
            assert!(app.tiempo > t_prev);
        }
        assert!(app.tiempo > t_impacto);
    }

    #[test]
    fn absorcion_solar_en_app_no_genera_escombros_ni_bloquea() {
        let cuerpos = vec![
            Cuerpo::nuevo("sol", "Sol", 1.989e30, 6.957e8, Vec3::cero(), Vec3::cero()),
            Cuerpo::nuevo(
                "mercurio",
                "Mercurio",
                3.285e23,
                2.4397e6,
                Vec3::new(7.2e8, 0.0, 0.0),
                Vec3::new(-1.0e5, 0.0, 0.0),
            ),
            Cuerpo::nuevo(
                "tierra",
                "Tierra",
                5.972e24,
                6.371e6,
                Vec3::new(UA, 0.0, 0.0),
                Vec3::new(0.0, 29_780.0, 0.0),
            ),
        ];
        let esc = EscenarioCargado {
            id: "test_absorcion".into(),
            nombre: "Absorción Solar".into(),
            cuerpos,
            dt: 600.0,
            escala: UA,
            trayectoria: None,
        };
        let mut app = AppFractal::desde_escenario(Vec::new(), esc);
        for _ in 0..40 {
            app.avanzar(4);
        }
        assert_eq!(app.cuerpos.len(), 2, "Mercurio debió desaparecer absorbido por el Sol");
        assert!(!app.cuerpos.iter().any(|c| c.es_escombro()));
        assert!(app.cuerpos.iter().any(|c| c.id == "sol"));
        assert!(app.cuerpos.iter().any(|c| c.id == "tierra"));
    }

    #[test]
    fn avanzar_maneja_dt_invalido_y_cero_pasos_sin_corromper_tiempo() {
        let catalogo = escenario::listar_escenarios();
        let esc = escenario::cargar_por_id("colision_demo", &catalogo).expect("colision_demo");
        let mut app = AppFractal::desde_escenario(catalogo, esc);
        app.avanzar(0);
        assert_eq!(app.tiempo, 0.0);

        for bad_dt in [f64::NAN, f64::INFINITY, -10.0, 0.0] {
            app.dt = bad_dt;
            app.avanzar(4);
            assert!(app.tiempo.is_finite() && app.tiempo == 0.0);
        }
    }

    #[test]
    fn navegacion_primera_persona_y_transicion_vistas_sin_regresion() {
        let catalogo = escenario::listar_escenarios();
        let esc = escenario::cargar_por_id("sistema_solar", &catalogo).expect("sistema_solar");
        let mut app = AppFractal::desde_escenario(catalogo, esc);
        let rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(1280.0, 800.0));

        let idx_tierra = app.cuerpos.iter().position(|c| c.id == "tierra").expect("tierra");
        let idx_marte = app.cuerpos.iter().position(|c| c.id == "marte").expect("marte");
        app.seleccionado = Some(idx_tierra);
        app.ir_a_superficie();
        app.actualizar_ancla_camara();
        let dist_sup = app.camara_3d.distancia;
        assert!(dist_sup < 1.0e7);

        // Órbita, paneo, vuelo libre y zoom en primera persona.
        app.camara_3d.orbitar(0.4, -0.15);
        app.camara_3d.panear_pantalla(egui::Vec2::new(24.0, -12.0), rect);
        app.camara_3d.desplazar_libre(1.0, 0.5, 0.0, 0.016, 1.0);
        app.camara_3d.aplicar_zoom(1.5);
        assert!(app.camara_3d.distancia < dist_sup);
        assert!(app.camara_3d.desplazamiento_libre.norma() > 0.0);

        // Mirar hacia Marte en primera persona sigue proyectando sin NaN/artefactos.
        let alcance = app.alcance_sistema();
        let dir_marte = app.cuerpos[idx_marte].posicion.restar(&app.camara_3d.objetivo());
        app.camara_3d.yaw = dir_marte.y.atan2(dir_marte.x) + std::f64::consts::PI;
        app.camara_3d.pitch = 0.0;
        assert!(
            app.camara_3d.proyectar_punto(app.cuerpos[idx_marte].posicion, rect, alcance).is_some()
        );

        // Transición Dividida → Solo2D → Solo3D → Dividida preserva cámaras y reloj de rotación.
        let zoom_2d_inicial = app.camara_2d.zoom;
        app.modo = ModoVista::Solo2D;
        app.modo = ModoVista::Solo3D;
        app.modo = ModoVista::Dividida;
        assert_eq!(app.camara_2d.zoom, zoom_2d_inicial);

        let ang0 = planetas::angulo_rotacion_rad(86_164.1, app.reloj_rotacion);
        app.reloj_rotacion += 0.25;
        let ang1 = planetas::angulo_rotacion_rad(86_164.1, app.reloj_rotacion);
        assert_ne!(ang0, ang1);
    }
}
