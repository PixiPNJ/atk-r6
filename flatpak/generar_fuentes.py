#!/usr/bin/env python3
"""Crea cargo-sources.json desde Cargo.lock (el Flatpak se compila sin internet).
Ejecútalo cada vez que cambie Cargo.lock."""
import json
import tomllib
from pathlib import Path

aqui = Path(__file__).resolve().parent
fuentes = []
for p in tomllib.loads((aqui.parent / "Cargo.lock").read_text())["package"]:
    if "source" not in p:
        continue  # la propia app
    if "checksum" not in p:
        raise SystemExit(f"{p['name']} no viene de crates.io")
    n, v, suma = p["name"], p["version"], p["checksum"]
    destino = f"cargo/vendor/{n}-{v}"
    fuentes += [
        {"type": "archive", "archive-type": "tar-gzip", "sha256": suma, "dest": destino,
         "url": f"https://static.crates.io/crates/{n}/{n}-{v}.crate"},
        {"type": "inline", "dest": destino, "dest-filename": ".cargo-checksum.json",
         "contents": json.dumps({"package": suma, "files": {}})},
    ]
fuentes.append({"type": "inline", "dest": "cargo", "dest-filename": "config.toml", "contents":
                '[source.crates-io]\nreplace-with = "vendor"\n\n'
                '[source.vendor]\ndirectory = "cargo/vendor"\n'})
(aqui / "cargo-sources.json").write_text(json.dumps(fuentes, indent=1) + "\n")
