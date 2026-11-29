# TODO — Computación paralela y distribuida (requisito obligatorio)

> **Estado actual (verificado):** Fractal **no** implementa paralelismo ni distribución.
> Todo el motor físico (`codigo/fisica`), el renderizado (`codigo/renderizado`) y la app
> de escritorio (`aplicaciones/local`) corren **secuencialmente en un solo proceso/hilo**.
> Este documento deja por escrito qué falta para cumplir el requisito y el orden sugerido
> para implementarlo más adelante.

## 0. Resumen del hueco

- **Hilos/paralelismo:** `calcular_aceleraciones` en `codigo/fisica/src/gravedad.rs` es
  un doble bucle `O(N²)` secuencial. No hay `rayon`, `std::thread`, SIMD ni GPU compute.
- **Distribuido/clusters:** no existe ningún crate, binario ni protocolo para repartir
  cuerpos entre nodos. La app local y la web asumen un único proceso.
- **Benchmarks:** `codigo/fisica/benches/rendimiento.rs` (criterion) mide secuencial, pero
  no compara contra una versión paralela.

## A. Paralelismo local (hilos) — prioridad alta

### A1. Diseño de API sin romper el motor puro

- [ ] Mantener `fractal-fisica` sin dependencias obligatorias nuevas (ADR-0001).
- [ ] Añadir una **feature opcional** `paralelo` en `codigo/fisica/Cargo.toml`:
  ```toml
  [features]
  default = []
  paralelo = ["dep:rayon"]
  [dependencies]
  rayon = { version = "1", optional = true }
  ```
- [ ] Exponer dos entry points explícitos:
  - `calcular_aceleraciones(&[Cuerpo])` (secuencial, comportamiento actual, siempre disponible)
  - `calcular_aceleraciones_paralelo(&[Cuerpo])` (solo con feature `paralelo`)
- [ ] Decidir política de fallback: si la feature está desactivada, el paralelo delega al
  secuencial.

### A2. Paralelizar el cálculo de fuerzas

- [ ] En `codigo/fisica/src/gravedad.rs`, paralelizar el bucle externo con `rayon`:
  `cuerpos.par_iter().enumerate().map(|(i, ci)| ...).collect()`.
- [ ] O, si se quiere evitar `rayon` por la regla "sin frameworks", implementar un pool
  de `std::thread` con chunks por núcleo y barrera de unión.
- [ ] Garantizar **determinismo numérico**: la suma de contribuciones debe hacerse en un
  orden fijo (p. ej. acumulador por cuerpo ordenado por índice) para que los tests de
  energía/momentum sigan pasando con tolerancia.
- [ ] Añadir tests de equivalencia secuencial vs paralelo con tolerancia `1e-9` en
  `aceleraciones` y energía total.

### A3. Paralelizar el resto del pipeline

- [ ] `codigo/fisica/src/colision.rs`: detección de colisiones y fragmentación en paralelo
  (cuidado con mutación concurrente de la lista de cuerpos; usar índices y luego aplicar).
- [ ] `codigo/fisica/src/integrador.rs`: si se añade integrador paralelo, paralelizar
  solo la evaluación de fuerzas, no el estado compartido.
- [ ] `codigo/renderizado` (culling/interpolación): paralelizar `par_iter` sobre vértices
  o entidades visibles; mantener compatibilidad WASM (rayon no compila a WASM sin
  `wasm-bindgen-rayon`; documentar).
- [ ] App local: mover el subpaso de física a un hilo de fondo (egui `update` no se
  bloquea) manteniendo el presupuesto `PRESUPUESTO_FISICA_FRAME`.

### A4. Medición y validación

- [ ] Extender `codigo/fisica/benches/rendimiento.rs` con variantes `_paralelo` y tabla
  de speedup vs N (10, 100, 1000, 5000 cuerpos).
- [ ] Documentar en `documentacion/cientifico/` los resultados (speedup, eficiencia,
  punto de cruce donde paralelo gana al secuencial).
- [ ] Añadir CI opcional que compile con `--features paralelo`.

## B. Distribuido (clusters) — prioridad media

### B1. Alcance mínimo viable

- [ ] Definir un **MVP de cluster local**: varios procesos en la misma máquina (o VMs)
  simulando nodos, comunicándose por TCP o MPI.
- [ ] Crear un nuevo crate/binario, p. ej. `aplicaciones/cluster` o `codigo/distribuido`,
  que **no** toque el motor puro: reutiliza `fractal-fisica` como biblioteca.
- [ ] Elegir mecanismo de comunicación:
  - Opción simple: sockets TCP + `serde`/`bincode`.
  - Opción estándar: crate `mpi` (requiere OpenMPI instalado; peor en Windows).
  - Recomendación para Windows: TCP + bincode, más portable.

### B2. Algoritmo distribuido

- [ ] Particionar cuerpos por rango de índices entre `P` nodos (bloque contiguo).
- [ ] Cada nodo calcula fuerzas **locales** (interacciones dentro de su partición) y
  fuerzas **remotas** (su partición vs las demás).
- [ ] Protocolo por paso:
  1. All-gather de posiciones (o broadcast desde un coordinador).
  2. Cada nodo calcula aceleraciones de su partición.
  3. (Opcional) reducción para métricas globales (energía, momento).
  4. Cada nodo integra su partición y reporta estado.
- [ ] Coordinador (rank 0) ensambla el estado global y lo guarda/exporta (JSON/CSV).
- [ ] Tolerancia a fallos básica: timeout + reintento o abortar con error claro.

### B3. Interfaz y operación

- [ ] CLI con parámetros: `--nodos`, `--escenario`, `--pasos`, `--dt`, `--salida`.
- [ ] Documentar cómo lanzar en Windows (PowerShell) y Linux (bash), y cómo simular
  cluster con procesos locales.
- [ ] Exportar trayectorias compatibles con el formato de `datos/escenarios` o un CSV
  documentado para análisis posterior.

### B4. Validación distribuida

- [ ] Test: resultado de N pasos en 1 nodo == resultado en P nodos (dentro de tolerancia
  por orden de suma).
- [ ] Test de escalabilidad: medir tiempo vs P y reportar eficiencia paralela.
- [ ] Documentar limitaciones (overhead de comunicación, tamaño mínimo de problema).

## C. Restricciones y compatibilidad

- [ ] No romper `cargo test` sin features ni en WASM.
- [ ] Mantener nombres/comentarios en español (ADR-0004).
- [ ] Mantener unidades SI (ADR-0003).
- [ ] Evitar `unwrap()`/`panic!` en bibliotecas; propagar `Result`.
- [ ] En Windows: preferir dependencias que compilen sin toolchains extra (evitar MPI
  nativo si no es imprescindible).

## D. Criterios de aceptación (definition of done)

- [ ] Existe al menos una versión paralela del cálculo de fuerzas con tests de
  equivalencia y benchmark de speedup.
- [ ] Existe al menos un modo distribuido (multi-proceso) documentado y reproducible en
  Windows y Linux.
- [ ] `cargo test --workspace` y `cargo test --workspace --features paralelo` pasan.
- [ ] Documentación actualizada (`README.md` + `documentacion/`).

## E. Archivos sugeridos a tocar/crear

- `codigo/fisica/Cargo.toml` (feature `paralelo`)
- `codigo/fisica/src/gravedad.rs` (versión paralela)
- `codigo/fisica/benches/rendimiento.rs` (benchmarks comparativos)
- `codigo/renderizado/src/*.rs` (culling paralelo)
- `aplicaciones/cluster/` o `codigo/distribuido/` (nuevo)
- `documentacion/cientifico/paralelismo.md` y `documentacion/arquitectura/cluster.md`
- `README.md` (sección "Paralelismo y cluster")

## F. Notas para quien lo implemente

- Empezar por **A2** (paralelismo de fuerzas) porque es el cuello de botella `O(N²)`
  y el cambio más pequeño con mayor impacto.
- No intentar distribuir antes de tener paralelismo local estable y medido.
- Validar siempre contra la versión secuencial (fuente de verdad) antes de aceptar
  resultados paralelos/distribuidos.
