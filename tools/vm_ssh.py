# -*- coding: utf-8 -*-
"""vm_ssh.py — SSH/SFTP hacia las VMs del laboratorio (host-only).

Credenciales (nunca hardcodeadas en el repo):
  1. Variables de entorno FRACTAL_LAB_USER / FRACTAL_LAB_PASSWORD
  2. Archivo tools/lab_secrets.env (gitignored; ver lab_secrets.env.example)

Uso:
  python tools/vm_ssh.py run  <ip> <comando...>
  python tools/vm_ssh.py put  <ip> <archivo_local> <ruta_remota>
  python tools/vm_ssh.py get  <ip> <ruta_remota> <archivo_local>
  python tools/vm_ssh.py sudo <ip> <comando...>
"""
from __future__ import annotations

import os
import sys
from pathlib import Path

import paramiko

_TOOLS = Path(__file__).resolve().parent


def _load_secrets() -> tuple[str, str]:
    secrets = _TOOLS / "lab_secrets.env"
    if secrets.is_file():
        for line in secrets.read_text(encoding="utf-8").splitlines():
            line = line.strip()
            if not line or line.startswith("#") or "=" not in line:
                continue
            key, val = line.split("=", 1)
            os.environ.setdefault(key.strip(), val.strip().strip('"').strip("'"))
    user = os.environ.get("FRACTAL_LAB_USER", "").strip()
    password = os.environ.get("FRACTAL_LAB_PASSWORD", "").strip()
    if not user or not password:
        raise SystemExit(
            "Faltan credenciales. Crea tools/lab_secrets.env desde "
            "lab_secrets.env.example o exporta FRACTAL_LAB_USER / FRACTAL_LAB_PASSWORD."
        )
    return user, password


def _connect(ip: str) -> paramiko.SSHClient:
    user, password = _load_secrets()
    cli = paramiko.SSHClient()
    cli.set_missing_host_key_policy(paramiko.AutoAddPolicy())
    cli.connect(
        ip,
        username=user,
        password=password,
        timeout=20,
        look_for_keys=False,
        allow_agent=False,
    )
    return cli


def _shquote(s: str) -> str:
    return "'" + s.replace("'", "'\\''") + "'"


def run(ip: str, cmd: str, timeout: int = 1800):
    cli = _connect(ip)
    try:
        _stdin, stdout, stderr = cli.exec_command(cmd, timeout=timeout)
        out = stdout.read().decode("utf-8", "replace")
        err = stderr.read().decode("utf-8", "replace")
        rc = stdout.channel.recv_exit_status()
        return rc, out, err
    finally:
        cli.close()


def sudo(ip: str, cmd: str, timeout: int = 1800):
    _user, password = _load_secrets()
    wrapped = "sudo -S -p '' bash -c " + _shquote(cmd)
    return run(ip, f"echo {_shquote(password)} | {wrapped}", timeout=timeout)


def put(ip: str, local: str, remote: str):
    cli = _connect(ip)
    try:
        sftp = cli.open_sftp()
        # crear directorio remoto si hace falta
        remote_posix = remote.replace("\\", "/")
        parent = "/".join(remote_posix.split("/")[:-1])
        if parent:
            parts = parent.split("/")
            cur = ""
            for part in parts:
                if not part:
                    cur = "/"
                    continue
                cur = f"{cur.rstrip('/')}/{part}"
                try:
                    sftp.stat(cur)
                except OSError:
                    sftp.mkdir(cur)
        sftp.put(local, remote_posix)
        sftp.close()
        return 0, f"OK put {local} -> {remote_posix}\n", ""
    finally:
        cli.close()


def get(ip: str, remote: str, local: str):
    cli = _connect(ip)
    try:
        sftp = cli.open_sftp()
        sftp.get(remote, local)
        sftp.close()
        return 0, f"OK get {remote} -> {local}\n", ""
    finally:
        cli.close()


def main():
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    sys.stderr.reconfigure(encoding="utf-8", errors="replace")
    if len(sys.argv) < 3:
        print(__doc__)
        sys.exit(2)
    modo, ip = sys.argv[1], sys.argv[2]
    if modo == "run":
        rc, out, err = run(ip, " ".join(sys.argv[3:]))
    elif modo == "sudo":
        rc, out, err = sudo(ip, " ".join(sys.argv[3:]))
    elif modo == "put":
        rc, out, err = put(ip, sys.argv[3], sys.argv[4])
    elif modo == "get":
        rc, out, err = get(ip, sys.argv[3], sys.argv[4])
    else:
        print(f"modo desconocido: {modo}")
        sys.exit(2)
    print(out, end="")
    if err:
        print("[stderr] " + err, end="", file=sys.stderr)
    sys.exit(rc if rc is not None else 1)


if __name__ == "__main__":
    main()
