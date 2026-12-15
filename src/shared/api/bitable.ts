import { invoke } from '@tauri-apps/api/core';
import type { TranslationScope } from '@/shared/hooks/use-translation';
export interface IBitableStatus {
  app_id: string;
  base: string;
  enabled: boolean;
  pending: number;
  synced: number;
  skipped: number;
  failed: TranslationScope | null;
}
export type BitableAction = 'test' | 'init' | 'disable' | 'retry';
export function bitableStatus() {
  return invoke<IBitableStatus>('bitable_status');
}
export function configureBitable(
  action: BitableAction,
  appId: string,
  secret: string,
  base: string,
) {
  return invoke<IBitableStatus>('configure_bitable', {
    action,
    appId,
    secret,
    base,
  });
}
