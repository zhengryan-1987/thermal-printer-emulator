import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

import type {
  IInspection,
  IListenerStatus,
  IReceiptSummary,
  IReceiptView,
  ITakeaway,
  ITakeawayStatus,
} from '@/shared/interfaces/emulator';

export function getTakeaways(): Promise<ITakeaway[]> {
  return invoke<ITakeaway[]>('get_takeaways');
}

export function onTakeaways(
  handler: (tickets: ITakeaway[]) => void,
): Promise<UnlistenFn> {
  return listen<ITakeaway[]>('takeaways', (event) => handler(event.payload));
}

export function getTakeawayStatus(): Promise<ITakeawayStatus> {
  return invoke<ITakeawayStatus>('takeaway_status');
}

/** Printed receipts, oldest first. */
export function getReceipts(): Promise<IReceiptSummary[]> {
  return invoke<IReceiptSummary[]>('get_receipts');
}

/** One receipt with its print model; `null` once dropped from memory. */
export function getReceipt(id: number): Promise<IReceiptView | null> {
  return invoke<IReceiptView | null>('get_receipt', { id });
}

/** The whole list again, whenever a receipt starts or ends. */
export function onReceipts(
  handler: (receipts: IReceiptSummary[]) => void,
): Promise<UnlistenFn> {
  return listen<IReceiptSummary[]>('receipts', (event) =>
    handler(event.payload),
  );
}

/** Whether the emulator is listening, and on which port. */
export function getListenerStatus(): Promise<IListenerStatus> {
  return invoke<IListenerStatus>('get_listener_status');
}

/** Fires when the listener starts, fails to bind or recovers. */
export function onListenerStatus(
  handler: (status: IListenerStatus) => void,
): Promise<UnlistenFn> {
  return listen<IListenerStatus>('listener_status', (event) =>
    handler(event.payload),
  );
}

/** This computer's LAN IPv4 address, `null` offline. */
export function getLanAddress(): Promise<string | null> {
  return invoke<string | null>('get_lan_address');
}

/** Sends the test receipt to our own listener; rejects with an `IUiError`. */
export function printTestReceipt(): Promise<void> {
  return invoke<void>('print_test_receipt');
}

/** Drops every finished receipt from memory. */
export function clearReceipts(): Promise<void> {
  return invoke<void>('clear_receipts');
}

/** Saves a receipt's raw bytes in Downloads and reveals the file; resolves to its name. */
export function exportReceipt(id: number): Promise<string> {
  return invoke<string>('export_receipt', { id });
}

/** A receipt's commands, re-parsed from its raw bytes; `null` once dropped from memory. */
export function getReceiptCommands(id: number): Promise<IInspection | null> {
  return invoke<IInspection | null>('get_receipt_commands', { id });
}

export interface IPrinterChoice {
  id: string;
  label: string;
  usb: boolean;
}

export function listPrinters(): Promise<IPrinterChoice[]> {
  return invoke<IPrinterChoice[]>('list_printers');
}

export function testLocalPrinter(id: string): Promise<void> {
  return invoke<void>('test_local_printer', { id });
}

export function printOrder(id: number, bitmap: string): Promise<void> {
  return invoke<void>('print_order', { id, bitmap });
}
