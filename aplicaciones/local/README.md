# Fractal Local (AppEscritorio)

Aplicación de escritorio nativa para Linux escrita en Rust con **egui/eframe** y física in-process (`fractal-fisica`), sin backend ni stack web.

Rama de trabajo: **`AppEscritorio`**.

## Novedades y arquitectura

- **Tres modos de vista (`2D`, `3D`, `Dividida`):**
  - **2D:** restaura el diseño previo al commit `94c43a3` (fondo sobrio, malla XY suavemente deformada hacia las masas, proyección ortográfica `f64`).
  - **3D:** cielo estrellado esférico, pozo gravitatorio $\Phi$, esferas planetarias 3D rotatorias con iluminación solar, inclinación axial y anillos de Saturno.
  - **Dividida (por defecto):** vista 3D principal con recuadro 2D interactivo en la esquina inferior derecha para seguir las órbitas desde arriba en paralelo.
- **Cámara libre 3D y zoom infinito (`camara.rs`):**
  - Cálculos en `f64` con origen flotante (resta de posición del ojo antes de proyectar) y planos de recorte dinámicos `[cerca, lejos]` proporcionales a la distancia.
  - Permite alejarse a escalas del sistema completo o acercarse hasta la superficie de un planeta (`V` o botón `⬇ Superficie`) para observar otros cuerpos en primera persona sin parpadeo ni artefactos.
  - Solo los planetas escalan de forma independiente de la distancia de cámara (según su radio logarítmico y el zoom); no existe cámara exponencial.
- **Datos planetarios reales y rotación (`planetas.rs`, `texturas.rs`):**
  - Radios reales y períodos orbitales/rotacionales reales (NASA/IAU) en escala logarítmica, incluyendo inclinación del eje (p. ej. Tierra 23,44°, Saturno 26,73°, Urano 97,77°, Venus 177,36° retrógrado).
  - Rotación propia visible y coherente sobre el eje inclinado de cada cuerpo en las esferas texturizadas.
- **Estelas continuas (`estelas.rs`):**
  - Registradas en marco baricéntrico `f64` durante los subpasos de integración (con detección física de eyecciones por energía específica en `escenario.rs`), recortadas contra el plano cercano/viewport para no cortarse ni desaparecer al orbitar, hacer zoom o cambiar de vista.
- **Colisiones y absorción estelar (`codigo/fisica/src/colision.rs` y `main.rs`):**
  - Los impactos entre planetas generan escombros ardientes separados sin solapamiento ($\ge 2r$) y con tope `MAX_ESCOMBROS = 96`, que se enfrían y se purgan sin bloquear el hilo principal.
  - La absorción por una estrella (como el Sol) suma masa y momento lineal al astro y elimina limpiamente al cuerpo menor sin fragmentación.
  - En `AppFractal::avanzar()`, las colisiones por subpaso están acotadas (`MAX_COLISIONES_POR_PASO = 32`), se valida `dt` finito/positivo y se respeta un presupuesto temporal por fotograma (`8 ms` tras ejecutar al menos un subpaso) para no bloquear el hilo de render/entrada.

## Requisitos en Linux

- Rust **1.85+** (`edition = "2024"`)
- Display gráfico **X11** o **Wayland** (el stack `eframe 0.31` / `winit 0.30` / `glow` detecta automáticamente la sesión activa)
- Bibliotecas del sistema para `eframe`/`winit` (según distribución): `libxkbcommon`, `libGL` / Mesa, y `libX11`/`libxcb` (X11) o `libwayland-client` (Wayland)

## Compilación y ejecución

Desde la raíz del repositorio:

```bash
cargo run -p fractal-local
```

Para forzar explícitamente el servidor de ventanas en Linux (útil para validar ambos backends):

```bash
# En sesión X11 (o XWayland)
WINIT_UNIX_BACKEND=x11 cargo run -p fractal-local

# En sesión Wayland nativa
WINIT_UNIX_BACKEND=wayland cargo run -p fractal-local
```

Los escenarios JSON se leen desde `datos/escenarios/` y las texturas equirectangulares desde `aplicaciones/local/texturas/`.

## Controles (ratón y teclado en Linux)

- **Ratón (vista 3D):** arrastre izquierdo/derecho orbita · `Shift`+arrastre o botón central panea · rueda (o pinch táctil) zoom infinito · doble clic encuadra · clic selecciona cuerpo.
- **Ratón (vista 2D y recuadro 2D):** arrastre panea · rueda zoom hacia el cursor · doble clic restablece recuadro 2D / encuadra.
- **Vuelo libre 3D / desplazamiento 2D:** `W`/`S` avanzar/retroceder (o paneo vertical en 2D) · `A`/`D` desplazamiento lateral · `Q`/`E` subir/bajar (o zoom en 2D) · `↑`/`↓`/`←`/`→` orbitar en 3D o panear en 2D (`Shift` ×3, `Alt` ×0.25).
- **Vistas y presets:** `2` solo 2D · `3` solo 3D · `4` vista dividida · `1` cenital · `Shift+2` oblicua · `Shift+3` perfil.
- **Simulación:** `Espacio` pausa · `G` malla/pozo · `R` reiniciar · `F` reset cámara · `C` encuadrar · `V` ir a superficie · `+`/`-` zoom · `P` presentación · `O` auto-órbita · `[`/`]` escenario anterior/siguiente.

## Cómo ejecutar las pruebas y verificar en Linux

Desde la raíz del repositorio:

```bash
# Formato
cargo fmt --all -- --check

# Linter estricto
cargo clippy --workspace --all-targets --all-features -- -D warnings

# Pruebas unitarias y de integración (cubre colisión planeta-planeta sin congelamiento,
# absorción estelar, precisión de zoom, rotación, estelas continuas y vistas 2D/3D/Dividida)
cargo test --workspace --all-features -- --nocapture

# Documentación y compilación release
cargo doc --no-deps --workspace --all-features
cargo build --workspace --release
```

### Verificación interactiva de `colision_demo` y vistas en Linux (X11 y Wayland)

1. Lanza `cargo run --release -p fractal-local` (con `WINIT_UNIX_BACKEND=x11` o `WINIT_UNIX_BACKEND=wayland`).
2. Selecciona **Colisión · dos mundos** (`colision_demo`) y observa cómo Mundo A y Mundo B colisionan, estallan en escombros ardientes visibles y la simulación continúa fluida sin congelarse mientras los fragmentos se enfrían y desaparecen.
3. Prueba los botones **2D**, **3D** y **Dividida**, acercamiento hasta la superficie con **⬇ Superficie** (`V`) en **Sistema Solar**, órbita/pan con ratón y vuelo con `WASD`/`QE`.
