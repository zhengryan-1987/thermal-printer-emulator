import { expect, test } from 'vitest';
import { packDots } from './print-order';

test('maps opaque ink, white and transparent paper to printer dots', () => {
  const pixels = new Uint8ClampedArray(64);
  pixels[3] = 255;
  pixels[31] = 255;
  pixels.fill(255, 32, 36);
  pixels[39] = 200;
  expect([...packDots(pixels)]).toEqual([129, 64]);
});
