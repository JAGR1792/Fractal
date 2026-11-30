# Paralelismo local en Fractal

## 1. Diseño con feature opcional `paralelo`

Para mantener el motor puro (`fractal-fisica`) libre de dependencias obligatorias (ADR-0001) y preservar la compilación nativa/WASM sin hilos, el paralelismo multi-hilo con `rayon` se expone detrás de la feature opcional `paralelo` (`default = []`):

- **`codigo/fisica` (`fractal-fisica`):**
  - `calcular_aceleraciones_paralelo(&[Cuerpo])` y `calcular_aceleraciones_rango(&[Cuerpo], inicio, fin)` en `src/gravedad.rs`.
  - `calcular_aceleraciones_modelo_paralelo(&[Cuerpo], &ModeloFuerzas)` en `src/fuerzas.rs`.
  - `paso_velocity_verlet_paralelo` y `paso_con_modelo_paralelo` en `src/integrador.rs`.
  - `detectar_pares_colision_paralelo` y `resolver_colisiones_paralelo` en `src/colision.rs`.
  - Si `paralelo` está desactivada, todas las variantes `_paralelo` delegan automáticamente en su equivalente secuencial.
- **`codigo/renderizado` (`fractal-renderizado`):**
  - `filtrar_visibles_paralelo` (`src/culling.rs`) e `interpolar_posiciones_paralelo` (`src/interpolador.rs`).
  - La feature `paralelo` permanece desactivada por defecto porque en navegador (`wasm32-unknown-unknown`), `rayon` requiere `wasm-bindgen-rayon` y `SharedArrayBuffer`.
- **`aplicaciones/local` (`fractal-local`):**
  - `src/motor_hilo.rs` mueve los subpasos de física de la simulación en vivo a un hilo de fondo persistente con canales `std::sync::mpsc`, respetando `PRESUPUESTO_FISICA_FRAME` (8 ms) e invalidando lotes obsoletos por generación ante ediciones manuales o cambios de escenario.

## 2. Determinismo numérico

La suma de punto flotante `f64` no es asociativa. Para garantizar equivalencia bit a bit (o dentro de `1e-9` en escenarios completos) frente al motor secuencial:

1. Cada hilo calcula únicamente cuerpos completos `i` asignados por índice.
2. Para un cuerpo `i`, la función `aceleracion_cuerpo` suma todas las interacciones `j = 0..N` siempre en orden ascendente fijo.
3. En colisiones, `detectar_pares_colision_paralelo` ordena lexicográficamente los pares detectados antes de aplicar la mutación secuencialmente.

## 3. Benchmarks medidos (Criterion, perfil `release`)

Medición ejecutada en Windows sobre una CPU con **12 hilos lógicos** mediante:

```bash
cargo bench -p fractal-fisica --bench rendimiento --features paralelo -- aceleraciones_n_ --warm-up-time 1 --measurement-time 2
```

| Cuerpos ($N$) | Secuencial (estimado) | Paralelo (estimado) | Speedup ($T_{\text{seq}}/T_{\text{par}}$) | Eficiencia ($S / 12$) |
|---:|---:|---:|---:|---:|
| 10 | 669.02 ns | 23.227 µs | 0.03x | 0.2% |
| 100 | 60.191 µs | 83.012 µs | 0.73x | 6.0% |
| 1000 | 6.0943 ms | 1.1638 ms | 5.24x | 43.6% |
| 5000 | 157.47 ms | 24.602 ms | 6.40x | 53.3% |

### Punto de cruce y conclusiones

- Para sistemas pequeños ($N \le 100$, como el Sistema Solar con 9 cuerpos), la versión secuencial es más rápida porque el trabajo `O(N²)` toma decenas de microsegundos y el despacho del pool de hilos introduce ~20–25 µs de latencia fija.
- El **punto de cruce** donde el modo paralelo supera al secuencial en esta máquina de 12 hilos lógicos se sitúa entre **$N = 100$ y $N = 1000$** (alrededor de ~150–250 cuerpos).
- A partir de $N = 1000$–$5000$, el speedup alcanza **5.24x–6.40x** (53.3% de eficiencia sobre 12 hilos lógicos), limitado principalmente por ancho de banda de memoria y compartición de núcleos SMT.
