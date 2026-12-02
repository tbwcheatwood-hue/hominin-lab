#!/usr/bin/env python3
"""Generate small schematic cranial GLBs.

These meshes are illustrations for the viewer. They are not fossil scans,
casts, or reconstructions of the named specimens.
"""

from __future__ import annotations

import json
import math
import struct
from pathlib import Path

OUT = Path(__file__).resolve().parents[1] / "src-tauri" / "resources" / "specimens"

SPECS = {
    "tm266-schematic.glb": dict(
        sx=0.78, sy=0.70, sz=0.98, brow=0.22, progn=0.10, bun=0.03, length=168.0, vault=0.15
    ),
    "knmer1813-schematic.glb": dict(
        sx=0.84, sy=0.88, sz=0.90, brow=0.10, progn=0.07, bun=0.02, length=172.0, vault=0.28
    ),
    "knmer3733-schematic.glb": dict(
        sx=0.80, sy=0.72, sz=1.08, brow=0.24, progn=0.05, bun=0.10, length=198.0, vault=0.08
    ),
    "laferassie1-schematic.glb": dict(
        sx=0.98, sy=0.84, sz=1.12, brow=0.18, progn=0.16, bun=0.18, length=214.0, vault=0.22
    ),
}


def sphere(stacks: int, slices: int):
    verts = []
    for i in range(stacks + 1):
        phi = i / stacks * math.pi
        for j in range(slices + 1):
            theta = j / slices * math.tau
            verts.append(
                (
                    math.sin(phi) * math.cos(theta),
                    math.cos(phi),
                    math.sin(phi) * math.sin(theta),
                )
            )
    indices = []
    stride = slices + 1
    for i in range(stacks):
        for j in range(slices):
            a = i * stride + j
            b = a + stride
            indices.extend((a, b, a + 1, b, b + 1, a + 1))
    return verts, indices


def deform(x: float, y: float, z: float, p: dict) -> tuple[float, float, float]:
    x *= p["sx"]
    y *= p["sy"] + p["vault"] * max(y, 0.0)
    z *= p["sz"]
    if y < -0.32:
        y = -0.32 + (y + 0.32) * 0.22
    brow = math.exp(-((y - 0.16) ** 2) / 0.018) * math.exp(-(x**2) / 0.12) * max(z, 0.0)
    z += p["brow"] * brow
    y += p["brow"] * 0.18 * brow
    lower = math.exp(-((y + 0.12) ** 2) / 0.02) * math.exp(-(x**2) / 0.05)
    if z > 0.0:
        z += p["progn"] * lower
    bun = math.exp(-((z + 0.55) ** 2) / 0.06) * math.exp(-((y + 0.02) ** 2) / 0.03)
    z -= p["bun"] * bun
    r2 = x * x + z * z
    if y < -0.12 and r2 < 0.06:
        y += 0.12 * (1.0 - r2 / 0.06)
    return x, y, z


def normals(verts, indices):
    acc = [[0.0, 0.0, 0.0] for _ in verts]
    for i in range(0, len(indices), 3):
        a, b, c = indices[i], indices[i + 1], indices[i + 2]
        ax, ay, az = verts[a]
        bx, by, bz = verts[b]
        cx, cy, cz = verts[c]
        nx = (by - ay) * (cz - az) - (bz - az) * (cy - ay)
        ny = (bz - az) * (cx - ax) - (bx - ax) * (cz - az)
        nz = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
        for k in (a, b, c):
            acc[k][0] += nx
            acc[k][1] += ny
            acc[k][2] += nz
    out = []
    for nx, ny, nz in acc:
        length = math.sqrt(nx * nx + ny * ny + nz * nz) or 1.0
        out.append((nx / length, ny / length, nz / length))
    return out


def pad(data: bytes, mod: int, fill: bytes) -> bytes:
    extra = (mod - (len(data) % mod)) % mod
    return data + fill * extra


def glb(positions, normals_, colors, indices) -> bytes:
    pos_b = b"".join(struct.pack("<3f", *p) for p in positions)
    nor_b = b"".join(struct.pack("<3f", *n) for n in normals_)
    col_b = b"".join(struct.pack("<3f", *c) for c in colors)
    idx_b = b"".join(struct.pack("<H", i) for i in indices)
    blob = pad(pos_b + nor_b + col_b + idx_b, 4, b"\x00")
    off_n = len(pos_b)
    off_c = off_n + len(nor_b)
    off_i = off_c + len(col_b)

    def bounds(axis):
        vals = [p[axis] for p in positions]
        return min(vals), max(vals)

    mins = [bounds(i)[0] for i in range(3)]
    maxs = [bounds(i)[1] for i in range(3)]
    gltf = {
        "asset": {"version": "2.0", "generator": "hominin-lab-schematic"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0, "name": "schematic-cranium"}],
        "meshes": [
            {
                "name": "schematic-cranium",
                "primitives": [
                    {
                        "attributes": {"POSITION": 0, "NORMAL": 1, "COLOR_0": 2},
                        "indices": 3,
                        "material": 0,
                    }
                ],
            }
        ],
        "materials": [
            {
                "name": "illustration",
                "pbrMetallicRoughness": {
                    "baseColorFactor": [0.83, 0.78, 0.7, 1.0],
                    "metallicFactor": 0.0,
                    "roughnessFactor": 0.84,
                },
            }
        ],
        "buffers": [{"byteLength": len(blob)}],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": len(pos_b), "target": 34962},
            {"buffer": 0, "byteOffset": off_n, "byteLength": len(nor_b), "target": 34962},
            {"buffer": 0, "byteOffset": off_c, "byteLength": len(col_b), "target": 34962},
            {"buffer": 0, "byteOffset": off_i, "byteLength": len(idx_b), "target": 34963},
        ],
        "accessors": [
            {
                "bufferView": 0,
                "componentType": 5126,
                "count": len(positions),
                "type": "VEC3",
                "min": mins,
                "max": maxs,
            },
            {"bufferView": 1, "componentType": 5126, "count": len(normals_), "type": "VEC3"},
            {"bufferView": 2, "componentType": 5126, "count": len(colors), "type": "VEC3"},
            {"bufferView": 3, "componentType": 5123, "count": len(indices), "type": "SCALAR"},
        ],
    }
    js = pad(json.dumps(gltf, separators=(",", ":")).encode("utf-8"), 4, b" ")
    chunk0 = struct.pack("<I", len(js)) + b"JSON" + js
    chunk1 = struct.pack("<I", len(blob)) + b"BIN\x00" + blob
    total = 12 + len(chunk0) + len(chunk1)
    header = struct.pack("<4sII", b"glTF", 2, total)
    return header + chunk0 + chunk1


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    base, indices = sphere(40, 56)
    for name, params in SPECS.items():
        morphed = [deform(x, y, z, params) for x, y, z in base]
        zs = [v[2] for v in morphed]
        extent = max(zs) - min(zs) or 1.0
        scale = params["length"] / extent
        positions = [(x * scale, y * scale, z * scale) for x, y, z in morphed]
        norms = normals(positions, indices)
        colors = []
        for (_x, y, _z), (nx, ny, nz) in zip(positions, norms):
            shade = 0.62 + 0.28 * max(ny, 0.0) + 0.06 * nz
            colors.append((shade, shade * 0.94, shade * 0.86))
        data = glb(positions, norms, colors, indices)
        (OUT / name).write_bytes(data)
        print(f"{name} {len(data)} bytes verts={len(positions)} tris={len(indices)//3}")


if __name__ == "__main__":
    main()
