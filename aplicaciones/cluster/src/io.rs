//! Carga de escenarios JSON y exportación de resultados CSV/JSON en unidades SI.

use fractal_fisica::prelude::*;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Deserialize)]
struct EscenarioArchivo {
    cuerpos: Vec<CuerpoArchivo>,
    #[serde(default)]
    parametros: Option<ParametrosArchivo>,
}

#[derive(Debug, Deserialize)]
struct ParametrosArchivo {
    dt: Option<f64>,
}

#[derive(Debug, Deserialize, Serialize)]
struct CuerpoArchivo {
    id: String,
    nombre: String,
    masa: f64,
    radio: f64,
    posicion: [f64; 3],
    velocidad: [f64; 3],
}

#[derive(Debug, Serialize)]
struct EscenarioSalida<'a> {
    id: &'a str,
    nombre: &'a str,
    unidades: UnidadesSalida<'a>,
    cuerpos: Vec<CuerpoArchivo>,
    parametros: ParametrosSalida,
}

#[derive(Debug, Serialize)]
struct UnidadesSalida<'a> {
    masa: &'a str,
    distancia: &'a str,
    tiempo: &'a str,
}

#[derive(Debug, Serialize)]
struct ParametrosSalida {
    dt: f64,
    pasos: usize,
    tiempo_final: f64,
}

/// Carga cuerpos y `dt` sugerido desde un archivo JSON compatible con `datos/escenarios/`.
pub fn cargar_escenario_json(ruta: &Path) -> Result<(Vec<Cuerpo>, Option<f64>), String> {
    let texto = fs::read_to_string(ruta)
        .map_err(|e| format!("no se pudo leer escenario '{}': {e}", ruta.display()))?;
    let parsed: EscenarioArchivo = serde_json::from_str(&texto)
        .map_err(|e| format!("JSON inválido en '{}': {e}", ruta.display()))?;
    if parsed.cuerpos.is_empty() {
        return Err(format!("el escenario '{}' no contiene cuerpos", ruta.display()));
    }
    let cuerpos = parsed
        .cuerpos
        .into_iter()
        .map(|c| {
            Cuerpo::nuevo(
                &c.id,
                &c.nombre,
                c.masa,
                c.radio,
                Vec3::new(c.posicion[0], c.posicion[1], c.posicion[2]),
                Vec3::new(c.velocidad[0], c.velocidad[1], c.velocidad[2]),
            )
        })
        .collect();
    let dt = parsed.parametros.and_then(|p| p.dt);
    Ok((cuerpos, dt))
}

/// Genera un sistema sintético determinista de `n` cuerpos en unidades SI.
pub fn generar_sistema_n(n: usize) -> Vec<Cuerpo> {
    if n == 0 {
        return Vec::new();
    }
    let mut cuerpos = Vec::with_capacity(n);
    cuerpos.push(Cuerpo::nuevo("sol", "Sol", MASA_SOL, RADIO_SOL, Vec3::cero(), Vec3::cero()));
    for i in 1..n {
        let ang = (i as f64) * 0.618_033_988_75 * std::f64::consts::TAU;
        let r = UA * (0.4 + (i as f64) * 0.08);
        let z = ((i % 7) as f64 - 3.0) * 1.0e9;
        let v_circ = (G * MASA_SOL / r).sqrt();
        let masa = 1.0e24 * (1.0 + (i % 9) as f64 * 0.5);
        cuerpos.push(Cuerpo::nuevo(
            &format!("cuerpo_{i}"),
            &format!("Cuerpo {i}"),
            masa,
            6.0e6,
            Vec3::new(r * ang.cos(), r * ang.sin(), z),
            Vec3::new(-v_circ * ang.sin(), v_circ * ang.cos(), 0.0),
        ));
    }
    cuerpos
}

/// Exporta el historial de trayectorias a formato CSV en unidades SI.
pub fn exportar_csv(ruta: &Path, historial: &[Estado]) -> Result<(), String> {
    if let Some(padre) = ruta.parent()
        && !padre.as_os_str().is_empty()
    {
        fs::create_dir_all(padre)
            .map_err(|e| format!("no se pudo crear directorio '{}': {e}", padre.display()))?;
    }
    let mut out =
        String::from("paso,tiempo_s,cuerpo_id,nombre,masa_kg,x_m,y_m,z_m,vx_mps,vy_mps,vz_mps\n");
    for (paso, estado) in historial.iter().enumerate() {
        for c in &estado.cuerpos {
            out.push_str(&format!(
                "{paso},{:.6},{},{},{:.6e},{:.9e},{:.9e},{:.9e},{:.9e},{:.9e},{:.9e}\n",
                estado.tiempo,
                c.id,
                c.nombre.replace(',', " "),
                c.masa,
                c.posicion.x,
                c.posicion.y,
                c.posicion.z,
                c.velocidad.x,
                c.velocidad.y,
                c.velocidad.z
            ));
        }
    }
    fs::write(ruta, out).map_err(|e| format!("no se pudo escribir CSV '{}': {e}", ruta.display()))
}

/// Exporta el estado final en JSON compatible con el formato de `datos/escenarios/`.
pub fn exportar_json(ruta: &Path, historial: &[Estado], dt: f64) -> Result<(), String> {
    let ultimo = historial.last().ok_or_else(|| "historial vacío al exportar JSON".to_string())?;
    if let Some(padre) = ruta.parent()
        && !padre.as_os_str().is_empty()
    {
        fs::create_dir_all(padre)
            .map_err(|e| format!("no se pudo crear directorio '{}': {e}", padre.display()))?;
    }
    let salida = EscenarioSalida {
        id: "cluster_resultado",
        nombre: "Resultado de simulación distribuida Fractal",
        unidades: UnidadesSalida { masa: "kg", distancia: "m", tiempo: "s" },
        cuerpos: ultimo
            .cuerpos
            .iter()
            .map(|c| CuerpoArchivo {
                id: c.id.clone(),
                nombre: c.nombre.clone(),
                masa: c.masa,
                radio: c.radio,
                posicion: [c.posicion.x, c.posicion.y, c.posicion.z],
                velocidad: [c.velocidad.x, c.velocidad.y, c.velocidad.z],
            })
            .collect(),
        parametros: ParametrosSalida {
            dt,
            pasos: historial.len().saturating_sub(1),
            tiempo_final: ultimo.tiempo,
        },
    };
    let json = serde_json::to_string_pretty(&salida)
        .map_err(|e| format!("error serializando JSON: {e}"))?;
    fs::write(ruta, json).map_err(|e| format!("no se pudo escribir JSON '{}': {e}", ruta.display()))
}
