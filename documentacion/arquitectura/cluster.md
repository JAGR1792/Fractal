# Arquitectura distribuida — Cluster TCP (`fractal-cluster`)

`aplicaciones/cluster` (`fractal-cluster`) implementa un cluster multi-proceso por TCP sobre `fractal-fisica` sin añadir dependencias de red externas ni exigir MS-MPI/OpenMPI en Windows.

## 1. Modelo coordinador-trabajadores

- **Coordinador (rank 0):** abre un socket TCP, acepta `P` trabajadores, reparte el rango global `0..N` en bloques contiguos equilibrados (`particionar_rango`), sincroniza cada paso de integración y ensambla el historial completo de estados en SI.
- **Trabajadores (`0..P-1`):** reciben el snapshot global y calculan exclusivamente las aceleraciones e integración de su partición mediante `calcular_aceleraciones_rango`.

## 2. Protocolo de dos fases (Velocity Verlet exacto)

Cada mensaje viaja serializado en JSON con cabecera de longitud `u32` big-endian y timeout configurable:

1. **Handshake:** `Hola { rango, total_nodos }` → `Listo { rango }`.
2. **Fase 1 (`FasePosiciones`):**
   - El coordinador difunde el estado completo al inicio del paso.
   - Cada trabajador calcula $a_0$ para su rango $[inicio, fin)$, integra $x_{t+\Delta t} = x_t + v_t \Delta t + \frac{1}{2} a_0 \Delta t^2$, guarda $a_0$ y responde `PosicionesParciales`.
3. **Fase 2 (`FaseVelocidades`):**
   - El coordinador actualiza las posiciones globales y difunde el estado intermedio.
   - Cada trabajador calcula $a_1$ sobre las nuevas posiciones de su partición, integra $v_{t+\Delta t} = v_t + \frac{1}{2}(a_0 + a_1)\Delta t$ y responde `CuerposParciales`.
4. **Cierre:** el coordinador envía `Finalizar` tras completar `pasos`.

Como cada trabajador suma las interacciones $j = 0 \dots N-1$ en orden fijo, el resultado distribuido en $P$ procesos coincide con el cálculo secuencial dentro de tolerancia $10^{-9}$.

## 3. Tolerancia a fallos y errores

- Los sockets configuran `read_timeout`, `write_timeout` y `TCP_NODELAY`.
- La aceptación de trabajadores usa sondeo acotado hasta `--timeout-s`; si algún nodo no se conecta o falla, el coordinador aborta limpiamente con un mensaje de error claro y termina los procesos hijos locales.

## 4. Cómo ejecutar

### Modo local multi-proceso (un solo comando)

**Windows (PowerShell):**
```powershell
cargo run --release -p fractal-cluster -- `
  --nodos 4 `
  --escenario datos/escenarios/sistema_solar.json `
  --pasos 200 `
  --dt 3600 `
  --salida target/salida_cluster.csv
```

**Linux (bash):**
```bash
cargo run --release -p fractal-cluster -- \
  --nodos 4 \
  --escenario datos/escenarios/sistema_solar.json \
  --pasos 200 \
  --dt 3600 \
  --salida target/salida_cluster.csv
```

También se puede generar un sistema sintético sin archivo JSON usando `--generar-n <N>` y exportar en `.csv` o `.json` (formato compatible con `datos/escenarios/`).

### Modo multi-máquina / procesos manuales

1. Arrancar el coordinador:
   ```bash
   fractal-cluster --modo coordinador --puerto 7878 --nodos 2 --generar-n 200 --pasos 50 --dt 1800 --salida salida.json
   ```
2. Conectar cada trabajador desde su máquina o terminal:
   ```bash
   fractal-cluster --modo trabajador --coordinador 192.168.1.10:7878
   ```

## 5. Demo con VMs lab-A / lab-B (VirtualBox)

Topología usada en el laboratorio local:

- **Host Windows** (`192.168.56.1`) = coordinador TCP en el puerto `7878`
- **lab-A** (`192.168.56.102`) y **lab-B** (`192.168.56.101`) = trabajadores por red **host-only**
- Gestión SSH: usuario/contraseña vía `tools/lab_secrets.env` (gitignored; ver `tools/lab_secrets.env.example`)

```text
Host (coordinador :7878)
  ├── TCP 7878 → lab-A trabajador
  └── TCP 7878 → lab-B trabajador
SSH (lab@192.168.56.10x) solo para desplegar / arrancar
```

### Requisitos previos

1. VMs `lab-A` y `lab-B` encendidas (VirtualBox headless o GUI).
2. Regla de firewall en el host (PowerShell **como Administrador**):

```powershell
.\tools\open_firewall.ps1
```

3. Credenciales locales:

```powershell
Copy-Item tools\lab_secrets.env.example tools\lab_secrets.env
# editar si hace falta
```

4. Dependencia Python: `pip install paramiko`

### Comandos

Desde la raíz del repo:

```powershell
# Estado SSH + binario remoto
python tools/cluster_vms.py status

# Primera vez (o tras cambiar codigo/fisica o aplicaciones/cluster):
# instala build-essential + rustup y compila fractal-cluster en ambas VMs
python tools/cluster_vms.py deploy

# Demo completa: coordinador en host + 2 trabajadores remotos
python tools/cluster_vms.py demo --generar-n 500 --pasos 50 --dt 1800
```

Equivalente manual:

```powershell
# Terminal 1 (host)
cargo run --release -p fractal-cluster -- `
  --modo coordinador --puerto 7878 --nodos 2 `
  --generar-n 500 --pasos 50 --dt 1800 `
  --salida target/salida_vms.json --timeout-s 60

# Luego en cada VM (vía SSH)
~/fractal-cluster-src/target/release/fractal-cluster `
  --modo trabajador --coordinador 192.168.56.1:7878 --timeout-s 60
```

Helpers: `python tools/cluster_vms.py workers` / `stop-workers`.

Usar **N ≥ 200–500** en la demo: con N pequeño el overhead TCP/JSON domina y no se ve beneficio.

## 6. Limitaciones conocidas

- Cada paso realiza 2 rondas completas de serialización JSON + TCP (`O(N)` bytes por nodo).
- Para sistemas pequeños (`N < 100`), el overhead de red y serialización supera el tiempo de cómputo `O(N²)`; la distribución solo amortiza la comunicación cuando `N` es grande (cientos o miles de cuerpos) o cuando cada nodo aporta memoria/CPU separada.
- La red `labnet` (`192.168.50.0/24`) del otro laboratorio (iperf) **no** se usa aquí; Fractal va por host-only.
