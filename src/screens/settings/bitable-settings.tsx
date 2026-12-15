import { useEffect, useId, useState } from 'react';
import {
  bitableStatus,
  configureBitable,
  type BitableAction,
  type IBitableStatus,
} from '@/shared/api/bitable';
import {
  useTranslation,
  type TranslationScope,
} from '@/shared/hooks/use-translation';
import { BUTTON, FIELD } from '@/shared/styles/patterns';
import { uiErrorKey } from '@/shared/utils/ui-error';

export function BitableSettings() {
  const { t } = useTranslation();
  const id = useId();
  const [status, setStatus] = useState<IBitableStatus>();
  const [draft, setDraft] = useState({ appId: '', secret: '', base: '' });
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<TranslationScope | null>(null);
  useEffect(() => {
    let live = true;
    async function read(first = false) {
      try {
        const s = await bitableStatus();
        if (!live) return;
        setStatus(s);
        if (first) setDraft({ appId: s.app_id, secret: '', base: s.base });
      } catch (e) {
        if (live) setMessage(uiErrorKey(e));
      }
    }
    void read(true);
    const timer = setInterval(() => void read(), 5000);
    return () => {
      live = false;
      clearInterval(timer);
    };
  }, []);
  async function run(action: BitableAction) {
    setBusy(true);
    setMessage(null);
    try {
      const s = await configureBitable(
        action,
        draft.appId.trim(),
        draft.secret.trim(),
        draft.base.trim(),
      );
      setStatus(s);
      if (action === 'init' || action === 'disable')
        setDraft({ appId: s.app_id, secret: '', base: s.base });
      if (action === 'test') setMessage('bitable.ok');
    } catch (e) {
      setMessage(uiErrorKey(e));
    } finally {
      setBusy(false);
    }
  }
  const valid =
    draft.appId.trim() &&
    draft.base.trim() &&
    (draft.secret.trim() || status?.enabled);
  return (
    <fieldset
      disabled={busy || !status}
      className="flex min-w-0 flex-col gap-2 border-t border-border pt-4"
    >
      <h3 className="font-medium">
        {t('bitable.title')}{' '}
        {status && t(status.enabled ? 'bitable.on' : 'bitable.off')}
      </h3>
      <p className="text-xs text-muted">{t('bitable.hint')}</p>
      {(['appId', 'secret', 'base'] as const).map((k) => (
        <label key={k} htmlFor={id + k} className="flex flex-col gap-1 text-sm">
          {t(`bitable.${k}`)}
          <input
            id={id + k}
            className={FIELD}
            type={k === 'secret' ? 'password' : 'text'}
            autoComplete="off"
            spellCheck={false}
            value={draft[k]}
            placeholder={
              k === 'secret' && status?.enabled ? t('bitable.keep') : ''
            }
            onChange={(e) => {
              setDraft({ ...draft, [k]: e.target.value });
              setMessage(null);
            }}
          />
        </label>
      ))}
      <div className="flex flex-wrap gap-2">
        {(['test', 'init'] as const).map((a) => (
          <button
            type="button"
            key={a}
            disabled={!valid}
            className={BUTTON}
            onClick={() => void run(a)}
          >
            {t(`bitable.${a}`)}
          </button>
        ))}
      </div>
      {status?.enabled && (
        <>
          <p className="text-xs">
            {t('bitable.count')} {status.synced} / {status.pending} /{' '}
            {status.skipped}
          </p>
          <p className="text-xs text-muted">{t('bitable.warn')}</p>
          <button
            type="button"
            disabled={!status.pending}
            className={BUTTON}
            onClick={() => void run('retry')}
          >
            {t('bitable.retry')}
          </button>
        </>
      )}
      {(status?.enabled || status?.failed === 'bitable.storage') && (
        <button
          type="button"
          className={BUTTON}
          onClick={() => void run('disable')}
        >
          {t('bitable.disable')}
        </button>
      )}
      <div role="status" className="text-xs">
        {busy ? t('bitable.busy') : message && t(message)}
        {status?.failed && <p>{t(status.failed)}</p>}
      </div>
    </fieldset>
  );
}
