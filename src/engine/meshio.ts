import * as THREE from "three";
import { nearestDistances } from "./surface";

export function sampleLocalPoints(root: THREE.Object3D, maxPoints: number): number[][] {
  return samplePointsWithNormals(root, maxPoints, false).points;
}

export function sampleWorldPoints(root: THREE.Object3D, maxPoints: number): number[][] {
  return samplePointsWithNormals(root, maxPoints, true).points;
}

function syncWorldMatrices(root: THREE.Object3D) {
  root.parent?.updateWorldMatrix(true, false);
  root.matrixWorldNeedsUpdate = true;
  root.updateMatrixWorld(true);
}

export function samplePointsWithNormals(
  root: THREE.Object3D,
  maxPoints: number,
  useWorld: boolean,
): { points: number[][]; normals: number[][] | null } {
  const positions: number[][] = [];
  const normals: number[][] = [];
  let hasAllNormals = true;
  syncWorldMatrices(root);
  const inverse = useWorld ? null : new THREE.Matrix4().copy(root.matrixWorld).invert();
  const meshes: THREE.Mesh[] = [];
  let totalVertices = 0;
  root.traverse((child) => {
    const mesh = child as THREE.Mesh;
    if (!mesh.isMesh || !mesh.geometry) return;
    const attribute = mesh.geometry.getAttribute("position");
    if (!attribute || attribute.count === 0) return;
    meshes.push(mesh);
    totalVertices += attribute.count;
  });
  if (totalVertices === 0 || maxPoints <= 0) {
    return { points: [], normals: null };
  }
  const stride = Math.max(1, Math.ceil(totalVertices / maxPoints));
  const vector = new THREE.Vector3();
  const normalVec = new THREE.Vector3();
  const combined = new THREE.Matrix4();
  const normalMat = new THREE.Matrix3();
  let globalIndex = 0;
  for (const mesh of meshes) {
    const attribute = mesh.geometry.getAttribute("position");
    const normalAttr = mesh.geometry.getAttribute("normal");
    if (!normalAttr || normalAttr.count !== attribute.count) {
      hasAllNormals = false;
    }
    if (inverse) {
      combined.multiplyMatrices(inverse, mesh.matrixWorld);
    } else {
      combined.copy(mesh.matrixWorld);
    }
    normalMat.getNormalMatrix(combined);
    for (let index = 0; index < attribute.count; index += 1, globalIndex += 1) {
      if (globalIndex % stride !== 0) continue;
      vector.fromBufferAttribute(attribute, index).applyMatrix4(combined);
      if (!Number.isFinite(vector.x) || !Number.isFinite(vector.y) || !Number.isFinite(vector.z)) {
        continue;
      }
      positions.push([vector.x, vector.y, vector.z]);
      if (hasAllNormals && normalAttr) {
        normalVec.fromBufferAttribute(normalAttr, index).applyMatrix3(normalMat);
        const len = normalVec.length();
        if (Number.isFinite(len) && len > 1e-8) {
          normalVec.divideScalar(len);
          normals.push([normalVec.x, normalVec.y, normalVec.z]);
        } else {
          hasAllNormals = false;
        }
      }
      if (positions.length >= maxPoints) {
        return {
          points: positions,
          normals: hasAllNormals && normals.length === positions.length ? normals : null,
        };
      }
    }
  }
  return {
    points: positions,
    normals: hasAllNormals && normals.length === positions.length ? normals : null,
  };
}

function encodeBinaryStl(triangles: number[]): Uint8Array {
  const count = Math.floor(triangles.length / 9);
  const bytes = new Uint8Array(84 + count * 50);
  const header = "Hominin Lab binary STL export";
  for (let i = 0; i < header.length; i += 1) {
    bytes[i] = header.charCodeAt(i);
  }
  const view = new DataView(bytes.buffer);
  view.setUint32(80, count, true);
  for (let index = 0; index < count; index += 1) {
    const offset = 84 + index * 50;
    const ax = triangles[index * 9];
    const ay = triangles[index * 9 + 1];
    const az = triangles[index * 9 + 2];
    const bx = triangles[index * 9 + 3];
    const by = triangles[index * 9 + 4];
    const bz = triangles[index * 9 + 5];
    const cx = triangles[index * 9 + 6];
    const cy = triangles[index * 9 + 7];
    const cz = triangles[index * 9 + 8];
    const nx = (by - ay) * (cz - az) - (bz - az) * (cy - ay);
    const ny = (bz - az) * (cx - ax) - (bx - ax) * (cz - az);
    const nz = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
    const length = Math.hypot(nx, ny, nz) || 1;
    view.setFloat32(offset, nx / length, true);
    view.setFloat32(offset + 4, ny / length, true);
    view.setFloat32(offset + 8, nz / length, true);
    for (let component = 0; component < 9; component += 1) {
      view.setFloat32(offset + 12 + component * 4, triangles[index * 9 + component], true);
    }
  }
  return bytes;
}

export function geometryToStl(root: THREE.Object3D): Uint8Array {
  const triangles: number[] = [];
  syncWorldMatrices(root);
  root.traverse((child) => {
    const mesh = child as THREE.Mesh;
    if (!mesh.isMesh || !mesh.geometry) return;
    const geometry = mesh.geometry.index ? mesh.geometry.toNonIndexed() : mesh.geometry;
    const position = geometry.getAttribute("position");
    if (position) {
      const vector = new THREE.Vector3();
      const usable = Math.floor(position.count / 3) * 3;
      for (let index = 0; index < usable; index += 3) {
        for (let vertex = 0; vertex < 3; vertex += 1) {
          vector.fromBufferAttribute(position, index + vertex).applyMatrix4(mesh.matrixWorld);
          triangles.push(vector.x, vector.y, vector.z);
        }
      }
    }
    if (mesh.geometry.index) geometry.dispose();
  });
  return encodeBinaryStl(triangles);
}

export function decimateToStl(
  root: THREE.Object3D,
  cellSize: number,
): { bytes: Uint8Array; vertices: number; faces: number } | null {
  const rawPositions: number[] = [];
  const rawIndices: number[] = [];
  syncWorldMatrices(root);
  const vector = new THREE.Vector3();
  let vertexOffset = 0;
  root.traverse((child) => {
    const mesh = child as THREE.Mesh;
    if (!mesh.isMesh || !mesh.geometry) return;
    const pos = mesh.geometry.getAttribute("position");
    if (!pos || pos.count === 0) return;
    for (let i = 0; i < pos.count; i += 1) {
      vector.fromBufferAttribute(pos, i).applyMatrix4(mesh.matrixWorld);
      rawPositions.push(vector.x, vector.y, vector.z);
    }
    const idx = mesh.geometry.index;
    if (idx) {
      for (let i = 0; i + 2 < idx.count; i += 3) {
        rawIndices.push(
          idx.getX(i) + vertexOffset,
          idx.getX(i + 1) + vertexOffset,
          idx.getX(i + 2) + vertexOffset,
        );
      }
    } else {
      for (let i = 0; i + 2 < pos.count; i += 3) {
        rawIndices.push(i + vertexOffset, i + 1 + vertexOffset, i + 2 + vertexOffset);
      }
    }
    vertexOffset += pos.count;
  });
  if (rawIndices.length < 3) return null;
  const decimated = clusterDecimate(
    new Float32Array(rawPositions),
    new Uint32Array(rawIndices),
    cellSize,
  );
  if (decimated.indices.length < 3) return null;
  const triangles: number[] = [];
  for (let i = 0; i + 2 < decimated.indices.length; i += 3) {
    for (let corner = 0; corner < 3; corner += 1) {
      const v = decimated.indices[i + corner];
      triangles.push(
        decimated.positions[v * 3],
        decimated.positions[v * 3 + 1],
        decimated.positions[v * 3 + 2],
      );
    }
  }
  return {
    bytes: encodeBinaryStl(triangles),
    vertices: decimated.positions.length / 3,
    faces: decimated.indices.length / 3,
  };
}

export function paintNearest(
  root: THREE.Object3D,
  target: number[][],
  useWorld = false,
): { mean: number; max: number; count: number } | null {
  if (target.length === 0) return null;
  const cloud = new Float32Array(target.length * 3);
  let minX = Number.POSITIVE_INFINITY;
  let minY = Number.POSITIVE_INFINITY;
  let minZ = Number.POSITIVE_INFINITY;
  let maxX = Number.NEGATIVE_INFINITY;
  let maxY = Number.NEGATIVE_INFINITY;
  let maxZ = Number.NEGATIVE_INFINITY;
  for (let index = 0; index < target.length; index += 1) {
    const p = target[index];
    cloud[index * 3] = p[0];
    cloud[index * 3 + 1] = p[1];
    cloud[index * 3 + 2] = p[2];
    if (p[0] < minX) minX = p[0];
    if (p[1] < minY) minY = p[1];
    if (p[2] < minZ) minZ = p[2];
    if (p[0] > maxX) maxX = p[0];
    if (p[1] > maxY) maxY = p[1];
    if (p[2] > maxZ) maxZ = p[2];
  }
  const span = Math.max(maxX - minX, maxY - minY, maxZ - minZ);
  const cellSize = span > 1e-4 ? Math.max(0.5, Math.min(25, span / Math.cbrt(target.length))) : 4;
  let count = 0;
  let sum = 0;
  let max = 0;
  syncWorldMatrices(root);
  const inverse = useWorld ? null : new THREE.Matrix4().copy(root.matrixWorld).invert();
  const combined = new THREE.Matrix4();
  const vector = new THREE.Vector3();
  const meshEntries: { mesh: THREE.Mesh; distances: Float32Array }[] = [];
  root.traverse((child) => {
    const mesh = child as THREE.Mesh;
    if (!mesh.isMesh || !mesh.geometry) return;
    const position = mesh.geometry.getAttribute("position");
    if (!position || position.count === 0) return;
    if (inverse) combined.multiplyMatrices(inverse, mesh.matrixWorld);
    else combined.copy(mesh.matrixWorld);
    const source = new Float32Array(position.count * 3);
    for (let index = 0; index < position.count; index += 1) {
      vector.fromBufferAttribute(position, index).applyMatrix4(combined);
      source[index * 3] = vector.x;
      source[index * 3 + 1] = vector.y;
      source[index * 3 + 2] = vector.z;
    }
    const distances = nearestDistances(source, cloud, cellSize);
    for (let index = 0; index < distances.length; index += 1) {
      const distance = distances[index];
      sum += distance;
      if (distance > max) max = distance;
      count += 1;
    }
    meshEntries.push({ mesh, distances });
  });
  if (count === 0) return null;
  const scale = Math.max(max, 1e-3);
  for (const { mesh, distances } of meshEntries) {
    if (!("originalColor" in mesh.userData)) {
      mesh.userData.originalColor = mesh.geometry.getAttribute("color") ?? null;
    }
    const colors = new Float32Array(distances.length * 3);
    for (let index = 0; index < distances.length; index += 1) {
      const norm = Math.min(1, distances[index] / scale);
      const tone = 1 - norm;
      colors[index * 3] = 0.72 + norm * 0.28;
      colors[index * 3 + 1] = 0.28 + tone * 0.52;
      colors[index * 3 + 2] = 0.22 + tone * 0.48;
    }
    mesh.geometry.setAttribute("color", new THREE.BufferAttribute(colors, 3));
  }
  return { mean: sum / count, max, count };
}

export function boundsOf(root: THREE.Object3D): { min: [number, number, number]; max: [number, number, number] } | null {
  syncWorldMatrices(root);
  const box = new THREE.Box3().setFromObject(root);
  if (box.isEmpty()) return null;
  return {
    min: [box.min.x, box.min.y, box.min.z],
    max: [box.max.x, box.max.y, box.max.z],
  };
}

function disposeMaterial(material: THREE.Material | THREE.Material[] | null | undefined) {
  if (!material) return;
  const list = Array.isArray(material) ? material : [material];
  for (const mat of list) {
    for (const value of Object.values(mat as unknown as Record<string, unknown>)) {
      if (value instanceof THREE.Texture) {
        value.dispose();
      }
    }
    mat.dispose();
  }
}

export function disposeObject3D(root: THREE.Object3D | null | undefined) {
  if (!root) return;
  const disposedMaterials = new Set<THREE.Material>();
  const disposeOnce = (material: THREE.Material | THREE.Material[] | null | undefined) => {
    if (!material) return;
    const list = Array.isArray(material) ? material : [material];
    for (const mat of list) {
      if (disposedMaterials.has(mat)) continue;
      disposedMaterials.add(mat);
      disposeMaterial(mat);
    }
  };
  root.traverse((child) => {
    const mesh = child as THREE.Mesh;
    if (!mesh.isMesh) return;
    mesh.geometry?.dispose();
    disposeOnce(mesh.material);
    disposeOnce(mesh.userData.original as THREE.Material | THREE.Material[] | undefined);
    disposeOnce(mesh.userData.generated as THREE.Material | THREE.Material[] | undefined);
    mesh.userData.original = undefined;
    mesh.userData.generated = undefined;
    mesh.userData.originalColor = undefined;
  });
}

export function bytesToBase64(bytes: Uint8Array): string {
  let binary = "";
  const chunk = 0x8000;
  for (let index = 0; index < bytes.length; index += chunk) {
    binary += String.fromCharCode(...bytes.subarray(index, index + chunk));
  }
  return btoa(binary);
}

export function clusterDecimate(positions: Float32Array, indices: Uint32Array, cell: number): {
  positions: Float32Array;
  indices: Uint32Array;
} {
  const size = Number.isFinite(cell) && cell > 0 ? cell : 1;
  const buckets = new Map<string, { sum: [number, number, number]; count: number; index: number }>();
  const remap = new Uint32Array(Math.floor(positions.length / 3));
  let next = 0;
  const count = Math.floor(positions.length / 3);
  for (let index = 0; index < count; index += 1) {
    const x = positions[index * 3];
    const y = positions[index * 3 + 1];
    const z = positions[index * 3 + 2];
    const key = `${Math.floor(x / size)},${Math.floor(y / size)},${Math.floor(z / size)}`;
    const bucket = buckets.get(key);
    if (bucket) {
      bucket.sum[0] += x;
      bucket.sum[1] += y;
      bucket.sum[2] += z;
      bucket.count += 1;
      remap[index] = bucket.index;
    } else {
      buckets.set(key, { sum: [x, y, z], count: 1, index: next });
      remap[index] = next;
      next += 1;
    }
  }
  const outPositions = new Float32Array(next * 3);
  for (const bucket of buckets.values()) {
    outPositions[bucket.index * 3] = bucket.sum[0] / bucket.count;
    outPositions[bucket.index * 3 + 1] = bucket.sum[1] / bucket.count;
    outPositions[bucket.index * 3 + 2] = bucket.sum[2] / bucket.count;
  }
  const outIndices: number[] = [];
  for (let index = 0; index + 2 < indices.length; index += 3) {
    const a = remap[indices[index]];
    const b = remap[indices[index + 1]];
    const c = remap[indices[index + 2]];
    if (a !== b && b !== c && a !== c) outIndices.push(a, b, c);
  }
  return { positions: outPositions, indices: new Uint32Array(outIndices) };
}
