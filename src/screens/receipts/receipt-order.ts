/** The bridge sends oldest first. Keep its array intact for notification tracking. */
export function newestFirst<T>(items: readonly T[]): T[] {
  return [...items].reverse();
}

/** Offsets are in display order. Anchor the card crossing the viewport's top edge. */
export function anchoredTop(
  previous: ReadonlyMap<number, number>,
  next: ReadonlyMap<number, number>,
  scrollTop: number,
): number {
  let delta: number | undefined;
  for (const [id, top] of previous) {
    const moved = next.get(id);
    if (moved === undefined) continue;
    if (top > scrollTop && delta !== undefined) break;
    delta = moved - top;
    if (top > scrollTop) break;
  }
  return delta === undefined ? 0 : Math.max(0, scrollTop + delta);
}
