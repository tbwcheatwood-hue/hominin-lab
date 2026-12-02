import * as THREE from "three";
import { nearestDistances } from "./surface";

export function sampleLocalPoints(root: THREE.Object3D, maxPoints: number): number[][] {
  const positions: number[][] = [];
  root.updateWorldMatrix(true, true);
  const inverse = new THREE.Matrix4().copy(root.matrixWorld).invert();
  root.traverse((child) => {
    const mesh = child as THREE.Mesh;
    if (!mesh.isMesh || !mesh.geometry) return;
    const attribute = mesh.geometry.getAttribute("position");
    if (!attribute) return;
    const stride = Math.max(1, Math.floor(attribute.count / maxPoints));
    const vector = new THREE.Vector3();
    for (let index = 0; index < attribute.count; index += stride) {
      vector.fromBufferAttribute(attribute, index).applyMatrix4(mesh.matrixWorld).applyMatrix4(inverse);
      positions.push([vector.x, vector.y, vector.z]);
      if (positions.length >= maxPoints) return;
    }
  });
  return positions;
}

export function geometryToStl(root: THREE.Object3D): Uint8Array {
  const triangles: number[] = [];
  root.updateWorldMatrix(true, true);
  root.traverse((child) => {
    const mesh = child as THREE.Mesh;
    if (!mesh.isMesh || !mesh.geometry) return;
    const geometry = mesh.geometry.index ? mesh.geometry.toNonIndexed() : mesh.geometry;
    const position = geometry.getAttribute("position");
    const vector = new THREE.Vector3();
    for (let index = 0; index < position.count; index += 3) {
      for (let vertex = 0; vertex < 3; vertex += 1) {
        vector.fromBufferAttribute(position, index + vertex).applyMatrix4(mesh.matrixWorld);
        triangles.push(vector.x, vector.y, vector.z);
      }
    }
    if (mesh.geometry.index) geometry.dispose();
  });
  const count = triangles.length / 9;
  const bytes = new Uint8Array(84 + count * 50);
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

export function paintNearest(root: THREE.Object3D, target: number[][]): { mean: number; max: number; count: number } | null {
  const cloud = new Float32Array(target.length * 3);
  target.forEach((point, index) => {
    cloud[index * 3] = point[0];
    cloud[index * 3 + 1] = point[1];
    cloud[index * 3 + 2] = point[2];
  });
  let count = 0;
  let sum = 0;
  let max = 0;
  root.updateWorldMatrix(true, true);
  const inverse = new THREE.Matrix4().copy(root.matrixWorld).invert();
  const vector = new THREE.Vector3();
  root.traverse((child) => {
    const mesh = child as THREE.Mesh;
    if (!mesh.isMesh) return;
    const position = mesh.geometry.getAttribute("position");
    const limit = Math.min(position.count, 30000);
    const source = new Float32Array(limit * 3);
    for (let index = 0; index < limit; index += 1) {
      vector.fromBufferAttribute(position, index).applyMatrix4(mesh.matrixWorld).applyMatrix4(inverse);
      source[index * 3] = vector.x;
      source[index * 3 + 1] = vector.y;
      source[index * 3 + 2] = vector.z;
    }
    const distances = nearestDistances(source, cloud, 8);
    const colors = new Float32Array(position.count * 3);
    for (let index = 0; index < position.count; index += 1) {
      const distance = index < limit ? distances[index] : distances[distances.length - 1];
      const tone = Math.max(0, 1 - distance / 40);
      colors[index * 3] = 0.75 + (1 - tone) * 0.25;
      colors[index * 3 + 1] = 0.62 * tone + 0.35;
      colors[index * 3 + 2] = 0.45 * tone + 0.3;
      sum += distance;
      max = Math.max(max, distance);
      count += 1;
    }
    mesh.geometry.setAttribute("color", new THREE.BufferAttribute(colors, 3));
  });
  if (count === 0) return null;
  return { mean: sum / count, max, count };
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
  const size = cell > 0 ? cell : 1;
  const buckets = new Map<string, { sum: [number, number, number]; count: number; index: number }>();
  const remap: number[] = [];
  let next = 0;
  const count = positions.length / 3;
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
  for (let index = 0; index < indices.length; index += 3) {
    const a = remap[indices[index]];
    const b = remap[indices[index + 1]];
    const c = remap[indices[index + 2]];
    if (a !== b && b !== c && a !== c) outIndices.push(a, b, c);
  }
  return { positions: outPositions, indices: new Uint32Array(outIndices) };
}
