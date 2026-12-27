import type { Price } from './api';
import { L, locale } from './i18n.svelte';

export const f = (n: number | null | undefined, d = 2) =>
  n == null || !isFinite(n) ? '—' : Number(n).toLocaleString(locale(), { minimumFractionDigits: d, maximumFractionDigits: d });
/** Price: more decimals for cheap items. */
export const fp = (n: number | null | undefined) => f(n, n != null && n < 0.1 ? 4 : 2);
export const signed = (n: number, d = 2) => `${n >= 0 ? '+' : '−'}${f(Math.abs(n), d)}`;
export const units = (n: number) => (n >= 100 ? f(n, 0) : n >= 1 ? f(n, 1) : f(n, 2));
export const tm = (d: Date, o: Intl.DateTimeFormatOptions) => d.toLocaleTimeString(L('zh-CN', 'en-GB'), o);
export const stamp = (t: number) => {
  const d = new Date(t * 1000);
  return `${d.getMonth() + 1}/${d.getDate()} ${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;
};

/** 24h price change in %, or null when the item did not trade in both of the last two days. */
export const d1 = (p: Price | undefined | null): number | null => p?.ch24 ?? null;

/** "3h ago" / "2d ago" for the newest hour an item traded. */
export const ago = (t: number, now: number) => {
  const h = Math.max(0, Math.floor((now - t) / 3600));
  return h < 48 ? L(`${h} 小时前`, `${h}h ago`) : L(`${Math.floor(h / 24)} 天前`, `${Math.floor(h / 24)}d ago`);
};

export type Liq = { k: 'good' | 'mid' | 'bad' | 'na'; t: string; s: string };
/** How easy a position is to sell: its value as a share of the item's daily traded volume. */
export function liq(v: number | null, vol: number | null | undefined): Liq {
  if (v == null) return { k: 'na', t: '—', s: '' };
  if (!vol) return { k: 'na', t: L('没有成交数据', 'No volume data'), s: '' };
  const r = v / vol;
  const pct = `${r < 0.001 ? '<0.1' : f(r * 100, r < 0.1 ? 1 : 0)}%`;
  const s = L(`占 24 小时成交 ${pct}`, `${pct} of 24h volume`);
  return r < 0.01 ? { k: 'good', t: L('好卖', 'Easy'), s }
    : r < 0.1 ? { k: 'mid', t: L('分几次卖', 'Sell in batches'), s }
    : { k: 'bad', t: L('难卖', 'Hard'), s };
}

export const PAL = ['#d9b46a', '#e5533a', '#7cc49a', '#8aa6d6', '#c58ad0', '#b5a27e', '#5fb3b3', '#e08f5a'];
