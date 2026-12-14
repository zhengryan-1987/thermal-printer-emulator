import type { IReceiptView } from '@/shared/interfaces/emulator';
import { drawSlice } from './draw-receipt';
import { MAX_DRAWN_HEIGHT, positionBlocks, slices } from './receipt-layout';

export const HAS_SPOOLER =
  typeof navigator !== 'undefined' && navigator.userAgent.includes('Windows');

// Black dots are packed MSB first. Alpha accounts for the transparent paper background.
export function packDots(pixels: Uint8ClampedArray): Uint8Array {
  const bits = new Uint8Array(pixels.length / 32);
  for (let i = 0; i < bits.length; i++) {
    let byte = 0;
    for (let bit = 0; bit < 8; bit++) {
      const pos = i * 32 + bit * 4;
      if ((pixels[pos + 3] ?? 0) * (255 - (pixels[pos] ?? 255)) >= 128 * 255) {
        byte |= 128 >> bit;
      }
    }
    bits[i] = byte;
  }
  return bits;
}

export async function orderBitmap(view: IReceiptView): Promise<string> {
  const { positioned, height } = positionBlocks(view.blocks);
  if (height !== view.height || height < 1 || height > MAX_DRAWN_HEIGHT) {
    throw Object.assign(new Error('bitmap'), {
      key: 'receipts.errors.printer',
    });
  }
  const canvas = document.createElement('canvas');
  const parts: string[] = [];
  // 384 rows keep both supported widths divisible by three bytes for Base64.
  for (const [top, bottom] of slices(height, 384)) {
    drawSlice(
      canvas,
      positioned,
      view.width,
      top,
      bottom,
      1 / (window.devicePixelRatio || 1),
    );
    const ctx = canvas.getContext('2d');
    if (!ctx)
      throw Object.assign(new Error('bitmap'), {
        key: 'receipts.errors.printer',
      });
    const dots = packDots(
      ctx.getImageData(0, 0, canvas.width, canvas.height).data,
    );
    parts.push(btoa(String.fromCharCode(...dots)));
    if (parts.length % 8 === 0)
      await new Promise<void>((resolve) => setTimeout(resolve, 0));
  }
  return parts.join('');
}
