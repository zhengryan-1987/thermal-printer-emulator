import { expect, test } from 'vitest';
import { anchoredTop, newestFirst } from './receipt-order';

test('displays newest first without reversing the shared list', () => {
  const receipts = Object.freeze([1, 2, 3]);
  expect(newestFirst(receipts)).toEqual([3, 2, 1]);
  expect(receipts).toEqual([1, 2, 3]);
});

test('keeps a visible order in place across arrivals, growth and eviction', () => {
  const before = new Map([
    [3, 0],
    [2, 300],
    [1, 600],
  ]);
  const after = new Map([
    [4, 0],
    [3, 120],
    [2, 520],
  ]);
  expect(anchoredTop(before, after, 350)).toBe(570);
  expect(anchoredTop(before, after, 110)).toBe(230);
  expect(anchoredTop(before, new Map(), 350)).toBe(0);
});
