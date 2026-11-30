# Notas para agentes (Cursor / automatización)

## Cluster distribuido con VMs

El requisito de **computación distribuida** se demuestra con `fractal-cluster` + dos VMs:

- Operación completa (status, deploy, demo, firewall, credenciales): **[`tools/README.md`](tools/README.md)**
- Protocolo / arquitectura: [`documentacion/arquitectura/cluster.md`](documentacion/arquitectura/cluster.md)
- Paralelismo local (Rayon, no VMs): [`documentacion/cientifico/paralelismo.md`](documentacion/cientifico/paralelismo.md)

Comando de humo ya validado en este entorno:

```powershell
python tools/cluster_vms.py demo --generar-n 200 --pasos 20 --dt 1800
```

No commitear `tools/lab_secrets.env`. No usar la red `labnet` del laboratorio de congestión.
