import { useEffect, useState } from 'react';

import { getTakeawayStatus } from '@/shared/api/emulator';
import { useTranslation } from '@/shared/hooks/use-translation';
import type { ITakeawayStatus } from '@/shared/interfaces/emulator';

interface ITakeawaySettingsProps {
  enabled: boolean;
  onChange: (enabled: boolean) => void;
}

export function TakeawayStatus() {
  const { t } = useTranslation();
  const [status, setStatus] = useState<ITakeawayStatus>('connecting');

  useEffect(() => {
    let active = true;
    let timer: number | undefined;
    async function refresh() {
      const next = await getTakeawayStatus().catch(() => 'failed' as const);
      if (!active) return;
      setStatus(next);
      timer = window.setTimeout(() => void refresh(), 2500);
    }
    void refresh();
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, []);

  return (
    <p role="status" className="flex items-center gap-2 text-sm text-ink">
      <span
        aria-hidden
        className={
          status === 'listening'
            ? 'size-2 shrink-0 rounded-full bg-success'
            : 'size-2 shrink-0 rounded-full bg-muted'
        }
      />
      {t(`settings.takeaway.${status}`)}
    </p>
  );
}

export function TakeawaySettings({
  enabled,
  onChange,
}: ITakeawaySettingsProps) {
  const { t } = useTranslation();
  return (
    <fieldset className="flex flex-col gap-2">
      <legend className="mb-2 text-sm font-semibold text-ink">
        {t('settings.takeaway.title')}
      </legend>
      <label className="flex items-center gap-2 text-sm text-ink">
        <input
          type="checkbox"
          checked={enabled}
          onChange={(event) => onChange(event.target.checked)}
        />
        {t('settings.takeaway.label')}
      </label>
      <p className="text-xs text-muted">{t('settings.takeaway.hint')}</p>
      {enabled && <TakeawayStatus />}
    </fieldset>
  );
}
