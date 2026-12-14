import { useId, useState } from 'react';

import { testPush } from '@/shared/api/app';
import {
  useTranslation,
  type TranslationScope,
} from '@/shared/hooks/use-translation';
import type { ISettings, ISettingsChange } from '@/shared/interfaces/emulator';
import { BUTTON, FIELD } from '@/shared/styles/patterns';
import { uiErrorKey } from '@/shared/utils/ui-error';

const PREFIX = {
  bark: 'https://api.day.app/',
  wecom: 'https://qyapi.weixin.qq.com/cgi-bin/webhook/send?key=',
  feishu: 'https://open.feishu.cn/open-apis/bot/v2/hook/',
};

export function PushSettings({
  saved,
  update,
}: {
  saved: ISettings['push'];
  update: (change: ISettingsChange) => Promise<ISettings>;
}) {
  const { t } = useTranslation();
  const id = useId();
  const [draft, setDraft] = useState(saved);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<TranslationScope | null>(null);
  const { channel, url } = draft;
  const changed = saved.channel !== channel || saved.url !== url;
  const valid =
    channel === 'off' ||
    (url.startsWith(PREFIX[channel]) &&
      /^[A-Za-z0-9_-]+$/.test(url.slice(PREFIX[channel].length)));
  const run = async (test: boolean) => {
    setBusy(true);
    setMessage(null);
    try {
      if (test) await testPush();
      else await update({ push: draft });
      setMessage(test ? 'settings.push.sent' : 'settings.push.saved');
    } catch (error) {
      setMessage(uiErrorKey(error));
    } finally {
      setBusy(false);
    }
  };
  return (
    <fieldset disabled={busy} className="flex flex-col gap-2">
      <legend className="mb-2 text-sm font-semibold text-ink">
        {t('settings.push.label')}
      </legend>
      <select
        className={FIELD}
        aria-label={t('settings.push.label')}
        value={channel}
        onChange={(event) => {
          const next = event.target.value as ISettings['push']['channel'];
          setDraft(next === saved.channel ? saved : { channel: next, url: '' });
          setMessage(null);
        }}
      >
        <option value="off">{t('settings.push.off')}</option>
        <option value="bark">Bark</option>
        <option value="wecom">{t('settings.push.wecom')}</option>
        <option value="feishu">{t('settings.push.feishu')}</option>
      </select>
      {channel !== 'off' && (
        <>
          <label htmlFor={id} className="text-sm text-ink">
            {t('settings.push.url')}
          </label>
          <input
            id={id}
            type="password"
            autoComplete="off"
            spellCheck={false}
            value={url}
            className={FIELD}
            maxLength={1024}
            aria-invalid={!!url && !valid}
            onChange={(event) => {
              setDraft({ channel, url: event.target.value.trim() });
              setMessage(null);
            }}
          />
          <p className="break-all text-xs text-muted">{PREFIX[channel]}…</p>
          <p className="text-xs text-muted">{t('settings.push.hint')}</p>
        </>
      )}
      <div className="flex flex-wrap gap-2">
        <button
          className={BUTTON}
          type="button"
          disabled={!valid || !changed}
          onClick={() => void run(false)}
        >
          {t('settings.port.apply')}
        </button>
        {channel !== 'off' && (
          <button
            className={BUTTON}
            type="button"
            disabled={changed || !valid}
            onClick={() => void run(true)}
          >
            {t('settings.push.test')}
          </button>
        )}
      </div>
      <p className="text-xs text-muted" role="status">
        {busy
          ? t('settings.push.working')
          : message
            ? t(message)
            : !valid && url
              ? t('settings.errors.push')
              : changed
                ? t('settings.push.pending')
                : null}
      </p>
    </fieldset>
  );
}
