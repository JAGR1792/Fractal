# Requiere PowerShell elevado (Administrador).
# Abre el puerto TCP del coordinador fractal-cluster en el host.
param(
    [int]$Puerto = 7878
)

$nombre = "Fractal cluster $Puerto"
$existente = Get-NetFirewallRule -DisplayName $nombre -ErrorAction SilentlyContinue
if ($existente) {
    Write-Host "Ya existe: $nombre (Enabled=$($existente.Enabled))"
    exit 0
}

New-NetFirewallRule `
    -DisplayName $nombre `
    -Direction Inbound `
    -Protocol TCP `
    -LocalPort $Puerto `
    -Action Allow `
    -Profile Any | Out-Null

Write-Host "Regla creada: $nombre (TCP $Puerto inbound allow)"
