import { BagIcon, PrinterIcon } from '@/components/ui/icons';
import { useTranslation } from '@/shared/hooks/use-translation';
import { cn } from '@/shared/styles/cn';

export type IOrderTab = 'printer' | 'delivery';

interface IOrderTabsProps {
  active: IOrderTab;
  onChange: (tab: IOrderTab) => void;
  count: number;
}

export function OrderTabs({ active, onChange, count }: IOrderTabsProps) {
  const { t } = useTranslation();
  const tabs = ['printer', 'delivery'] as const;
  return (
    <div
      role="tablist"
      aria-label={t('orders.tabs')}
      className="flex shrink-0 items-center gap-5 border-b border-border bg-raised px-4"
    >
      {tabs.map((tab) => (
        <button
          key={tab}
          role="tab"
          type="button"
          id={`tab-${tab}`}
          aria-controls={`panel-${tab}`}
          aria-selected={tab === active}
          tabIndex={tab === active ? 0 : -1}
          onClick={() => onChange(tab)}
          onKeyDown={(event) => {
            let next: IOrderTab;
            switch (event.key) {
              case 'Home':
                next = 'printer';
                break;
              case 'End':
                next = 'delivery';
                break;
              case 'ArrowLeft':
              case 'ArrowRight':
                next = tab === 'delivery' ? 'printer' : 'delivery';
                break;
              default:
                return;
            }
            event.preventDefault();
            onChange(next);
            document.getElementById(`tab-${next}`)?.focus();
          }}
          className={cn(
            'flex h-11 cursor-pointer items-center gap-2 border-b-2 px-1 text-sm font-semibold outline-offset-[-3px] focus-visible:outline-2 focus-visible:outline-accent',
            active === tab
              ? 'border-accent text-accent'
              : 'border-transparent text-muted hover:text-ink',
          )}
        >
          {tab === 'printer' ? <PrinterIcon /> : <BagIcon />}
          {t(`orders.${tab}`)}
          {tab === 'delivery' && count > 0 && (
            <span
              aria-hidden
              className="rounded bg-accent/10 px-1.5 text-xs font-semibold text-accent tabular-nums"
            >
              {count}
            </span>
          )}
        </button>
      ))}
    </div>
  );
}
