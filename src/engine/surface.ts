export function nearestDistances(source: Float32Array, target: Float32Array, cell: number): Float32Array {
  const size = cell > 0 ? cell : 1;
  const grid = new Map<string, number[]>();
  const targetCount = target.length / 3;
  for (let index = 0; index < targetCount; index += 1) {
    const key = cellKey(target[index * 3], target[index * 3 + 1], target[index * 3 + 2], size);
    const bucket = grid.get(key);
    if (bucket) bucket.push(index);
    else grid.set(key, [index]);
  }
  const distances = new Float32Array(source.length / 3);
  for (let index = 0; index < distances.length; index += 1) {
    const x = source[index * 3];
    const y = source[index * 3 + 1];
    const z = source[index * 3 + 2];
    const cx = Math.floor(x / size);
    const cy = Math.floor(y / size);
    const cz = Math.floor(z / size);
    let best = Number.POSITIVE_INFINITY;
    for (let ix = -1; ix <= 1; ix += 1) {
      for (let iy = -1; iy <= 1; iy += 1) {
        for (let iz = -1; iz <= 1; iz += 1) {
          const bucket = grid.get(`${cx + ix},${cy + iy},${cz + iz}`);
          if (!bucket) continue;
          for (const targetIndex of bucket) {
            const dx = x - target[targetIndex * 3];
            const dy = y - target[targetIndex * 3 + 1];
            const dz = z - target[targetIndex * 3 + 2];
            const distance = Math.hypot(dx, dy, dz);
            if (distance < best) best = distance;
          }
        }
      }
    }
    if (!Number.isFinite(best)) {
      for (let targetIndex = 0; targetIndex < targetCount; targetIndex += 1) {
        const distance = Math.hypot(
          x - target[targetIndex * 3],
          y - target[targetIndex * 3 + 1],
          z - target[targetIndex * 3 + 2],
        );
        if (distance < best) best = distance;
      }
    }
    distances[index] = best;
  }
  return distances;
}

function cellKey(x: number, y: number, z: number, size: number): string {
  return `${Math.floor(x / size)},${Math.floor(y / size)},${Math.floor(z / size)}`;
}
