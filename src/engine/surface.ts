export function nearestDistances(source: Float32Array, target: Float32Array, cell: number): Float32Array {
  const size = Number.isFinite(cell) && cell > 0 ? cell : 1;
  const targetCount = Math.floor(target.length / 3);
  const sourceCount = Math.floor(source.length / 3);
  const distances = new Float32Array(sourceCount);
  if (targetCount === 0) {
    distances.fill(Number.POSITIVE_INFINITY);
    return distances;
  }
  const grid = new Map<string, number[]>();
  for (let index = 0; index < targetCount; index += 1) {
    const key = cellKey(target[index * 3], target[index * 3 + 1], target[index * 3 + 2], size);
    const bucket = grid.get(key);
    if (bucket) bucket.push(index);
    else grid.set(key, [index]);
  }
  for (let index = 0; index < sourceCount; index += 1) {
    const x = source[index * 3];
    const y = source[index * 3 + 1];
    const z = source[index * 3 + 2];
    const cx = Math.floor(x / size);
    const cy = Math.floor(y / size);
    const cz = Math.floor(z / size);
    let bestSq = Number.POSITIVE_INFINITY;
    let resolved = false;
    for (let radius = 1; radius <= 6; radius += 1) {
      for (let ix = -radius; ix <= radius; ix += 1) {
        for (let iy = -radius; iy <= radius; iy += 1) {
          for (let iz = -radius; iz <= radius; iz += 1) {
            if (radius > 1 && Math.max(Math.abs(ix), Math.abs(iy), Math.abs(iz)) !== radius) {
              continue;
            }
            const bucket = grid.get(`${cx + ix},${cy + iy},${cz + iz}`);
            if (!bucket) continue;
            for (const targetIndex of bucket) {
              const dx = x - target[targetIndex * 3];
              const dy = y - target[targetIndex * 3 + 1];
              const dz = z - target[targetIndex * 3 + 2];
              const distSq = dx * dx + dy * dy + dz * dz;
              if (distSq < bestSq) bestSq = distSq;
            }
          }
        }
      }
      const bound = radius * size;
      if (bestSq <= bound * bound) {
        resolved = true;
        break;
      }
    }
    if (!resolved) {
      for (let targetIndex = 0; targetIndex < targetCount; targetIndex += 1) {
        const dx = x - target[targetIndex * 3];
        const dy = y - target[targetIndex * 3 + 1];
        const dz = z - target[targetIndex * 3 + 2];
        const distSq = dx * dx + dy * dy + dz * dz;
        if (distSq < bestSq) bestSq = distSq;
      }
    }
    distances[index] = Math.sqrt(bestSq);
  }
  return distances;
}

function cellKey(x: number, y: number, z: number, size: number): string {
  return `${Math.floor(x / size)},${Math.floor(y / size)},${Math.floor(z / size)}`;
}
