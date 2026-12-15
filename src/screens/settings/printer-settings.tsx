import { useEffect, useId, useState } from 'react';
import {
  listPrinters,
  testLocalPrinter,
  type IPrinterChoice,
} from '@/shared/api/emulator';
import {
  useTranslation,
  type TranslationScope,
} from '@/shared/hooks/use-translation';
import type { ISettings, ISettingsChange } from '@/shared/interfaces/emulator';
import { BUTTON, FIELD } from '@/shared/styles/patterns';
import { uiErrorKey } from '@/shared/utils/ui-error';

export function PrinterSettings({
  selected,
  update,
}: {
  selected: string;
  update: (change: ISettingsChange) => Promise<ISettings>;
}) {
  const { t } = useTranslation();
  const id = useId();
  const [scan, setScan] = useState(0);
  const [devices, setDevices] = useState<IPrinterChoice[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState<TranslationScope | null>(null);
  useEffect(() => {
    let active = true;
    listPrinters()
      .then((list) => {
        if (active) setDevices(list);
      })
      .catch(() => {
        if (active) {
          setDevices([]);
          setStatus('receipts.errors.printer');
        }
      });
    return () => {
      active = false;
    };
  }, [scan]);
  const present = devices?.some((device) => device.id === selected);
  const run = async (printer?: string) => {
    setBusy(true);
    setStatus(null);
    try {
      if (printer === undefined) {
        await testLocalPrinter(selected);
        setStatus('settings.stripSent');
      } else await update({ printer });
    } catch (reason) {
      setStatus(uiErrorKey(reason));
    } finally {
      setBusy(false);
    }
  };
  return (
    <fieldset
      className="flex min-w-0 flex-col gap-2"
      disabled={busy || devices === null}
    >
      <label className="text-sm font-semibold text-ink" htmlFor={id}>
        {t('settings.printer')}
      </label>
      <select
        id={id}
        className={FIELD}
        value={selected}
        onChange={(event) => void run(event.target.value)}
      >
        <option value="">{t('settings.selectPrinter')}</option>
        {selected && !present && (
          <option value={selected} disabled>
            {t(
              devices === null ? 'settings.scanning' : 'settings.disconnected',
            )}
          </option>
        )}
        {[true, false].map((usb) => {
          const group = devices?.filter((device) => device.usb === usb);
          return group?.length ? (
            <optgroup
              key={String(usb)}
              label={t(usb ? 'settings.usb' : 'settings.queues')}
            >
              {group.map((device) => (
                <option key={device.id} value={device.id}>
                  {device.label}
                </option>
              ))}
            </optgroup>
          ) : null;
        })}
      </select>
      <div className="flex flex-wrap gap-2">
        <button
          type="button"
          className={BUTTON}
          onClick={() => {
            setDevices(null);
            setStatus(null);
            setScan((n) => n + 1);
          }}
        >
          {t(devices === null ? 'settings.scanning' : 'settings.refresh')}
        </button>
        <button
          type="button"
          className={BUTTON}
          disabled={!present}
          onClick={() => void run()}
        >
          {t('settings.testStrip')}
        </button>
      </div>
      <p role="status" className="text-xs text-ink">
        {status
          ? t(status)
          : devices && !devices.some((d) => d.usb)
            ? t('settings.noUsb')
            : null}
      </p>
      <p className="text-xs text-muted">{t('settings.printerHint')}</p>
    </fieldset>
  );
}
