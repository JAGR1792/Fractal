//! Texturas planetarias reales para Fractal Local.
//!
//! Origen preferido: `aplicaciones/local/texturas/` (mapas equirectangulares
//! JPL/Celestia vía GMAT). Espejo opcional en `aplicaciones/web/public/texturas/`.
//!
//! Si el fichero falta o no pasa el umbral de calidad, cae a procedural
//! (y el HUD lo marca en rojo).

use crate::camara::BaseCamara;
use eframe::egui::{self, Color32, ColorImage, TextureHandle, TextureOptions};
use fractal_fisica::prelude::Vec3;
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Alias de id de cuerpo → nombre de fichero sin extensión.
fn alias_textura(id: &str) -> &str {
    match id {
        "earth" | "tierra" => "tierra",
        "moon" | "luna" => "luna",
        "sun" | "sol" => "sol",
        "mercury" | "mercurio" => "mercurio",
        "venus" => "venus",
        "mars" | "marte" | "a" | "cuerpo_a" | "leader" => "marte",
        "jupiter" | "b" | "cuerpo_b" | "follower" => "jupiter",
        "saturn" | "saturno" => "saturno",
        "uranus" | "urano" => "urano",
        "neptune" | "neptuno" | "c" | "cuerpo_c" => "neptuno",
        "sat" | "sonda" => "tierra",
        other => other,
    }
}

/// Directorios candidatos. El primero existente gana al buscar.
pub fn directorios_texturas() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    // 1) Texturas propias de la app de escritorio (canónicas en AppEscritorio).
    let local = manifest.join("texturas");
    if local.is_dir() {
        dirs.push(local);
    }
    // 2) Espejo web del monorepo.
    let web = manifest.join("../web/public/texturas");
    if web.is_dir() {
        dirs.push(web);
    }
    // 3) Rutas relativas al cwd (si lanzas el binario desde la raíz del repo).
    for rel in [
        "aplicaciones/local/texturas",
        "aplicaciones/web/public/texturas",
        "texturas",
        "public/texturas",
    ] {
        let p = PathBuf::from(rel);
        if p.is_dir() && !dirs.iter().any(|d| same_dir(d, &p)) {
            dirs.push(p);
        }
    }
    dirs
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(aa), Ok(bb)) => aa == bb,
        _ => a == b,
    }
}

fn buscar_fichero(id: &str) -> Option<PathBuf> {
    let nombre = alias_textura(id);
    // JPG primero: son las texturas reales (GMAT/JPL). PNG legacy = placeholders.
    let exts = ["jpg", "jpeg", "png", "webp"];
    for dir in directorios_texturas() {
        for ext in exts {
            let p = dir.join(format!("{nombre}.{ext}"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Color de respaldo por id de cuerpo.
pub fn color_planeta(id: &str, indice: usize) -> Color32 {
    match alias_textura(id) {
        "sol" => Color32::from_rgb(255, 210, 80),
        "tierra" => Color32::from_rgb(70, 130, 220),
        "luna" => Color32::from_rgb(200, 200, 210),
        "marte" => Color32::from_rgb(200, 90, 50),
        "jupiter" => Color32::from_rgb(210, 170, 120),
        "saturno" => Color32::from_rgb(220, 200, 140),
        "venus" => Color32::from_rgb(230, 200, 150),
        "mercurio" => Color32::from_rgb(170, 160, 150),
        "urano" => Color32::from_rgb(140, 210, 220),
        "neptuno" => Color32::from_rgb(70, 100, 220),
        _ => {
            const COLORES: &[Color32] = &[
                Color32::from_rgb(255, 120, 80),
                Color32::from_rgb(80, 180, 255),
                Color32::from_rgb(140, 220, 120),
                Color32::from_rgb(240, 200, 90),
                Color32::from_rgb(200, 140, 255),
                Color32::from_rgb(90, 220, 200),
            ];
            COLORES[indice % COLORES.len()]
        }
    }
}

/// Heurística: rechaza los PNG placeholder antiguos (256×128 blob/rayas).
/// Sol/Urano de GMAT son casi uniformes pero a resolución ≥ 512 — se aceptan.
fn calidad_mapa_aceptable(rgba: &[u8], w: u32, h: u32, bytes_on_disk: usize) -> bool {
    if w < 128 || h < 64 || rgba.len() < (w as usize * h as usize * 4) {
        return false;
    }
    // Placeholders del repo eran exactamente 256×128 y < 20 KB.
    if w <= 256 && h <= 128 && bytes_on_disk < 20_000 {
        return false;
    }
    let mut hist = [0u32; 64];
    let step = ((w * h) / 4000).max(1);
    let mut i = 0usize;
    let total = (w * h) as usize;
    while i < total {
        let o = i * 4;
        let r = rgba[o] >> 6;
        let g = rgba[o + 1] >> 6;
        let b = rgba[o + 2] >> 6;
        let bin = ((r as usize) << 4) | ((g as usize) << 2) | (b as usize);
        hist[bin % 64] += 1;
        i += step as usize;
    }
    let ocupados = hist.iter().filter(|&&c| c > 0).count();
    // Mapas ricos (Tierra/Júpiter) o casi uniformes pero HD (Sol/Urano GMAT).
    ocupados >= 8 || (w >= 512 && h >= 256)
}

/// Proyecta un disco esférico muestreando un mapa equirectangular (lon/lat).
#[cfg(test)]
fn cargar_mapa_esfera(path: &Path) -> Result<ColorImage, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let img = image::load_from_memory(&bytes).map_err(|e| e.to_string())?.into_rgba8();
    let tw = img.width();
    let th = img.height();
    let raw = img.as_raw();
    if !calidad_mapa_aceptable(raw, tw, th, bytes.len()) {
        return Err(format!(
            "mapa de baja calidad / placeholder ({tw}x{th}, {} bytes)",
            bytes.len()
        ));
    }
    let tw_f = tw as f32;
    let th_f = th as f32;
    // Disco más denso → se nota el continente / bandas de Júpiter.
    let w = 256usize;
    let h = 256usize;
    let mut pixels = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let nx = (x as f32 / w as f32) * 2.0 - 1.0;
            let ny = (y as f32 / h as f32) * 2.0 - 1.0;
            let r2 = nx * nx + ny * ny;
            if r2 > 1.0 {
                pixels.push(Color32::TRANSPARENT);
                continue;
            }
            let nz = (1.0 - r2).sqrt();
            let lon = nx.atan2(nz);
            let lat = ny.asin();
            let u = ((lon / (2.0 * std::f32::consts::PI)) + 0.5).rem_euclid(1.0);
            let v = (0.5 - lat / std::f32::consts::PI).clamp(0.0, 1.0);
            let px = (u * (tw_f - 1.0)) as u32;
            let py = (v * (th_f - 1.0)) as u32;
            let p = img.get_pixel(px, py);
            // Luz direccional suave (izquierda-arriba).
            let luz = (0.38 + 0.72 * (0.55 * nz - 0.28 * nx + 0.32 * (-ny)).clamp(0.0, 1.0))
                .clamp(0.22, 1.0);
            let borde = ((1.0 - r2) * 8.0).clamp(0.0, 1.0);
            pixels.push(Color32::from_rgba_unmultiplied(
                (p[0] as f32 * luz) as u8,
                (p[1] as f32 * luz) as u8,
                (p[2] as f32 * luz) as u8,
                (p[3] as f32 * borde) as u8,
            ));
        }
    }
    Ok(ColorImage { size: [w, h], pixels })
}

fn aviso_dirs() {
    static UNA_VEZ: OnceLock<()> = OnceLock::new();
    UNA_VEZ.get_or_init(|| {
        let dirs = directorios_texturas();
        if dirs.is_empty() {
            eprintln!("aviso: no se encontró aplicaciones/local/texturas — se usará procedural");
        } else {
            eprintln!("texturas: buscando en {}", dirs[0].display());
            for (i, d) in dirs.iter().enumerate().skip(1) {
                eprintln!("texturas: fallback[{i}] {}", d.display());
            }
        }
    });
}

/// Mapa equirectangular decodificado y reducido a resolución rápida para rasterizar esferas.
#[derive(Clone)]
pub struct MapaEquirectangular {
    pub ancho: u32,
    pub alto: u32,
    /// Píxeles RGB intercalados (`ancho * alto * 3`).
    pub rgb: Vec<u8>,
}

/// Parámetros de orientación e iluminación para rasterizar un planeta en 3D/2D.
#[derive(Debug, Clone, Copy)]
pub struct ParametrosEsfera {
    /// Resolución del disco (`48`, `80`, `128`, `192`).
    pub tam_px: usize,
    /// Orientación de la cámara en el mundo.
    pub base_camara: BaseCamara,
    /// Ejes ortonormales del planeta `[eje_x, eje_y, eje_norte]` en mundo.
    pub ejes_planeta: [Vec3; 3],
    /// Dirección unitaria hacia el Sol desde el planeta (mundo).
    pub dir_sol_mundo: Vec3,
    /// `true` para la estrella central (brillo propio).
    pub es_emissive: bool,
    /// Ángulo actual de rotación propia (para caché).
    pub angulo_rad: f64,
}

#[derive(Clone, Copy)]
struct PixelDisco {
    idx: usize,
    nx: f32,
    ny: f32,
    nz: f32,
    borde_a: f32,
}

fn construir_lut_disco(tam: usize) -> Vec<PixelDisco> {
    let mut out = Vec::with_capacity(tam * tam);
    let inv = 1.0 / (tam as f32);
    for y in 0..tam {
        let ny = 1.0 - (y as f32 + 0.5) * inv * 2.0;
        for x in 0..tam {
            let nx = (x as f32 + 0.5) * inv * 2.0 - 1.0;
            let r2 = nx * nx + ny * ny;
            if r2 <= 1.0 {
                let nz = (1.0 - r2).sqrt();
                let borde_a = ((1.0 - r2) * 8.0).clamp(0.0, 1.0);
                out.push(PixelDisco { idx: y * tam + x, nx, ny, nz, borde_a });
            }
        }
    }
    out
}

fn lut_disco(tam: usize) -> &'static [PixelDisco] {
    static L48: OnceLock<Vec<PixelDisco>> = OnceLock::new();
    static L80: OnceLock<Vec<PixelDisco>> = OnceLock::new();
    static L128: OnceLock<Vec<PixelDisco>> = OnceLock::new();
    static L192: OnceLock<Vec<PixelDisco>> = OnceLock::new();
    match tam {
        0..=56 => L48.get_or_init(|| construir_lut_disco(48)),
        57..=100 => L80.get_or_init(|| construir_lut_disco(80)),
        101..=156 => L128.get_or_init(|| construir_lut_disco(128)),
        _ => L192.get_or_init(|| construir_lut_disco(192)),
    }
}

/// Elige el tamaño LOD del disco según el radio en píxeles en pantalla.
pub fn tam_lod_esfera(radio_px: f32) -> usize {
    let diam = radio_px * 2.0;
    if diam <= 36.0 {
        48
    } else if diam <= 78.0 {
        80
    } else if diam <= 140.0 {
        128
    } else {
        192
    }
}

fn cargar_mapa_equirectangular(path: &Path) -> Result<MapaEquirectangular, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let img = image::load_from_memory(&bytes).map_err(|e| e.to_string())?;
    let rgba = img.to_rgba8();
    if !calidad_mapa_aceptable(rgba.as_raw(), rgba.width(), rgba.height(), bytes.len()) {
        return Err(format!(
            "mapa de baja calidad / placeholder ({}x{}, {} bytes)",
            rgba.width(),
            rgba.height(),
            bytes.len()
        ));
    }
    let escalada = if rgba.width() > 512 || rgba.height() > 256 {
        image::imageops::resize(&rgba, 512, 256, image::imageops::FilterType::Triangle)
    } else {
        rgba
    };
    let ancho = escalada.width();
    let alto = escalada.height();
    let mut rgb = Vec::with_capacity((ancho * alto * 3) as usize);
    for p in escalada.pixels() {
        rgb.push(p[0]);
        rgb.push(p[1]);
        rgb.push(p[2]);
    }
    Ok(MapaEquirectangular { ancho, alto, rgb })
}

fn vec_f32(v: Vec3) -> [f32; 3] {
    [v.x as f32, v.y as f32, v.z as f32]
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Rasteriza una esfera iluminada con su mapa equirectangular (o procedural rotatorio).
pub fn rasterizar_esfera(
    mapa: Option<&MapaEquirectangular>,
    color_base: Color32,
    params: &ParametrosEsfera,
) -> ColorImage {
    let tam = tam_lod_esfera((params.tam_px as f32) * 0.5);
    let lut = lut_disco(tam);
    let mut pixels = vec![Color32::TRANSPARENT; tam * tam];

    let cam_r = vec_f32(params.base_camara.derecha);
    let cam_u = vec_f32(params.base_camara.arriba);
    let cam_f = vec_f32(params.base_camara.adelante);
    let ex = vec_f32(params.ejes_planeta[0]);
    let ey = vec_f32(params.ejes_planeta[1]);
    let ez = vec_f32(params.ejes_planeta[2]);
    let sol = vec_f32(params.dir_sol_mundo);

    for px in lut {
        let nm = [
            cam_r[0] * px.nx + cam_u[0] * px.ny - cam_f[0] * px.nz,
            cam_r[1] * px.nx + cam_u[1] * px.ny - cam_f[1] * px.nz,
            cam_r[2] * px.nx + cam_u[2] * px.ny - cam_f[2] * px.nz,
        ];
        let bx = dot3(nm, ex);
        let by = dot3(nm, ey);
        let bz = dot3(nm, ez).clamp(-1.0, 1.0);
        let lon = by.atan2(bx);
        let lat = bz.asin();

        let (r, g, b) = if let Some(m) = mapa {
            let u = (lon / TAU + 0.5).rem_euclid(1.0);
            let v = (0.5 - lat / PI).clamp(0.0, 1.0);
            let ix = ((u * (m.ancho.saturating_sub(1)) as f32).round() as u32).min(m.ancho - 1);
            let iy = ((v * (m.alto.saturating_sub(1)) as f32).round() as u32).min(m.alto - 1);
            let off = ((iy * m.ancho + ix) * 3) as usize;
            (m.rgb[off] as f32, m.rgb[off + 1] as f32, m.rgb[off + 2] as f32)
        } else {
            // Textura procedural con meridianos/bandas suaves para mostrar rotación visible.
            let banda = 0.85 + 0.15 * (lat * 6.0).sin() + 0.10 * (lon * 4.0).cos();
            (
                (color_base.r() as f32 * banda).clamp(0.0, 255.0),
                (color_base.g() as f32 * banda).clamp(0.0, 255.0),
                (color_base.b() as f32 * banda).clamp(0.0, 255.0),
            )
        };

        let luz = if params.es_emissive {
            (0.82 + 0.20 * px.nz).clamp(0.72, 1.0)
        } else {
            let dif = dot3(nm, sol).max(0.0);
            let fresnel = (1.0 - px.nz).powi(3) * 0.12;
            (0.24 + 0.82 * dif + fresnel).clamp(0.20, 1.05)
        };

        pixels[px.idx] = Color32::from_rgba_unmultiplied(
            (r * luz).min(255.0) as u8,
            (g * luz).min(255.0) as u8,
            (b * luz).min(255.0) as u8,
            (255.0 * px.borde_a) as u8,
        );
    }

    ColorImage { size: [tam, tam], pixels }
}

struct CacheEsfera {
    handle: TextureHandle,
    tam_px: usize,
    angulo_rad: f64,
    dir_cam: Vec3,
    dir_sol: Vec3,
}

/// Caché de texturas egui por id de cuerpo (incluye mapas 3D rotatorios).
pub struct CatalogoTexturas {
    mapas: HashMap<String, Option<MapaEquirectangular>>,
    esferas: HashMap<String, CacheEsfera>,
    /// Ids (alias) cargados desde mapa real.
    reales: HashMap<String, bool>,
}

impl CatalogoTexturas {
    pub fn nuevo() -> Self {
        Self { mapas: HashMap::new(), esferas: HashMap::new(), reales: HashMap::new() }
    }

    /// Limpia la caché de discos rotados (p. ej. al cambiar de escenario).
    pub fn limpiar_esferas(&mut self) {
        self.esferas.clear();
    }

    /// `(reales, total_en_caché)`.
    pub fn conteo(&self) -> (usize, usize) {
        let reales = self.reales.values().filter(|&&r| r).count();
        (reales, self.reales.len())
    }

    pub fn es_real(&self, id: &str) -> bool {
        self.reales.get(alias_textura(id)).copied().unwrap_or(false)
    }

    /// Rutas candidatas (para diagnóstico en HUD).
    pub fn ruta_de(&self, id: &str) -> Option<PathBuf> {
        buscar_fichero(id)
    }

    fn asegurar_mapa(&mut self, id: &str) -> &Option<MapaEquirectangular> {
        aviso_dirs();
        let clave = alias_textura(id).to_string();
        if !self.mapas.contains_key(&clave) {
            let (mapa, real) = match buscar_fichero(id) {
                Some(ruta) => match cargar_mapa_equirectangular(&ruta) {
                    Ok(m) => {
                        eprintln!("textura real: {} → {}", id, ruta.display());
                        (Some(m), true)
                    }
                    Err(err) => {
                        eprintln!("ERROR textura {}: {err} — fallback procedural", ruta.display());
                        (None, false)
                    }
                },
                None => (None, false),
            };
            self.reales.insert(clave.clone(), real);
            self.mapas.insert(clave.clone(), mapa);
        }
        &self.mapas[&clave]
    }

    /// Obtiene o actualiza el disco esférico rotado de un cuerpo para su vista actual.
    pub fn obtener_esfera_rotada(
        &mut self,
        ctx: &egui::Context,
        clave_instancia: &str,
        id: &str,
        indice: usize,
        params: &ParametrosEsfera,
    ) -> TextureHandle {
        let color_base = color_planeta(id, indice);
        let mapa = self.asegurar_mapa(id).clone();
        let tam = tam_lod_esfera((params.tam_px as f32) * 0.5);
        let dir_cam = params.base_camara.adelante;
        let dir_sol = params.dir_sol_mundo;

        if let Some(cache) = self.esferas.get_mut(clave_instancia) {
            let d_ang = (params.angulo_rad - cache.angulo_rad).abs();
            let d_cam = 1.0 - cache.dir_cam.punto(&dir_cam);
            let d_sol = 1.0 - cache.dir_sol.punto(&dir_sol);
            if cache.tam_px == tam && d_ang < 0.008 && d_cam < 0.0005 && d_sol < 0.001 {
                return cache.handle.clone();
            }
            let img = rasterizar_esfera(mapa.as_ref(), color_base, params);
            cache.handle.set(img, TextureOptions::LINEAR);
            cache.tam_px = tam;
            cache.angulo_rad = params.angulo_rad;
            cache.dir_cam = dir_cam;
            cache.dir_sol = dir_sol;
            return cache.handle.clone();
        }

        let img = rasterizar_esfera(mapa.as_ref(), color_base, params);
        let handle =
            ctx.load_texture(format!("esfera-{clave_instancia}"), img, TextureOptions::LINEAR);
        self.esferas.insert(
            clave_instancia.to_string(),
            CacheEsfera {
                handle: handle.clone(),
                tam_px: tam,
                angulo_rad: params.angulo_rad,
                dir_cam,
                dir_sol,
            },
        );
        handle
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::RgbaImage;

    #[test]
    fn encuentra_texturas_locales() {
        let dirs = directorios_texturas();
        assert!(!dirs.is_empty(), "debe existir aplicaciones/local/texturas");
        for id in ["tierra", "marte", "jupiter", "luna", "sol"] {
            let ruta = buscar_fichero(id).unwrap_or_else(|| panic!("falta textura para {id}"));
            assert!(ruta.is_file(), "{id} → {}", ruta.display());
            let meta = std::fs::metadata(&ruta).unwrap();
            // Placeholders viejos eran < 20 KB; mapas reales ≥ ~3 KB (sol/urano) o >> 20 KB.
            assert!(meta.len() > 2_000, "{id} demasiado pequeño ({})", meta.len());
        }
    }

    #[test]
    fn tierra_y_jupiter_no_son_placeholders() {
        for id in ["tierra", "jupiter", "marte"] {
            let ruta = buscar_fichero(id).expect(id);
            let bytes = std::fs::read(&ruta).unwrap();
            let img = image::load_from_memory(&bytes).unwrap().into_rgba8();
            assert!(
                calidad_mapa_aceptable(img.as_raw(), img.width(), img.height(), bytes.len()),
                "{id} no pasa el umbral de calidad real ({})",
                ruta.display()
            );
        }
    }

    #[test]
    fn proyecta_disco_esfera_y_escribe_preview() {
        let ruta = buscar_fichero("tierra").expect("tierra");
        let img = cargar_mapa_esfera(&ruta).expect("cargar tierra");
        assert_eq!(img.size, [256, 256]);
        // Debe haber píxeles opacos (el disco) y transparentes (esquinas).
        let opacos = img.pixels.iter().filter(|p| p.a() > 200).count();
        let trans = img.pixels.iter().filter(|p| p.a() == 0).count();
        assert!(opacos > 10_000, "disco demasiado vacío ({opacos})");
        assert!(trans > 5_000, "debe haber transparencia fuera del disco ({trans})");

        // Preview PNG para inspección visual en CI/local.
        let mut rgba = RgbaImage::new(256, 256);
        for y in 0..256u32 {
            for x in 0..256u32 {
                let p = img.pixels[(y as usize) * 256 + (x as usize)];
                rgba.put_pixel(x, y, image::Rgba([p.r(), p.g(), p.b(), p.a()]));
            }
        }
        let out =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("texturas/_preview_tierra_esfera.png");
        rgba.save(&out).expect("guardar preview");
        assert!(out.is_file());
        // Muestrear centro: Blue Marble no es un azul plano único.
        let centro = img.pixels[128 * 256 + 128];
        assert!(centro.a() > 200);
    }

    #[test]
    fn esfera_rotada_cambia_al_girar_y_respeta_inclinacion() {
        let ruta = buscar_fichero("tierra").expect("tierra");
        let mapa = cargar_mapa_equirectangular(&ruta).expect("mapa tierra");
        let base = BaseCamara {
            ojo: Vec3::new(0.0, -10.0, 0.0),
            derecha: Vec3::new(1.0, 0.0, 0.0),
            arriba: Vec3::new(0.0, 0.0, 1.0),
            adelante: Vec3::new(0.0, 1.0, 0.0),
        };
        let p0 = ParametrosEsfera {
            tam_px: 80,
            base_camara: base,
            ejes_planeta: crate::planetas::base_axial_planeta(23.44, 0.0),
            dir_sol_mundo: Vec3::new(0.0, -1.0, 0.2)
                .normalizar()
                .unwrap_or(Vec3::new(0.0, -1.0, 0.0)),
            es_emissive: false,
            angulo_rad: 0.0,
        };
        let mut p1 = p0;
        p1.ejes_planeta = crate::planetas::base_axial_planeta(23.44, 1.4);
        p1.angulo_rad = 1.4;

        let img0 = rasterizar_esfera(Some(&mapa), Color32::WHITE, &p0);
        let img1 = rasterizar_esfera(Some(&mapa), Color32::WHITE, &p1);
        let diff_rot = img0.pixels.iter().zip(img1.pixels.iter()).filter(|(a, b)| a != b).count();
        assert!(diff_rot > 500, "la rotación debe desplazar la textura visible ({diff_rot})");

        let mut p_tilt = p0;
        p_tilt.ejes_planeta = crate::planetas::base_axial_planeta(97.77, 0.0);
        let img_tilt = rasterizar_esfera(Some(&mapa), Color32::WHITE, &p_tilt);
        let diff_tilt =
            img0.pixels.iter().zip(img_tilt.pixels.iter()).filter(|(a, b)| a != b).count();
        assert!(diff_tilt > 500, "la inclinación axial debe cambiar la orientación ({diff_tilt})");
    }
}
