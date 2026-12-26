// Typed wrappers around the Rust commands (src-tauri/src/commands.rs).
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

export interface Holding { id: string; cat: string; qty: number }
export interface Rule { id: string; op: '<' | '>'; value: number; action: string }
export interface Config { league: string; refresh_minutes: number; holdings: Holding[]; rules: Rule[] }
export interface Price {
  id: string; name: string; cat: string; div: number;
  chg7: number | null; vol: number | null; img: string | null; spark: number[];
}
export type Flag = { k: 'pumped'; chg7: number } | { k: 'volatile' } | { k: 'fell_yesterday' } | { k: 'spike' };
export interface Rec {
  id: string; name: string; cat: string; div: number; img: string | null;
  score: number; trend: number; d1: number; chg7: number | null;
  up: number; days: number; volat: number; vol: number; flags: Flag[];
}
/** [id, name, category, price in Divine, image] */
export type CatalogRow = [string, string, string, number, string | null];
export interface Rates { chaos: number | null; exalted: number | null }
export interface Snapshot {
  cfg: Config;
  prices: Record<string, Price>;
  catalog: CatalogRow[];
  recs: Rec[];
  catalog_at: number;
  rates: Rates;
  primary: string;
  fetched_at: number;
  error: string;
  history: [number, number][];
  now: number;
  lang: 'zh' | 'en';
  autostart: boolean;
  data_dir: string;
}
export interface ImportReport { holdings: number; rules: number; snapshots: number; item_prices: number }

export const api = {
  state: () => invoke<Snapshot>('get_state'),
  save: (cfg: Config) => invoke<void>('save_config', { cfg }),
  refresh: () => invoke<{ ok: boolean; reason: string | null }>('refresh_now'),
  setLang: (lang: 'zh' | 'en') => invoke<void>('set_lang', { lang }),
  setAutostart: (enabled: boolean) => invoke<boolean>('set_autostart', { enabled }),
  itemHistory: (id: string, since: number) => invoke<[number, number][]>('item_history', { id, since }),
  importLegacy: (dir: string) => invoke<ImportReport>('import_legacy', { dir }),
  onChange: (cb: () => void): Promise<UnlistenFn> => listen('state-changed', cb),
};
