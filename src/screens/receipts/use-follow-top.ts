import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type RefObject,
} from 'react';

import type { IReceiptSummary } from '@/shared/interfaces/emulator';
import {
  easeOutCubic,
  feedDuration,
  prefersReducedMotion,
} from '@/shared/utils/paper-feed';

import { anchoredTop } from './receipt-order';

const NEAR_TOP = 16;

export function useFollowTop(
  scrollerRef: RefObject<HTMLElement | null>,
  attached: HTMLElement | null,
  receipts: IReceiptSummary[] | null,
  /** Paper zoom: CSS pixels per dot. The feed's speed is in printer dots. */
  scale: number,
) {
  const atTopRef = useRef(true);
  /** Newest id seen: ids only grow, so arrivals are counted right at the 100 limit too. */
  const newestIdRef = useRef(-1);
  /** Each receipt's offsetTop after the last change, to see what moved. */
  const topsRef = useRef(new Map<number, number>());
  /** scrollTop as of the last scroll event: from before the browser clamps it to a shorter
   * list (scroll events come after layout). */
  const lastScrollTopRef = useRef(0);
  const frameRef = useRef<number | null>(null);
  const [unseen, setUnseen] = useState(0);

  const stopFeed = useCallback(() => {
    if (frameRef.current !== null) cancelAnimationFrame(frameRef.current);
    frameRef.current = null;
  }, []);

  const returnToTop = useCallback(() => {
    const element = scrollerRef.current;
    if (!element) return;
    stopFeed();
    const from = element.scrollTop;
    if (from <= 0 || prefersReducedMotion()) {
      element.scrollTop = 0;
      return;
    }
    const distance = from;
    const duration = feedDuration(distance / scale);
    const startedAt = performance.now();
    const step = (now: number) => {
      const progress = Math.min(1, (now - startedAt) / duration);
      element.scrollTop = from * (1 - easeOutCubic(progress));
      frameRef.current = progress < 1 ? requestAnimationFrame(step) : null;
    };
    frameRef.current = requestAnimationFrame(step);
  }, [scrollerRef, stopFeed, scale]);

  useEffect(() => {
    const element = scrollerRef.current;
    if (!element) return;
    const onScroll = () => {
      lastScrollTopRef.current = element.scrollTop;
      if (frameRef.current !== null) return;
      atTopRef.current = element.scrollTop <= NEAR_TOP;
      if (atTopRef.current) setUnseen(0);
    };
    // The user takes over: stop feeding, then the scroll position decides again.
    const onUserScroll = () => {
      stopFeed();
      onScroll();
    };
    element.addEventListener('scroll', onScroll, { passive: true });
    element.addEventListener('wheel', onUserScroll, { passive: true });
    element.addEventListener('touchstart', onUserScroll, { passive: true });
    // Also a drag of the scrollbar, which sends no wheel event (a click on a card does not
    // count: it would stop the paper halfway).
    const onPointerDown = (event: PointerEvent) => {
      if (event.target === element && event.offsetX >= element.clientWidth) {
        onUserScroll();
      }
    };
    element.addEventListener('pointerdown', onPointerDown);
    element.addEventListener('keydown', onUserScroll);
    return () => {
      element.removeEventListener('scroll', onScroll);
      element.removeEventListener('wheel', onUserScroll);
      element.removeEventListener('touchstart', onUserScroll);
      element.removeEventListener('pointerdown', onPointerDown);
      element.removeEventListener('keydown', onUserScroll);
      stopFeed();
    };
  }, [scrollerRef, attached, stopFeed]);

  useLayoutEffect(() => {
    const element = scrollerRef.current;
    if (!receipts) return;
    if (receipts.length === 0 || !element) {
      // Cleared (the list unmounts): the next receipt starts at the top, nothing unseen.
      atTopRef.current = true;
      topsRef.current = new Map();
      setUnseen(0);
      return;
    }
    const added = receipts.filter(
      (receipt) => receipt.id > newestIdRef.current,
    ).length;
    newestIdRef.current = Math.max(
      newestIdRef.current,
      ...receipts.map((receipt) => receipt.id),
    );
    const nextTops = new Map<number, number>();
    const origin = element.getBoundingClientRect().top - element.scrollTop;
    for (const item of element.querySelectorAll<HTMLElement>(
      '[data-receipt-id]',
    )) {
      nextTops.set(
        Number(item.dataset.receiptId),
        item.getBoundingClientRect().top - origin,
      );
    }
    if (!atTopRef.current) {
      element.scrollTop = anchoredTop(
        topsRef.current,
        nextTops,
        lastScrollTopRef.current,
      );
      lastScrollTopRef.current = element.scrollTop;
      if (element.scrollTop <= NEAR_TOP) {
        atTopRef.current = true;
        setUnseen(0);
      } else if (added > 0) {
        setUnseen((previous) => previous + added);
      }
    } else if (frameRef.current === null && added > 0) {
      element.scrollTop = 0;
    }
    topsRef.current = nextTops;
  }, [scrollerRef, attached, receipts, scale]);

  const jumpToTop = useCallback(() => {
    atTopRef.current = true;
    setUnseen(0);
    returnToTop();
  }, [returnToTop]);

  return { unseen, jumpToTop };
}
