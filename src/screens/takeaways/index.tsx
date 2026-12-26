import { BagIcon } from '@/components/ui/icons';
import { getLocale, useTranslation } from '@/shared/hooks/use-translation';
import type { ITakeaway } from '@/shared/interfaces/emulator';
import { BUTTON } from '@/shared/styles/patterns';

interface ITakeawaysScreenProps {
  orders: ITakeaway[] | null;
  needsSetup: boolean;
  openSettings: () => void;
}

export function TakeawaysScreen({
  orders,
  needsSetup,
  openSettings,
}: ITakeawaysScreenProps) {
  const { t } = useTranslation();
  if (orders === null) return null;
  if (!orders.length) {
    return (
      <div
        role="status"
        className="flex flex-1 flex-col items-center justify-center gap-2 px-6 text-center"
      >
        <span className="mb-1 text-muted [&>svg]:size-8">
          <BagIcon />
        </span>
        <p className="font-medium text-ink">{t('orders.empty')}</p>
        <p className="max-w-sm text-sm text-muted">
          {t(needsSetup ? 'orders.setup' : 'orders.waiting')}
        </p>
        {needsSetup && (
          <button
            type="button"
            className={`${BUTTON} mt-2`}
            onClick={openSettings}
          >
            {t('orders.openSettings')}
          </button>
        )}
      </div>
    );
  }

  const clock = new Intl.DateTimeFormat(getLocale(), {
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
    hourCycle: 'h23',
  });
  return (
    <ol
      aria-label={t('orders.delivery')}
      aria-live="polite"
      aria-relevant="additions text"
      className="mx-auto flex w-full max-w-3xl flex-col gap-4 px-4 py-5"
    >
      {orders.map((order) => (
        <li
          key={order.id}
          className="rounded-lg border border-border bg-raised px-5 py-4 select-text"
        >
          <div className="flex flex-wrap items-center justify-between gap-2 border-b border-border pb-3">
            <h2 className="text-lg font-bold text-ink">
              {t(`orders.${order.platform}`)}
              <span className="tabular-nums">#{order.serial}</span>
              {order.items.length > 0 && (
                <span className="text-base font-medium">
                  {t('orders.count', { count: order.items.length })}
                </span>
              )}
            </h2>
            <time
              className="text-xs text-muted tabular-nums"
              dateTime={new Date(order.received_at).toISOString()}
            >
              {clock.format(order.received_at)}
            </time>
          </div>
          {order.items.length ? (
            <ol className="mt-3 flex flex-col gap-2 text-base leading-7 text-ink">
              {order.items.map((item) => (
                <li className="flex items-baseline" key={item.number}>
                  <span className="shrink-0 font-medium tabular-nums">
                    {t('orders.number', { number: item.number })}
                  </span>
                  <span className="min-w-0 [overflow-wrap:anywhere]">
                    {item.specs && (
                      <strong className="text-accent">{item.specs}</strong>
                    )}
                    <strong className="inline-block text-warning tabular-nums">
                      {t('orders.quantity', { quantity: item.quantity })}
                    </strong>
                    {item.name}
                  </span>
                </li>
              ))}
            </ol>
          ) : (
            <p className="mt-3 text-sm text-warning">{t('orders.review')}</p>
          )}
        </li>
      ))}
    </ol>
  );
}
