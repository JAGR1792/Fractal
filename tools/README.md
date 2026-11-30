# Tools — cluster Fractal en VMs lab-A / lab-B

Guía para **agentes** (y humanos) que deban operar el modo distribuido multi-máquina.

## Qué es esto

- `fractal-cluster` reparte un N-cuerpos entre procesos TCP (coordinador + trabajadores).
- En este lab: **host Windows = coordinador**, **lab-A + lab-B = trabajadores**.
- Red: VirtualBox **host-only** (`192.168.56.0/24`). No uses `labnet` (`192.168.50.0/24`; es del otro proyecto iperf).

| Nodo | Rol | IP |
|------|-----|-----|
| Host | coordinador `:7878` | `192.168.56.1` |
| lab-A | trabajador | `192.168.56.102` |
| lab-B | trabajador | `192.168.56.101` |

IPs en [`ips_lab.json`](ips_lab.json). Credenciales SSH **no** van al repo: [`lab_secrets.env.example`](lab_secrets.env.example) → copiar a `lab_secrets.env` (gitignored).

## Preflight (obligatorio)

1. VMs `lab-A` y `lab-B` encendidas (VirtualBox).
2. Firewall host (PowerShell **Admin**): `.\tools\open_firewall.ps1`
3. `pip install paramiko`
4. `Copy-Item tools\lab_secrets.env.example tools\lab_secrets.env` (si no existe)

Verificar:

```powershell
python tools/cluster_vms.py status
# Debe mostrar BIN_OK en A y B. Si BIN_MISSING → deploy.
```

## Comandos

Desde la **raíz del repo** Fractal:

| Comando | Qué hace |
|---------|----------|
| `python tools/cluster_vms.py status` | SSH + presencia del binario remoto |
| `python tools/cluster_vms.py deploy` | Instala Rust en VMs y compila `fractal-cluster` release |
| `python tools/cluster_vms.py demo --generar-n 500 --pasos 50` | Coordinador en host + 2 workers; escribe `target/salida_vms.json` |
| `python tools/cluster_vms.py workers` | Solo arranca workers (coordinador ya debe escuchar) |
| `python tools/cluster_vms.py stop-workers` | Mata workers remotos |

Demo mínima ya validada:

```powershell
python tools/cluster_vms.py demo --generar-n 200 --pasos 20 --dt 1800
```

Éxito = mensaje `Demo OK` y archivo de salida JSON/CSV.

## Archivos

| Archivo | Rol |
|---------|-----|
| `cluster_vms.py` | Orquestación deploy/demo |
| `vm_ssh.py` | SSH/SFTP; lee `FRACTAL_LAB_*` o `lab_secrets.env` |
| `ips_lab.json` | IPs y puerto |
| `open_firewall.ps1` | Regla inbound TCP 7878 |
| `lab_secrets.env` | **Local only** — nunca commit |

Binario remoto esperado:

`/home/lab/fractal-cluster-src/target/release/fractal-cluster`

## Reglas para agentes

- **No** commitear `tools/lab_secrets.env` ni contraseñas.
- **No** tocar la red `labnet` / iperf del otro lab.
- Tras cambiar `codigo/fisica` o `aplicaciones/cluster`, volver a correr `deploy` en las VMs.
- Para demos del profesor usa **N ≥ 200–500**; con N chico el TCP/JSON domina y no se ve el punto distribuido.
- Paralelismo (Rayon) ≠ distribuido (TCP). Ambos existen; esta carpeta solo opera el distribuido multi-VM.
- Detalle de protocolo/algoritmo: [`documentacion/arquitectura/cluster.md`](../documentacion/arquitectura/cluster.md).

## Arranque manual (si el script falla)

```powershell
# Host
cargo build --release -p fractal-cluster
.\target\release\fractal-cluster.exe --modo coordinador --puerto 7878 --nodos 2 --generar-n 500 --pasos 50 --dt 1800 --salida target/salida_vms.json --timeout-s 60
```

En cada VM (SSH):

```bash
~/fractal-cluster-src/target/release/fractal-cluster \
  --modo trabajador --coordinador 192.168.56.1:7878 --timeout-s 60
```

Orden: primero coordinador (espera nodos), luego workers.

## VirtualBox (host)

```powershell
$vb = "C:\Program Files\Oracle\VirtualBox\VBoxManage.exe"
& $vb list runningvms
& $vb startvm "lab-A" --type headless
& $vb startvm "lab-B" --type headless
```

### Snapshot `fractal-cluster-ready`

Ambas VMs tienen un snapshot con Rust + `fractal-cluster` ya compilado:

```powershell
$vb = "C:\Program Files\Oracle\VirtualBox\VBoxManage.exe"
# Listar
& $vb snapshot lab-A list
& $vb snapshot lab-B list

# Restaurar (apagadas o con la VM detenida; cierra la sesión actual)
& $vb controlvm lab-A poweroff
& $vb snapshot lab-A restore "fractal-cluster-ready"
& $vb startvm lab-A --type headless
# igual para lab-B
```
