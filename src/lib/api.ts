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
/** Background download of daily price history (src-tauri/src/history.rs). */
export interface HistStatus {
  running: boolean; league: string; done: number; total: number; error: string;
  finished_at: number; stored: [string, number][];
}
/** Percent fields are in % (0.8 = 0.8%). See src-tauri/src/recommend.rs for the model. */
export interface Rec {
  id: string; name: string; cat: string; div: number; img: string | null;
  score: number; exp_net: number; mu: number; sigma: number; cost: number; n: number;
  trend: number; d1: number; chg7: number | null; up: number; vol: number; flags: Flag[];
}
/** Holding horizon of the market-movers estimate (days); mirrors recommend::HORIZON. */
export const HORIZON = 3;

// v2 advice (src-tauri/src/regime.rs + advice.rs)
export interface Vote { league: string; median: number; lost: number; beat: boolean }
export interface Track { league: string; follow: number; follow_dd: number; always: number; always_dd: number; days: number; days_in: number }
export interface BuyLine { id: string; name: string; cat: string; img: string | null; units: number; spend: number; vol: number }
export interface SellLine { id: string; name: string; img: string | null; qty: number; value: number; cost: number; vol: number | null; nights: number | null; hard: boolean }
export type Action =
  | { k: 'hold' } | { k: 'no_divine' } | { k: 'unpriced' }
  | { k: 'buy'; amount: number; lines: BuyLine[] }
  | { k: 'sell'; amount: number; lines: SellLine[] };
export interface Advice {
  league_day: number | null; target: number; votes: Vote[]; past_leagues: number;
  current: number | null; total: number | null; divine: number; action: Action;
  outlook: [number, number][]; track: Track[]; basket: BuyLine[];
}
/** Do-nothing band around the target; mirrors advice::BAND. */
export const BAND = 0.15;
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
  hist: HistStatus;
  advice: Advice;
}
export interface ImportReport { holdings: number; rules: number; snapshots: number; item_prices: number }

export const api = {
  state: () => invoke<Snapshot>('get_state'),
  save: (cfg: Config) => invoke<void>('save_config', { cfg }),
  refresh: () => invoke<{ ok: boolean; reason: string | null }>('refresh_now'),
  setLang: (lang: 'zh' | 'en') => invoke<void>('set_lang', { lang }),
  setAutostart: (enabled: boolean) => invoke<boolean>('set_autostart', { enabled }),
  itemHistory:(id: string, since: number) => invoke<[number, number][]>('item_history', { id, since }),
  importLegacy: (dir: string) => invoke<ImportReport>('import_legacy', { dir }),
  onChange: (cb: () => void): Promise<UnlistenFn> => listen('state-changed', cb),
};
