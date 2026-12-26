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

/** poe.ninja's sparkline is cumulative % vs 7 days ago; the last two points give the 24h change. */
export const d1 = (p: Price | undefined | null): number | null => {
  const s = p?.spark;
  if (!s || s.length < 2) return null;
  return ((1 + s[s.length - 1] / 100) / (1 + s[s.length - 2] / 100) - 1) * 100;
};

export type Liq = { k: 'good' | 'mid' | 'bad' | 'na'; t: string; s: string };
/** How easy a position is to sell: its value as a share of the item's daily traded volume. */
export function liq(v: number | null, vol: number | null | undefined): Liq {
  if (v == null) return { k: 'na', t: '—', s: '' };
  if (!vol) return { k: 'na', t: L('没有成交数据', 'No volume data'), s: '' };
  const r = v / vol;
  const pct = `${r < 0.001 ? '<0.1' : f(r * 100, r < 0.1 ? 1 : 0)}%`;
  const s = L(`占日成交 ${pct}`, `${pct} of daily volume`);
  return r < 0.01 ? { k: 'good', t: L('好卖', 'Easy'), s }
    : r < 0.1 ? { k: 'mid', t: L('分几次卖', 'Sell in batches'), s }
    : { k: 'bad', t: L('难卖', 'Hard'), s };
}

export const PAL = ['#d9b46a', '#e5533a', '#7cc49a', '#8aa6d6', '#c58ad0', '#b5a27e', '#5fb3b3', '#e08f5a'];
