import * as THREE from "three";
import { describe, expect, it } from "vitest";
import {
  clusterDecimate,
  decimateToStl,
  disposeObject3D,
  geometryToStl,
  paintNearest,
  sampleLocalPoints,
  samplePointsWithNormals,
  sampleWorldPoints,
} from "./meshio";

function makeTriangleGroup(offsetX = 0, withNormals = true): THREE.Group {
  const holder = new THREE.Group();
  holder.matrixAutoUpdate = false;
  holder.matrix.makeTranslation(offsetX, 0, 0);
  const scaleGroup = new THREE.Group();
  scaleGroup.scale.setScalar(2);
  const geo = new THREE.BufferGeometry();
  geo.setAttribute("position", new THREE.Float32BufferAttribute([0, 0, 0, 1, 0, 0, 0, 1, 0], 3));
  if (withNormals) {
    geo.setAttribute("normal", new THREE.Float32BufferAttribute([0, 0, 1, 0, 0, 1, 0, 0, 1], 3));
  }
  const mesh = new THREE.Mesh(geo, new THREE.MeshStandardMaterial());
  scaleGroup.add(mesh);
  holder.add(scaleGroup);
  return holder;
}

describe("meshio sampling, alignment heatmaps, decimation, and disposal", () => {
  it("distinguishes local scaled space from aligned world space", () => {
    const group = makeTriangleGroup(50);
    const local = sampleLocalPoints(group, 10);
    const world = sampleWorldPoints(group, 10);
    expect(local[0]).toEqual([0, 0, 0]);
    expect(local[1]).toEqual([2, 0, 0]);
    expect(world[0]).toEqual([50, 0, 0]);
    expect(world[1]).toEqual([52, 0, 0]);
  });

  it("samples normals only when present and transforms them cleanly", () => {
    const withNorm = makeTriangleGroup(10, true);
    const res1 = samplePointsWithNormals(withNorm, 10, true);
    expect(res1.points).toHaveLength(3);
    expect(res1.normals).toHaveLength(3);
    expect(res1.normals?.[0]).toEqual([0, 0, 1]);

    const withoutNorm = makeTriangleGroup(10, false);
    const res2 = samplePointsWithNormals(withoutNorm, 10, true);
    expect(res2.normals).toBeNull();
  });

  it("paints nearest distances using aligned world coordinates when requested", () => {
    const group = makeTriangleGroup(100);
    const target = [
      [100, 0, 0],
      [102, 0, 0],
      [100, 2, 0],
    ];
    const aligned = paintNearest(group, target, true);
    expect(aligned).not.toBeNull();
    expect(aligned!.mean).toBeCloseTo(0, 5);
    expect(aligned!.max).toBeCloseTo(0, 5);

    const unaligned = paintNearest(group, target, false);
    expect(unaligned!.mean).toBeGreaterThan(95);
  });

  it("produces valid binary STL from geometryToStl and decimateToStl", () => {
    const group = makeTriangleGroup(0);
    const stl = geometryToStl(group);
    expect(stl.byteLength).toBe(84 + 50);
    const view = new DataView(stl.buffer);
    expect(view.getUint32(80, true)).toBe(1);

    const decimated = decimateToStl(group, 0.5);
    expect(decimated).not.toBeNull();
    expect(decimated!.faces).toBe(1);
    expect(decimated!.bytes.byteLength).toBe(84 + 50);
  });

  it("clusterDecimate merges vertices inside the same voxel cell", () => {
    const positions = new Float32Array([0, 0, 0, 0.1, 0, 0, 5, 0, 0, 0, 5, 0]);
    const indices = new Uint32Array([0, 2, 3, 1, 2, 3]);
    const res = clusterDecimate(positions, indices, 1.0);
    expect(res.positions.length / 3).toBe(3);
    expect(res.indices.length / 3).toBe(2);
  });

  it("disposeObject3D clears generated and original material references", () => {
    const group = makeTriangleGroup(0);
    const mesh = group.children[0].children[0] as THREE.Mesh;
    mesh.userData.original = mesh.material;
    mesh.userData.generated = new THREE.MeshBasicMaterial();
    disposeObject3D(group);
    expect(mesh.userData.original).toBeUndefined();
    expect(mesh.userData.generated).toBeUndefined();
  });
});
