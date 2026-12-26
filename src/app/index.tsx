import { useCallback, useEffect, useRef, useState } from 'react';

import { ListenerFailureHint } from '@/app/listener-status';
import { OrderTabs, type IOrderTab } from '@/app/order-tabs';
import { StatusBar } from '@/app/status-bar';
import { UpdateBanner } from '@/app/update-banner';
import { IconButton } from '@/components/ui/icon-button';
import { GearIcon } from '@/components/ui/icons';
import { ReceiptsScreen } from '@/screens/receipts';
import { ClearButton } from '@/screens/receipts/clear-button';
import { TestReceiptButton } from '@/screens/receipts/test-receipt-button';
import { SettingsPanel } from '@/screens/settings';
import { TakeawayStatus } from '@/screens/settings/takeaway-settings';
import { TakeawaysScreen } from '@/screens/takeaways';
import { getAppLocale, quitApp } from '@/shared/api/app';
import {
  getLanAddress,
  getListenerStatus,
  getReceipts,
  getTakeaways,
  onListenerStatus,
  onReceipts,
  onTakeaways,
} from '@/shared/api/emulator';
import {
  getSettings,
  setSettings as saveSettings,
} from '@/shared/api/settings';
import { useSynced } from '@/shared/hooks/use-synced';
import { useTestReceipt } from '@/shared/hooks/use-test-receipt';
import { useUnseenBadge } from '@/shared/hooks/use-unseen-badge';
import {
  getLocale,
  setLocale,
  useTranslation,
} from '@/shared/hooks/use-translation';
import type {
  IListenerStatus,
  IReceiptSummary,
  ISettings,
  ISettingsChange,
  ITakeaway,
} from '@/shared/interfaces/emulator';
import { HAS_SPOOLER } from '@/shared/utils/print-order';
import { hasCommandKey, IS_MAC, isTyping } from '@/shared/utils/shortcut';
import { stepZoom } from '@/shared/utils/zoom';

const STARTING: IListenerStatus = { state: 'starting' };
const NO_RECEIPTS: IReceiptSummary[] = [];
const NO_TAKEAWAYS: ITakeaway[] = [];

/** Whether a modal dialog is open: shortcuts and Esc belong to it then. */
function dialogOpen(): boolean {
  return document.querySelector('dialog[open]') !== null;
}

export function App() {
  const { t } = useTranslation();
  const status =
    useSynced(onListenerStatus, getListenerStatus, STARTING) ?? STARTING;
  const receipts = useSynced(onReceipts, getReceipts, NO_RECEIPTS);
  const orders = useSynced(onTakeaways, getTakeaways, NO_TAKEAWAYS);
  const [tab, setTab] = useState<IOrderTab>('printer');
  const delivery = tab === 'delivery';
  const [settings, setSettings] = useState<ISettings | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);
  // `undefined` until known, `null` offline.
  const [lanAddress, setLanAddress] = useState<string | null | undefined>();
  // Bumped when the language changes: re-rendering the tree re-runs every `t()`. Only the
  // setter is needed, the value is never read.
  // eslint-disable-next-line @eslint-react/use-state
  const [, setLocaleTag] = useState('');
  const settingsButtonRef = useRef<HTMLButtonElement>(null);
  const clearDialogRef = useRef<HTMLDialogElement>(null);
  // The latest saved settings and the save in flight: changes run one after the other,
  // each on top of the previous one, so a quick second change never undoes the first.
  const latestSettingsRef = useRef<ISettings | null>(null);
  const savesInFlightRef = useRef<Promise<unknown>>(Promise.resolve());
  const testReceipt = useTestReceipt();
  useUnseenBadge(receipts);
  // Receipts that finish from now on are announced to screen readers.
  const [openedAt] = useState(() => Date.now());
  const newest = receipts?.at(-1);
  const announced =
    newest?.ended_at != null && newest.ended_at >= openedAt ? newest : null;

  useEffect(() => {
    getSettings()
      .then((loaded) => {
        latestSettingsRef.current = loaded;
        setSettings(loaded);
      })
      .catch(() => {
        // Not running inside Tauri (`yarn dev` in a browser): no settings.
      });
  }, []);

  const listening = status.state === 'listening';

  // Rust sets the window's look too (`apply_theme`); `data-theme` covers webviews that do
  // not follow it (Linux).
  const theme = settings?.theme;
  useEffect(() => {
    const root = document.documentElement;
    if (!theme || theme === 'system') delete root.dataset.theme;
    else root.dataset.theme = theme;
  }, [theme]);

  // The network may change while the app runs (Wi-Fi, DHCP, VPN): ask again whenever the
  // listener (re)starts and whenever the window comes back to the front.
  useEffect(() => {
    if (!listening) return;
    const ask = () => {
      getLanAddress()
        .then(setLanAddress)
        .catch(() => setLanAddress(null));
    };
    ask();
    window.addEventListener('focus', ask);
    return () => window.removeEventListener('focus', ask);
  }, [listening, status]);

  const updateSettings = useCallback((change: ISettingsChange) => {
    const save = savesInFlightRef.current
      .then(() => {
        const current = latestSettingsRef.current;
        if (!current) throw new Error('settings not loaded');
        const fields = typeof change === 'function' ? change(current) : change;
        const keys = Object.keys(fields) as (keyof ISettings)[];
        // Nothing new (⌘+ held at 200 %): no write, no restart.
        if (keys.every((key) => fields[key] === current[key])) return current;
        return saveSettings({ ...current, ...fields });
      })
      .then((next) => {
        // In the chain, so the next queued change builds on this one.
        const previous = latestSettingsRef.current;
        latestSettingsRef.current = next;
        setSettings(next);
        if (next.language !== previous?.language) {
          // Rust resolved `system` to the OS language; ask it, so window and tray agree.
          getAppLocale()
            .then((tag) => {
              document.documentElement.lang = setLocale(tag);
              setLocaleTag(tag);
            })
            .catch(() => {
              // Not running inside Tauri.
            });
        }
        return next;
      });
    savesInFlightRef.current = save.catch(() => {
      // The caller shows the error; the next change still runs.
    });
    return save;
  }, []);

  const closeSettings = useCallback(() => {
    setSettingsOpen(false);
    settingsButtonRef.current?.focus();
  }, []);

  const hasReceipts = (receipts?.length ?? 0) > 0;
  const printTest = testReceipt.print;

  // Clearing removes the trash button that had focus: keep focus in the toolbar.
  const hadReceiptsRef = useRef(false);
  useEffect(() => {
    if (hadReceiptsRef.current && !hasReceipts) {
      if (document.activeElement === document.body) {
        settingsButtonRef.current?.focus();
      }
    }
    hadReceiptsRef.current = hasReceipts;
  }, [hasReceipts]);

  // ⌘, settings · ⌘T test receipt · ⌘⌫ clear · ⌘+ ⌘− ⌘0 zoom (Ctrl on Windows and Linux).
  useEffect(() => {
    const zoom = (step: (current: number) => number) => {
      updateSettings((current) => ({ zoom: step(current.zoom) })).catch(() => {
        // Refused or not in Tauri: the zoom stays.
      });
    };
    const onKeyDown = (event: KeyboardEvent) => {
      // Ctrl+Q quits on Windows and Linux, as there; on macOS ⌘Q only closes the window
      // (the app menu). Closing the window keeps the emulator running in the tray, and on
      // GNOME without a tray icon this is the way out.
      if (!IS_MAC && hasCommandKey(event) && event.key.toLowerCase() === 'q') {
        event.preventDefault();
        quitApp().catch(() => {
          // Not running inside Tauri.
        });
        return;
      }
      if (!hasCommandKey(event) || !settings || dialogOpen()) return;
      if (delivery && event.key !== ',') return;
      if (event.key === '=' || event.key === '+') {
        event.preventDefault();
        zoom((current) => stepZoom(current, 1));
        return;
      }
      if (event.key === '-') {
        event.preventDefault();
        zoom((current) => stepZoom(current, -1));
        return;
      }
      if (event.key === '0') {
        event.preventDefault();
        zoom(() => 100);
        return;
      }
      // The rest act once per press, not on key repeat.
      if (event.repeat) return;
      if (event.key === ',') {
        event.preventDefault();
        if (settingsOpen) closeSettings();
        else setSettingsOpen(true);
      } else if (event.key.toLowerCase() === 't' && listening) {
        event.preventDefault();
        if (!testReceipt.sending) printTest();
      } else if (
        event.key === 'Backspace' &&
        hasReceipts &&
        !isTyping(event.target)
      ) {
        event.preventDefault();
        clearDialogRef.current?.showModal();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [
    delivery,
    settings,
    settingsOpen,
    closeSettings,
    updateSettings,
    listening,
    hasReceipts,
    printTest,
    testReceipt.sending,
  ]);

  const local = settings?.bind === 'local';
  const host = local ? '127.0.0.1' : (lanAddress ?? '127.0.0.1');
  // Until the LAN address is known the bar keeps saying "Starting…", not "offline".
  const address =
    status.state === 'listening' && (local || lanAddress !== undefined)
      ? `${host}:${status.port}`
      : null;
  const kind = local ? 'local' : lanAddress ? 'lan' : 'offline';

  return (
    <main className="flex h-full flex-col">
      <header className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 border-b border-border px-4 py-2.5">
        {delivery ? (
          <div className="flex min-w-0 flex-1 flex-wrap items-center gap-x-3 gap-y-1">
            {HAS_SPOOLER && settings?.takeaway_usb ? (
              <TakeawayStatus />
            ) : (
              <p className="text-sm text-muted">
                {t(HAS_SPOOLER ? 'orders.off' : 'orders.waiting')}
              </p>
            )}
            {settings?.push.channel !== 'bark' && (
              <span className="text-xs text-muted">{t('orders.local')}</span>
            )}
          </div>
        ) : (
          <StatusBar status={status} address={address} kind={kind} />
        )}
        <div className="flex shrink-0 items-center gap-2">
          {!delivery && listening && hasReceipts && (
            <TestReceiptButton test={testReceipt} />
          )}
          {!delivery && hasReceipts && (
            <ClearButton dialogRef={clearDialogRef} />
          )}
          {settings && (
            <IconButton
              ref={settingsButtonRef}
              label={t('nav.settings')}
              shortcut=","
              aria-expanded={settingsOpen}
              aria-controls="settings-panel"
              onClick={() => setSettingsOpen((open) => !open)}
            >
              <GearIcon />
            </IconButton>
          )}
        </div>
      </header>
      <UpdateBanner />
      {!delivery && <ListenerFailureHint status={status} />}
      <OrderTabs active={tab} onChange={setTab} count={orders?.length ?? 0} />
      <p role="status" className="sr-only">
        {announced &&
          t('receipts.printed', {
            time: new Date(announced.started_at).toLocaleTimeString(
              getLocale(),
            ),
          })}
      </p>
      {/* overflow-hidden: the closed settings panel waits off-screen to the right. */}
      <div className="relative flex min-h-0 flex-1 flex-col overflow-hidden">
        <div
          role="tabpanel"
          id="panel-printer"
          aria-labelledby="tab-printer"
          className={
            delivery ? 'hidden' : 'relative flex min-h-0 flex-1 flex-col'
          }
        >
          <ReceiptsScreen
            receipts={receipts}
            address={address}
            sound={settings?.sound ?? true}
            testReceipt={testReceipt}
            scale={(settings?.zoom ?? 100) / 100}
          />
        </div>
        <div
          role="tabpanel"
          id="panel-delivery"
          aria-labelledby="tab-delivery"
          tabIndex={0}
          className={
            delivery
              ? 'flex min-h-0 flex-1 flex-col overflow-y-auto outline-none focus-visible:ring-2 focus-visible:ring-accent focus-visible:ring-inset'
              : 'hidden'
          }
        >
          <TakeawaysScreen
            orders={orders}
            needsSetup={HAS_SPOOLER && !!settings && !settings.takeaway_usb}
            openSettings={() => setSettingsOpen(true)}
          />
        </div>
        {settings && (
          <SettingsPanel
            open={settingsOpen}
            settings={settings}
            update={updateSettings}
            onClose={closeSettings}
          />
        )}
      </div>
    </main>
  );
}
