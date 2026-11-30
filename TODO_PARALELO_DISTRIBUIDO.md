# TODO — Computación paralela y distribuida (requisito obligatorio)

> **Estado actual (implementado y verificado):**
> - **Paralelismo local (`paralelo`):** `codigo/fisica`, `codigo/renderizado` y `aplicaciones/local` implementan paralelismo multi-hilo opcional con `rayon` (`--features paralelo`) manteniendo compatibilidad por defecto/WASM y determinismo numérico. `aplicaciones/local` ejecuta los subpasos de física en un hilo de fondo (`motor_hilo.rs`).
> - **Distribuido multi-proceso (`aplicaciones/cluster`):** `fractal-cluster` ejecuta simulaciones N-cuerpos distribuidas entre `P` procesos por TCP con Velocity Verlet en dos fases y exportación CSV/JSON.
> - **Opcional futuro:** La sección **G (CUDA / GPU compute)** queda sin implementar como mejora opcional futura (ver G5).

## 0. Resumen del alcance cubierto

- **Hilos/paralelismo:** `calcular_aceleraciones_paralelo` (`gravedad.rs`), `calcular_aceleraciones_modelo_paralelo` (`fuerzas.rs`), `paso_con_modelo_paralelo` (`integrador.rs`), `resolver_colisiones_paralelo` (`colision.rs`), `filtrar_visibles_paralelo` / `interpolar_posiciones_paralelo` (`codigo/renderizado`), e hilo de fondo `MotorHilo` (`aplicaciones/local`).
- **Distribuido/clusters:** crate `aplicaciones/cluster` (`fractal-cluster`) con coordinador + trabajadores TCP, particionado contiguo y equivalencia exacta contra `fractal-fisica`.
- **Benchmarks:** `codigo/fisica/benches/rendimiento.rs` compara secuencial vs paralelo para `N = 10, 100, 1000, 5000` (resultados en `documentacion/cientifico/paralelismo.md`).

## A. Paralelismo local (hilos) — prioridad alta

### A1. Diseño de API sin romper el motor puro

- [x] Mantener `fractal-fisica` sin dependencias obligatorias nuevas (ADR-0001).
- [x] Añadir una **feature opcional** `paralelo` en `codigo/fisica/Cargo.toml`:
  ```toml
  [features]
  default = []
  paralelo = ["dep:rayon"]
  [dependencies]
  rayon = { version = "1", optional = true }
  ```
- [x] Exponer dos entry points explícitos:
  - `calcular_aceleraciones(&[Cuerpo])` (secuencial, comportamiento actual, siempre disponible)
  - `calcular_aceleraciones_paralelo(&[Cuerpo])` (paralela con feature `paralelo`)
- [x] Decidir política de fallback: si la feature está desactivada, el paralelo delega al
  secuencial.

### A2. Paralelizar el cálculo de fuerzas

- [x] En `codigo/fisica/src/gravedad.rs`, paralelizar el bucle externo con `rayon`:
  `(0..cuerpos.len()).into_par_iter().map(|i| aceleracion_cuerpo(cuerpos, i)).collect()`.
- [x] Alternativa evaluada: se optó por `rayon` como dependencia opcional tras la feature `paralelo` (evitando pool manual con `std::thread` y preservando `default = []` sin dependencias extra).
- [x] Garantizar **determinismo numérico**: la suma de contribuciones se realiza en orden
  fijo (`j = 0..N`) dentro de `aceleracion_cuerpo` para que los tests de energía/momentum
  pasen exactamente.
- [x] Añadir tests de equivalencia secuencial vs paralelo con tolerancia `1e-9` en
  `aceleraciones` y energía total.

### A3. Paralelizar el resto del pipeline

- [x] `codigo/fisica/src/colision.rs`: detección de colisiones en paralelo (`detectar_pares_colision_paralelo` y `resolver_colisiones_paralelo`) ordenando los pares antes de mutar secuencialmente.
- [x] `codigo/fisica/src/integrador.rs`: `paso_velocity_verlet_paralelo` y `paso_con_modelo_paralelo` paralelizan la evaluación de fuerzas sin estado compartido mutable.
- [x] `codigo/renderizado` (`culling.rs` / `interpolador.rs`): `filtrar_visibles_paralelo` e `interpolar_posiciones_paralelo` con feature opcional `paralelo`; compatibilidad WASM documentada en `lib.rs`.
- [x] App local: subpasos de física desacoplados a hilo de fondo (`aplicaciones/local/src/motor_hilo.rs`) manteniendo `PRESUPUESTO_FISICA_FRAME`.

### A4. Medición y validación

- [x] Extender `codigo/fisica/benches/rendimiento.rs` con variantes `_paralelo` (`secuencial` vs `paralelo`) para N = 10, 100, 1000, 5000 cuerpos.
- [x] Documentar en `documentacion/cientifico/paralelismo.md` los resultados (speedup, eficiencia,
  punto de cruce donde paralelo gana al secuencial).
- [x] Añadir CI que compile y testee por defecto y con `--all-features` (`.github/workflows/ci.yml`).

## B. Distribuido (clusters) — prioridad media

### B1. Alcance mínimo viable

- [x] Definir un **MVP de cluster local**: varios procesos en la misma máquina (o VMs)
  comunicándose por TCP (`aplicaciones/cluster`).
- [x] Crear un nuevo crate/binario (`aplicaciones/cluster` / `fractal-cluster`) que **no**
  toca el motor puro: reutiliza `fractal-fisica` como biblioteca.
- [x] Elegir mecanismo de comunicación:
  - Elegido: sockets TCP con framing `u32` + `serde_json` (100% portable en Windows/Linux sin OpenMPI/MS-MPI).

### B2. Algoritmo distribuido

- [x] Particionar cuerpos por rango de índices entre `P` nodos (`particionar_rango`, bloque contiguo).
- [x] Cada nodo calcula fuerzas locales y remotas de su partición mediante `calcular_aceleraciones_rango`.
- [x] Protocolo por paso (Velocity Verlet en 2 fases):
  1. Coordinador difunde estado global (`FasePosiciones`).
  2. Cada nodo calcula `a0`, integra posiciones locales y responde `PosicionesParciales`.
  3. Coordinador difunde posiciones actualizadas (`FaseVelocidades`); cada nodo calcula `a1`, integra velocidades y responde `CuerposParciales`.
- [x] Coordinador (rank 0) ensambla el estado global y lo exporta en JSON/CSV.
- [x] Tolerancia a fallos básica: timeouts configurables en socket y sondeo de aceptación con error claro.

### B3. Interfaz y operación

- [x] CLI con parámetros: `--nodos`, `--escenario`, `--pasos`, `--dt`, `--salida` (además de `--generar-n`, `--modo`, `--puerto`, `--coordinador`, `--timeout-s`).
- [x] Documentar cómo lanzar en Windows (PowerShell) y Linux (bash) en `documentacion/arquitectura/cluster.md`.
- [x] Exportar trayectorias en CSV y en JSON compatible con `datos/escenarios`.

### B4. Validación distribuida

- [x] Test: resultado de N pasos en 1 nodo == resultado en P nodos y secuencial (tolerancia `1e-9`).
- [x] Test de escalabilidad (`escalabilidad_y_exportacion_csv_json`): mide tiempo vs P = 1, 2, 4 y exporta CSV/JSON.
- [x] Documentar limitaciones (overhead de comunicación TCP, tamaño mínimo de problema) en `documentacion/arquitectura/cluster.md`.

## C. Restricciones y compatibilidad

- [x] No romper `cargo test` sin features ni en WASM.
- [x] Mantener nombres/comentarios en español (ADR-0004).
- [x] Mantener unidades SI (ADR-0003).
- [x] Evitar `unwrap()`/`panic!` en bibliotecas; propagar `Result`.
- [x] En Windows: compila sin toolchains externos (sin MPI nativo obligatorio).

## D. Criterios de aceptación (definition of done)

- [x] Existe versión paralela del cálculo de fuerzas con tests de equivalencia y benchmark de speedup.
- [x] Existe modo distribuido (multi-proceso TCP) documentado y reproducible en Windows y Linux.
- [x] `cargo test --workspace` y `cargo test --workspace --all-features` pasan.
- [x] Documentación actualizada (`README.md` + `documentacion/`).

## E. Archivos creados/modificados

- [x] `codigo/fisica/Cargo.toml` (feature `paralelo`)
- [x] `codigo/fisica/src/gravedad.rs`, `fuerzas.rs`, `integrador.rs`, `colision.rs`, `lib.rs`
- [x] `codigo/fisica/benches/rendimiento.rs` (benchmarks comparativos)
- [x] `codigo/renderizado/Cargo.toml` y `codigo/renderizado/src/*.rs` (culling e interpolación paralelos)
- [x] `aplicaciones/local/src/motor_hilo.rs` y `main.rs` (hilo de fondo)
- [x] `aplicaciones/cluster/` (nuevo crate multi-proceso TCP)
- [x] `documentacion/cientifico/paralelismo.md` y `documentacion/arquitectura/cluster.md`
- [x] `README.md` (sección "Paralelismo y cluster")

## G. CUDA / GPU compute (opcional, complementario)

### G1. ¿Sirve para este proyecto?

- **Sí, para N grande.** El cuello de botella es `O(N²)` en `calcular_aceleraciones`.
  En GPU (CUDA) se puede lanzar un hilo por cuerpo `i` que recorra todos los `j`,
  logrando speedups de 10x–100x para N ≥ 10⁴.
- **No sustituye el requisito distribuido.** CUDA es paralelismo en una sola máquina
  (una GPU). El requisito de clusters sigue necesitando multi-nodo (sección B).
- **No sirve para WASM/web.** La app web no puede usar CUDA. Mantener la ruta CPU
  (secuencial + Rayon) como fallback obligatorio.
- **No cumple por sí solo "computación distribuida".** Sirve como acelerador local,
  no como cluster.

### G2. Cuándo tiene sentido

- Escenarios con miles/millones de cuerpos (N ≫ 100).
- Benchmarks de rendimiento (criterion) y experimentos científicos.
- Si el equipo tiene GPU NVIDIA disponible en Windows/Linux.

Para el Sistema Solar (N≈9) y escenarios educativos (N<100), la GPU pierde por
overhead de transferencia CPU↔GPU; ahí gana la CPU (e incluso lo secuencial).

### G3. Diseño propuesto (feature opcional)

- [ ] Nueva feature en `codigo/fisica/Cargo.toml`:
  ```toml
  [features]
  cuda = ["dep:cudarc"]   # o bindings propios vía FFI
  ```
  Alternativa sin crate externo: kernels `.cu` compilados con `nvcc` y llamados por FFI.
- [ ] Aislar todo código CUDA en un módulo `codigo/fisica/src/gpu/` (o crate separado
  `codigo/fisica-cuda`) para no contaminar el motor puro (ADR-0001).
- [ ] API espejo:
  - `calcular_aceleraciones_cuda(&[Cuerpo]) -> Vec<Vec3>` (solo con feature `cuda`).
  - Fallback automático a CPU si no hay GPU o la feature está desactivada.
- [ ] Kernel: un thread por `i`, bucle sobre `j`, acumulador en registro; reducción
  final a memoria global. Usar `f64` (doble precisión) para no perder exactitud.
- [ ] Transferencias: subir posiciones/masas una vez por paso; bajar aceleraciones.
  Evitar round-trips por cuerpo.
- [ ] Sincronización y manejo de errores CUDA (sin `unwrap`/`panic` en librería).

### G4. Riesgos y costes

- [ ] Requiere GPU NVIDIA + CUDA toolkit + drivers (no funciona en Mac ni en muchas
  laptops; en Windows exige instalación extra).
- [ ] Complicación de CI: runners sin GPU; los tests CUDA deben quedar `#[ignore]` o
  behind feature y correr solo en máquinas con GPU.
- [ ] Portabilidad: rompe la promesa "compila y testea solo" si se hace obligatorio.
  Por eso debe ser **feature opcional**, nunca dependencia por defecto.
- [ ] Determinismo: el orden de suma en GPU difiere del CPU; los tests deben usar
  tolerancias (no igualdad exacta).

### G5. Orden recomendado

1. Primero **A2** (CPU con Rayon o `std::thread`) — portable, sin toolchain extra.
2. Luego **B** (cluster TCP) — cumple el requisito distribuido.
3. CUDA (**G**) solo si queda tiempo y hay GPU disponible; es "nice to have", no
   requisito.

## F. Notas para quien lo implemente

- Empezar por **A2** (paralelismo de fuerzas) porque es el cuello de botella `O(N²)`
  y el cambio más pequeño con mayor impacto.
- No intentar distribuir antes de tener paralelismo local estable y medido.
- Validar siempre contra la versión secuencial (fuente de verdad) antes de aceptar
  resultados paralelos/distribuidos.
- CUDA es opcional: no bloquear el resto del trabajo por falta de GPU.
