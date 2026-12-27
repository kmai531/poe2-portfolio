// Typed wrappers around the Rust commands (src-tauri/src/commands.rs).
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

export interface Holding { id: string; cat: string; qty: number }
export interface Rule { id: string; op: '<' | '>'; value: number; action: string }
export interface Config { league: string; refresh_minutes: number; holdings: Holding[]; rules: Rule[] }
/** One item, from GGG's exchange history (src-tauri/src/exchange.rs). Changes are in %. */
export interface Price {
  id: string; name: string; cat: string; div: number;
  ch24: number | null; ch7: number | null;
  /** Divine value traded in the last 24 h, across all of the item's pairs. */
  vol: number | null;
  /** That volume against the 24 h before, in %. */
  vol_ch: number | null;
  /** Hours with trades in the last 24 h; start of the newest such hour. */
  hours: number; last_trade: number;
  /** Order book, 24 h means, and their change against the 24 h before (%). */
  supply: number | null; supply_ch: number | null;
  demand: number | null; demand_ch: number | null;
  range: number | null;
  img: string | null;
  /** Daily price for the last 7 days, oldest first. */
  spark: (number | null)[];
}
export interface Rates { chaos: number | null; exalted: number | null }
export interface SyncStatus { running: boolean; done: number; total: number; stored: number; error: string; next_check: number }
/** Hours the app keeps fresh (state::WINDOW_HOURS). */
export const WINDOW_HOURS = 168;
export interface Snapshot {
  cfg: Config;
  prices: Record<string, Price>;
  rates: Rates;
  data_hour: number | null;
  fetched_at: number;
  sync: SyncStatus;
  history: [number, number][];
  now: number;
  lang: 'zh' | 'en';
  autostart: boolean;
  data_dir: string;
  close_action: CloseAction;
  /** This build's version. */
  version: string;
  /** Holdings check (src-tauri/src/analog.rs). */
  league: LeagueInfo;
  analog: Record<string, Analog>;
}
export interface LeagueInfo { day: number | null; past: string[] }
/** What an item did over the same league days in a past league (percent, vs Divine). */
export interface PastLeague { league: string; change: number; market: number }
/** rank: 0 = worst of `of` items with the same history, 1 = best. */
export interface Analog { past: PastLeague[]; rank: number; of: number }
/** A newer version on offer (src-tauri/src/updater.rs). */
export interface UpdateInfo { version: string; current: string; notes: string | null }
/** What closing the window does. */
export type CloseAction = 'ask' | 'tray' | 'quit';

export const api = {
  state: () => invoke<Snapshot>('get_state'),
  save: (cfg: Config) => invoke<void>('save_config', { cfg }),
  setLang: (lang: 'zh' | 'en') => invoke<void>('set_lang', { lang }),
  setAutostart: (enabled: boolean) => invoke<boolean>('set_autostart', { enabled }),
  itemHistory: (id: string, since: number) => invoke<[number, number][]>('item_history', { id, since }),
  closeWindow: (action: 'tray' | 'quit', remember: boolean) => invoke<void>('close_window', { action, remember }),
  setCloseAction: (action: CloseAction) => invoke<void>('set_close_action', { action }),
  onChange: (cb: () => void): Promise<UnlistenFn> => listen('state-changed', cb),
  onCloseRequested: (cb: () => void): Promise<UnlistenFn> => listen('close-requested', cb),
  checkUpdate: () => invoke<UpdateInfo | null>('check_update'),
  installUpdate: () => invoke<void>('install_update'),
  onUpdateProgress: (cb: (got: number, total: number | null) => void): Promise<UnlistenFn> =>
    listen<[number, number | null]>('update-progress', (e) => cb(e.payload[0], e.payload[1])),
};
