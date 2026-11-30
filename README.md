# Fractal

Simulador orbital (escritorio + web).

## Características

- **Física newtoniana** con Velocity Verlet / RK4, capas Newton+J₂, burns y Hohmann
- **App de escritorio** (`aplicaciones/local`, rama **`AppEscritorio`**) — egui, texturas reales, panel misión
- **Visualización web** con doble renderizador: ULTRA (WebGPU) y LITE (WebGL2)
- **Código y documentación en español**
- **Tests científicos** que validan la física contra soluciones analíticas

## Arranque rápido (escritorio)

```bash
git checkout AppEscritorio
cargo run -p fractal-local
```

Detalle: [`aplicaciones/local/README.md`](aplicaciones/local/README.md). Texturas reales en
`aplicaciones/local/texturas/` (no uses los PNG placeholder antiguos).

## Paralelismo y cluster

El motor físico (`fractal-fisica`), el renderizado (`fractal-renderizado`) y la app local
(`fractal-local`) mantienen la ejecución secuencial por defecto (compatible con WASM) y habilitan
paralelismo multi-hilo con `rayon` mediante la feature opcional `paralelo`. Además,
`aplicaciones/cluster` (`fractal-cluster`) ejecuta simulaciones N-cuerpos distribuidas entre
múltiples procesos por TCP.

```bash
# Tests sin features (default / WASM) y con paralelismo multi-hilo
cargo test --workspace
cargo test --workspace --all-features

# App de escritorio con motor físico paralelo en hilo de fondo
cargo run --release -p fractal-local --features paralelo

# Benchmarks comparativos secuencial vs paralelo
cargo bench -p fractal-fisica --features paralelo

# Cluster distribuido multi-proceso por TCP (4 nodos locales)
cargo run --release -p fractal-cluster -- --nodos 4 --escenario datos/escenarios/sistema_solar.json --pasos 100 --dt 3600
```

Más detalles en [`documentacion/cientifico/paralelismo.md`](documentacion/cientifico/paralelismo.md)
y [`documentacion/arquitectura/cluster.md`](documentacion/arquitectura/cluster.md).

### Cluster en VMs lab-A / lab-B

Host = coordinador; VMs VirtualBox host-only = trabajadores. Guía para agentes y operación:

[`tools/README.md`](tools/README.md)

```powershell
python tools/cluster_vms.py status
python tools/cluster_vms.py demo --generar-n 500 --pasos 50
```

## Estructura del proyecto

```
Fractal/
├── codigo/
│   ├── fisica/          ← Motor gravitacional (+ fuerzas, maniobras, orbital)
│   └── renderizado/     ← Interpolación / culling (WASM para ULTRA)
├── aplicaciones/
│   ├── cluster/         ← Cluster distribuido multi-proceso por TCP
│   ├── local/           ← App escritorio egui (rama AppEscritorio)
│   │   └── texturas/    ← Mapas planetarios reales (JPEG)
│   └── web/             ← Frontend Vue 3 + TypeScript + Vite
├── datos/escenarios/    ← Escenarios JSON
├── documentacion/       ← ADRs y docs científicos
├── CONTRIBUTING.md
├── clippy.toml
└── rustfmt.toml
```



## Cómo contribuir

Lee [CONTRIBUTING.md](CONTRIBUTING.md) para entender cómo está organizado el proyecto y qué estándares de código aplicamos.

## Licencia

MIT — ver [LICENSE](LICENSE).
