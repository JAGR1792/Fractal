# -*- coding: utf-8 -*-
"""cluster_vms.py — Despliega y opera fractal-cluster en lab-A / lab-B.

Topología:
  Host Windows (192.168.56.1) = coordinador
  lab-A / lab-B (host-only)   = trabajadores TCP

Uso (desde la raíz del repo Fractal):
  python tools/cluster_vms.py status
  python tools/cluster_vms.py deploy
  python tools/cluster_vms.py demo [--generar-n 500] [--pasos 50] [--dt 1800]
  python tools/cluster_vms.py workers          # solo arranca trabajadores
  python tools/cluster_vms.py stop-workers
"""
from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TOOLS = Path(__file__).resolve().parent
sys.path.insert(0, str(TOOLS))
from vm_ssh import put, run, sudo  # noqa: E402

REMOTE_ROOT = "/home/lab/fractal-cluster-src"
REMOTE_BIN = f"{REMOTE_ROOT}/target/release/fractal-cluster"


def load_ips() -> dict:
    return json.loads((TOOLS / "ips_lab.json").read_text(encoding="utf-8"))


def ips_list(cfg: dict) -> list[tuple[str, str]]:
    return [("A", cfg["A"]), ("B", cfg["B"])]


def cmd_status() -> int:
    cfg = load_ips()
    print(f"host_coordinador={cfg['host_coordinador']}:{cfg['puerto']}")
    worst = 0
    for name, ip in ips_list(cfg):
        rc, out, err = run(ip, "uname -n && uptime && test -x " + REMOTE_BIN + " && echo BIN_OK || echo BIN_MISSING")
        print(f"\n=== lab-{name} ({ip}) rc={rc} ===")
        print(out, end="")
        if err:
            print(err, end="", file=sys.stderr)
        if rc != 0:
            worst = rc
    return worst


def _staging_tree(dest: Path) -> None:
    """Copia mínima del workspace (fisica + cluster) para build en Linux."""
    (dest / "codigo").mkdir(parents=True, exist_ok=True)
    (dest / "aplicaciones").mkdir(parents=True, exist_ok=True)
    (dest / "Cargo.toml").write_text(
        '[workspace]\n'
        'members = ["codigo/fisica", "aplicaciones/cluster"]\n'
        'resolver = "2"\n',
        encoding="utf-8",
    )
    shutil.copytree(ROOT / "codigo" / "fisica", dest / "codigo" / "fisica", dirs_exist_ok=True)
    shutil.copytree(
        ROOT / "aplicaciones" / "cluster",
        dest / "aplicaciones" / "cluster",
        dirs_exist_ok=True,
    )
    # no subir target/ ni benches pesados innecesarios
    for junk in (dest / "codigo" / "fisica" / "target", dest / "aplicaciones" / "cluster" / "target"):
        if junk.exists():
            shutil.rmtree(junk)


def _ensure_toolchain(ip: str) -> None:
    print(f"[{ip}] instalando build-essential + rustup si faltan…")
    rc, out, err = sudo(
        ip,
        "export DEBIAN_FRONTEND=noninteractive; "
        "apt-get update -qq && apt-get install -y -qq build-essential curl pkg-config 2>&1 | tail -5",
        timeout=900,
    )
    print(out, end="")
    if err:
        print(err, end="", file=sys.stderr)
    if rc != 0:
        raise SystemExit(f"apt falló en {ip} rc={rc}")

    rc, out, err = run(
        ip,
        "if [ -x \"$HOME/.cargo/bin/rustc\" ]; then echo RUST_OK; "
        "$HOME/.cargo/bin/rustc --version; "
        "else curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y; "
        "echo RUST_INSTALLED; $HOME/.cargo/bin/rustc --version; fi",
        timeout=900,
    )
    print(out, end="")
    if err:
        print(err, end="", file=sys.stderr)
    if rc != 0:
        raise SystemExit(f"rustup falló en {ip} rc={rc}")


def _upload_and_build(ip: str, tarball: Path) -> None:
    remote_tar = "/tmp/fractal-cluster-src.tar.gz"
    print(f"[{ip}] subiendo fuentes…")
    rc, out, err = put(ip, str(tarball), remote_tar)
    print(out, end="")
    if rc != 0:
        raise SystemExit(f"put falló en {ip}")

    print(f"[{ip}] extrayendo y compilando release (puede tardar)…")
    build_cmd = (
        f"rm -rf {REMOTE_ROOT} && mkdir -p {REMOTE_ROOT} && "
        f"tar -xzf {remote_tar} -C {REMOTE_ROOT} && "
        f"export PATH=\"$HOME/.cargo/bin:$PATH\" && "
        f"cd {REMOTE_ROOT} && "
        f"cargo build --release -p fractal-cluster 2>&1 && "
        f"test -x {REMOTE_BIN} && echo BUILD_OK && ls -lh {REMOTE_BIN}"
    )
    rc, out, err = run(ip, build_cmd, timeout=3600)
    print(out, end="")
    if err:
        print(err, end="", file=sys.stderr)
    if rc != 0 or "BUILD_OK" not in out:
        raise SystemExit(f"build falló en {ip} rc={rc}")


def cmd_deploy() -> int:
    cfg = load_ips()
    with tempfile.TemporaryDirectory(prefix="fractal-vm-") as tmp:
        stage = Path(tmp) / "src"
        stage.mkdir()
        _staging_tree(stage)
        tarball = Path(tmp) / "fractal-cluster-src.tar.gz"
        with tarfile.open(tarball, "w:gz") as tar:
            for path in stage.rglob("*"):
                if path.is_file():
                    tar.add(path, arcname=str(path.relative_to(stage)).replace("\\", "/"))
        print(f"tarball={tarball} ({tarball.stat().st_size} bytes)")
        for _name, ip in ips_list(cfg):
            _ensure_toolchain(ip)
            _upload_and_build(ip, tarball)
    print("\nDeploy listo en lab-A y lab-B.")
    return 0


def _stop_workers(cfg: dict) -> None:
    for _name, ip in ips_list(cfg):
        run(ip, "pkill -f 'fractal-cluster.*trabajador' || true")


def cmd_stop_workers() -> int:
    _stop_workers(load_ips())
    print("trabajadores detenidos (si había alguno).")
    return 0


def cmd_workers() -> int:
    cfg = load_ips()
    coord = f"{cfg['host_coordinador']}:{cfg['puerto']}"
    _stop_workers(cfg)
    for name, ip in ips_list(cfg):
        # nohup en background; salida a /tmp
        cmd = (
            f"nohup {REMOTE_BIN} --modo trabajador --coordinador {coord} "
            f"--timeout-s 60 > /tmp/fractal-worker.log 2>&1 & echo WORKER_PID=$!"
        )
        rc, out, err = run(ip, cmd)
        print(f"lab-{name} ({ip}): {out.strip()} rc={rc}")
        if err:
            print(err, end="", file=sys.stderr)
        if rc != 0:
            return rc
    return 0


def _resolve_host_bin() -> Path:
    """Resuelve fractal-cluster.exe (respeta CARGO_TARGET_DIR del entorno)."""
    target_dir = os.environ.get("CARGO_TARGET_DIR")
    if target_dir:
        cand = Path(target_dir) / "release" / "fractal-cluster.exe"
        if cand.is_file():
            return cand
    cand = ROOT / "target" / "release" / "fractal-cluster.exe"
    if cand.is_file():
        return cand
    # fallback: preguntar a cargo metadata
    meta = subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--no-deps"],
        cwd=str(ROOT),
        text=True,
        encoding="utf-8",
    )
    target = Path(json.loads(meta)["target_directory"])
    cand = target / "release" / "fractal-cluster.exe"
    if not cand.is_file():
        raise SystemExit(f"no se encontró binario del host en {cand}")
    return cand


def cmd_demo(generar_n: int, pasos: int, dt: float, salida: Path) -> int:
    cfg = load_ips()
    puerto = int(cfg["puerto"])
    salida.parent.mkdir(parents=True, exist_ok=True)

    for name, ip in ips_list(cfg):
        rc, out, _err = run(ip, f"test -x {REMOTE_BIN} && echo OK")
        if "OK" not in out:
            raise SystemExit(f"Falta binario en lab-{name}. Ejecuta: python tools/cluster_vms.py deploy")

    print("compilando fractal-cluster en host…")
    build = subprocess.run(
        ["cargo", "build", "--release", "-p", "fractal-cluster"],
        cwd=str(ROOT),
        check=False,
    )
    if build.returncode != 0:
        raise SystemExit("cargo build --release -p fractal-cluster falló")

    host_bin = _resolve_host_bin()
    _stop_workers(cfg)

    coord_cmd = [
        str(host_bin),
        "--modo",
        "coordinador",
        "--puerto",
        str(puerto),
        "--nodos",
        "2",
        "--generar-n",
        str(generar_n),
        "--pasos",
        str(pasos),
        "--dt",
        str(dt),
        "--salida",
        str(salida),
        "--timeout-s",
        "60",
    ]
    print("arrancando coordinador en host:", " ".join(coord_cmd))
    proc = subprocess.Popen(
        coord_cmd,
        cwd=str(ROOT),
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        encoding="utf-8",
        errors="replace",
        bufsize=1,
    )

    ready = threading.Event()
    lines: list[str] = []

    def _reader() -> None:
        assert proc.stdout is not None
        for line in proc.stdout:
            lines.append(line)
            print(line, end="")
            if "Coordinador escuchando" in line:
                ready.set()

    t = threading.Thread(target=_reader, daemon=True)
    t.start()

    if not ready.wait(timeout=60):
        proc.kill()
        raise SystemExit("timeout esperando 'Coordinador escuchando' del host")

    print("coordinador listo; arrancando trabajadores…")
    wrc = cmd_workers()
    if wrc != 0:
        proc.kill()
        return wrc

    rc = proc.wait()
    t.join(timeout=5)
    _stop_workers(cfg)
    if rc == 0:
        print(f"\nDemo OK → {salida}")
    return rc


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    sys.stderr.reconfigure(encoding="utf-8", errors="replace")

    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="cmd", required=True)

    sub.add_parser("status", help="Ping SSH + estado del binario en las VMs")
    sub.add_parser("deploy", help="Instala Rust y compila fractal-cluster en A/B")
    sub.add_parser("workers", help="Arranca trabajadores apuntando al host")
    sub.add_parser("stop-workers", help="Mata trabajadores remotos")

    demo = sub.add_parser("demo", help="Coordinador en host + 2 trabajadores en VMs")
    demo.add_argument("--generar-n", type=int, default=500)
    demo.add_argument("--pasos", type=int, default=50)
    demo.add_argument("--dt", type=float, default=1800.0)
    demo.add_argument(
        "--salida",
        type=Path,
        default=ROOT / "target" / "salida_vms.json",
    )

    args = parser.parse_args()
    if args.cmd == "status":
        return cmd_status()
    if args.cmd == "deploy":
        return cmd_deploy()
    if args.cmd == "workers":
        return cmd_workers()
    if args.cmd == "stop-workers":
        return cmd_stop_workers()
    if args.cmd == "demo":
        return cmd_demo(args.generar_n, args.pasos, args.dt, args.salida)
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
