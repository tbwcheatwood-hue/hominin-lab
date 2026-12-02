export type TimeSpan = { minMa: number | null; maxMa: number | null };

export function spanWidth(
  span: TimeSpan,
  viewMin: number,
  viewMax: number,
): { left: number; width: number } | null {
  if (span.minMa == null || span.maxMa == null || viewMax <= viewMin) return null;
  const older = Math.min(viewMax, span.maxMa);
  const younger = Math.max(viewMin, span.minMa);
  if (older < viewMin || younger > viewMax || older < younger) return null;
  const scale = 100 / (viewMax - viewMin);
  const left = (viewMax - older) * scale;
  const width = Math.max((older - younger) * scale, 0.4);
  return { left, width };
}

export function periodAt(periods: { name: string; minMa: number; maxMa: number; parentId: string | null }[], ma: number) {
  return periods
    .filter((period) => period.parentId == null && ma <= period.maxMa && ma >= period.minMa)
    .map((period) => period.name);
}
