//! CLI para ejecutar simulaciones N-cuerpos distribuidas en múltiples procesos TCP.

use fractal_cluster::coordinador::{
    ConfigCluster, ejecutar_cluster_local, ejecutar_coordinador_en_listener,
};
use fractal_cluster::io::{cargar_escenario_json, exportar_csv, exportar_json, generar_sistema_n};
use fractal_cluster::nodo::ejecutar_trabajador;
use std::env;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Modo {
    Local,
    Coordinador,
    Trabajador,
}

struct OpcionesCli {
    modo: Modo,
    nodos: usize,
    escenario: Option<PathBuf>,
    generar_n: usize,
    pasos: usize,
    dt: Option<f64>,
    salida: Option<PathBuf>,
    puerto: u16,
    coordinador: String,
    rango: Option<usize>,
    total_nodos: Option<usize>,
    timeout_s: f64,
}

impl Default for OpcionesCli {
    fn default() -> Self {
        Self {
            modo: Modo::Local,
            nodos: 2,
            escenario: None,
            generar_n: 32,
            pasos: 100,
            dt: None,
            salida: None,
            puerto: 7878,
            coordinador: "127.0.0.1:7878".into(),
            rango: None,
            total_nodos: None,
            timeout_s: 15.0,
        }
    }
}

fn imprimir_ayuda() {
    println!(
        "fractal-cluster — Simulación N-cuerpos distribuida por TCP\n\
         USO:\n\
         \tfractal-cluster [OPCIONES]\n\n\
         OPCIONES:\n\
         \t--nodos <P>           Número de procesos trabajadores (defecto: 2)\n\
         \t--escenario <RUTA>    Escenario JSON (datos/escenarios/*.json)\n\
         \t--generar-n <N>       Sistema sintético de N cuerpos si no se pasa --escenario\n\
         \t--pasos <K>           Pasos a simular (defecto: 100)\n\
         \t--dt <SEG>            Paso temporal en segundos (defecto: del escenario o 3600)\n\
         \t--salida <RUTA>       Exportar resultados (.csv o .json)\n\
         \t--modo <M>            local (defecto) | coordinador | trabajador\n\
         \t--puerto <PORT>       Puerto TCP en modo coordinador (defecto: 7878)\n\
         \t--coordinador <DIR>   Dirección host:puerto en modo trabajador\n\
         \t--rango <R>           Rango esperado en modo trabajador\n\
         \t--total-nodos <P>     Total de nodos esperado en modo trabajador\n\
         \t--timeout-s <SEG>     Timeout de red en segundos (defecto: 15)\n\
         \t--ayuda               Muestra esta ayuda"
    );
}

fn siguiente_valor(args: &[String], i: &mut usize, flag: &str) -> Result<String, String> {
    *i += 1;
    args.get(*i).cloned().ok_or_else(|| format!("falta el valor para {flag}"))
}

fn parsear_args(args: &[String]) -> Result<Option<OpcionesCli>, String> {
    let mut opts = OpcionesCli::default();
    let mut i = 1;
    while i < args.len() {
        let flag = args[i].as_str();
        match flag {
            "--ayuda" | "-h" | "--help" => return Ok(None),
            "--nodos" => opts.nodos = parsear_num(&siguiente_valor(args, &mut i, flag)?, flag)?,
            "--escenario" => {
                opts.escenario = Some(PathBuf::from(siguiente_valor(args, &mut i, flag)?))
            }
            "--generar-n" => {
                opts.generar_n = parsear_num(&siguiente_valor(args, &mut i, flag)?, flag)?
            }
            "--pasos" => opts.pasos = parsear_num(&siguiente_valor(args, &mut i, flag)?, flag)?,
            "--dt" => opts.dt = Some(parsear_num(&siguiente_valor(args, &mut i, flag)?, flag)?),
            "--salida" => opts.salida = Some(PathBuf::from(siguiente_valor(args, &mut i, flag)?)),
            "--puerto" => opts.puerto = parsear_num(&siguiente_valor(args, &mut i, flag)?, flag)?,
            "--coordinador" => opts.coordinador = siguiente_valor(args, &mut i, flag)?,
            "--rango" => {
                opts.rango = Some(parsear_num(&siguiente_valor(args, &mut i, flag)?, flag)?)
            }
            "--total-nodos" => {
                opts.total_nodos = Some(parsear_num(&siguiente_valor(args, &mut i, flag)?, flag)?)
            }
            "--timeout-s" => {
                opts.timeout_s = parsear_num(&siguiente_valor(args, &mut i, flag)?, flag)?
            }
            "--modo" => {
                let m = siguiente_valor(args, &mut i, flag)?;
                opts.modo = match m.as_str() {
                    "local" => Modo::Local,
                    "coordinador" => Modo::Coordinador,
                    "trabajador" => Modo::Trabajador,
                    _ => return Err(format!("modo desconocido '{m}'")),
                };
            }
            otro => return Err(format!("argumento desconocido '{otro}' (usa --ayuda)")),
        }
        i += 1;
    }
    Ok(Some(opts))
}

fn parsear_num<T: std::str::FromStr>(texto: &str, flag: &str) -> Result<T, String> {
    texto.parse::<T>().map_err(|_| format!("valor inválido '{texto}' para {flag}"))
}

fn ejecutar(opts: OpcionesCli) -> Result<(), String> {
    let timeout = Duration::from_secs_f64(opts.timeout_s.max(0.2));
    if opts.modo == Modo::Trabajador {
        return ejecutar_trabajador(&opts.coordinador, opts.rango, opts.total_nodos, timeout);
    }

    let (cuerpos, dt_esc) = match &opts.escenario {
        Some(ruta) => cargar_escenario_json(ruta)?,
        None => (generar_sistema_n(opts.generar_n), None),
    };
    let dt = opts.dt.or(dt_esc).unwrap_or(3600.0);
    let cfg = ConfigCluster { nodos: opts.nodos, pasos: opts.pasos, dt, timeout };

    let res = match opts.modo {
        Modo::Local => {
            let exe = env::current_exe().map_err(|e| format!("no se ubicó ejecutable: {e}"))?;
            ejecutar_cluster_local(&cuerpos, &cfg, Some(&exe))?
        }
        Modo::Coordinador => {
            let dir = format!("0.0.0.0:{}", opts.puerto);
            let listener = TcpListener::bind(&dir)
                .map_err(|e| format!("no se pudo escuchar en {dir}: {e}"))?;
            println!("Coordinador escuchando en {dir} esperando {} nodos...", cfg.nodos);
            let _ = std::io::Write::flush(&mut std::io::stdout());
            ejecutar_coordinador_en_listener(&listener, &cuerpos, &cfg)?
        }
        Modo::Trabajador => unreachable!(),
    };

    let deriva = if res.energia_inicial.abs() > 1e-12 {
        (res.energia_final - res.energia_inicial).abs() / res.energia_inicial.abs()
    } else {
        0.0
    };
    println!(
        "Simulación distribuida completada: nodos={}, cuerpos={}, pasos={}, dt={} s, tiempo_reloj={:.2} ms, deriva_energia={:.3e}",
        cfg.nodos,
        cuerpos.len(),
        cfg.pasos,
        cfg.dt,
        res.duracion_ms,
        deriva
    );

    if let Some(salida) = &opts.salida {
        let es_json = salida
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("json"));
        if es_json {
            exportar_json(salida, &res.historial, cfg.dt)?;
        } else {
            exportar_csv(salida, &res.historial)?;
        }
        println!("Trayectorias exportadas en {}", salida.display());
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let opts = match parsear_args(&args) {
        Ok(Some(o)) => o,
        Ok(None) => {
            imprimir_ayuda();
            return;
        }
        Err(e) => {
            eprintln!("Error: {e}");
            process::exit(2);
        }
    };
    if let Err(e) = ejecutar(opts) {
        eprintln!("Error de ejecución: {e}");
        process::exit(1);
    }
}
