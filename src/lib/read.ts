// Plain-language reading of one item's numbers on the Price changes page: what happened in the
// last day, never a forecast. Thresholds come from the spread of the real data (Dec 2026):
// a 24h move above 15% is in the top ~30% of liquid items, under 5% is the quietest ~third.
// The order-book changes are 24h means (see exchange.rs), which are stable enough to read.
import type { Price } from './api';
import { DIV, L } from './i18n.svelte';
import { f } from './fmt';

export type Tone = 'up' | 'down' | 'flat' | 'thin' | 'watch';
export type Group = 'thin' | 'flat' | 'move' | 'volume' | 'turn' | 'book';
export interface Reading {
  /** One sentence, the most important thing first. */
  text: string;
  /** A second, shorter note (the order book), when it adds something. */
  extra: string | null;
  /** The numbers behind it, for a tooltip. */
  why: string;
  tone: Tone;
  group: Group;
}

const BIG = 15, SMALL = 5, VOL = 30, BOOK = 15, WEEK = 20;
const MIN_VOL = 100, STRONG_VOL = 1000, MIN_HOURS = 12;

const sg = (v: number) => `${v >= 0 ? '+' : ''}${f(v, 0)}%`;

function why(p: Price): string {
  const parts: string[] = [];
  if (p.ch24 != null) parts.push(L(`24 小时均价 ${sg(p.ch24)}`, `24h average price ${sg(p.ch24)}`));
  if (p.ch7 != null) parts.push(L(`比一周前 ${sg(p.ch7)}`, `${sg(p.ch7)} on a week ago`));
  if (p.vol != null) {
    parts.push(L(`成交 ${f(p.vol, 0)} ${DIV()}`, `${f(p.vol, 0)} ${DIV()} traded`) +
      (p.vol_ch != null ? L(`（比前一天 ${sg(p.vol_ch)}）`, ` (${sg(p.vol_ch)} on the day before)`) : ''));
  }
  if (p.supply_ch != null) parts.push(L(`挂着卖的 ${sg(p.supply_ch)}`, `listed for sale ${sg(p.supply_ch)}`));
  if (p.demand_ch != null) parts.push(L(`想买的 ${sg(p.demand_ch)}`, `bids ${sg(p.demand_ch)}`));
  if (p.hours < 24) parts.push(L(`24 小时里 ${p.hours} 个小时有成交`, `traded in ${p.hours} of the last 24 hours`));
  return parts.join(L('；', '; '));
}

export function read(p: Price): Reading {
  const w = why(p);
  const vol = p.vol ?? 0;
  if (vol < MIN_VOL || p.hours < MIN_HOURS || p.ch24 == null) {
    return { text: L('成交太少，价格只能参考', 'Too little trading: treat the price as a guide'), extra: null, why: w, tone: 'thin', group: 'thin' };
  }
  const ch = p.ch24, ch7 = p.ch7, vch = p.vol_ch;
  const tight = p.supply_ch != null && p.demand_ch != null && p.supply_ch < -BOOK && p.demand_ch > BOOK;
  const loose = p.supply_ch != null && p.demand_ch != null && p.supply_ch > BOOK && p.demand_ch < -BOOK;
  const bookNote = tight ? L('卖的少了、想买的多了', 'fewer sellers, more buyers')
    : loose ? L('卖的多了、想买的少了', 'more sellers, fewer buyers') : null;
  const r = (text: string, tone: Tone, group: Group, extra = bookNote): Reading => ({ text, extra, why: w, tone, group });

  if (Math.abs(ch) > BIG) {
    const up = ch > 0;
    if (vch != null && vch > VOL && (up || vol >= STRONG_VOL)) {
      return r(up ? L('放量上涨：买的人明显多了', 'Rising on heavier trading: clearly more buyers')
        : L('放量下跌：有人在大量出货', 'Falling on heavier trading: someone is selling a lot'), up ? 'up' : 'down', 'volume');
    }
    if (vch != null && vch < -VOL) {
      return r(up ? L('上涨但成交在减少，涨得不扎实', 'Rising, but trading is thinning out')
        : L('下跌但成交在减少，没什么人接', 'Falling, with few buyers stepping in'), up ? 'up' : 'down', 'volume');
    }
    return r(up ? L(`一天涨了 ${f(ch, 0)}%`, `Up ${f(ch, 0)}% in a day`) : L(`一天跌了 ${f(-ch, 0)}%`, `Down ${f(-ch, 0)}% in a day`), up ? 'up' : 'down', 'move');
  }
  if (ch7 != null && ch7 > WEEK && ch < -SMALL) return r(L('涨了一周，这一天开始回落', 'Up for a week, slipping today'), 'down', 'turn');
  if (ch7 != null && ch7 < -WEEK && ch > SMALL) return r(L('跌了一周，这一天在反弹', 'Down for a week, bouncing today'), 'up', 'turn');
  if (Math.abs(ch) < SMALL && (tight || loose)) {
    return r(tight ? L('价格还没动，但卖的少了、想买的多了', "Price hasn't moved, but fewer sellers and more buyers")
      : L('价格还没动，但卖的多了、想买的少了', "Price hasn't moved, but more sellers and fewer buyers"), 'watch', 'book', null);
  }
  if (Math.abs(ch) < SMALL) return r(L('价格平稳', 'Steady'), 'flat', 'flat');
  return r(ch > 0 ? L(`小涨 ${f(ch, 0)}%`, `Up ${f(ch, 0)}%`) : L(`小跌 ${f(-ch, 0)}%`, `Down ${f(-ch, 0)}%`), ch > 0 ? 'up' : 'down', 'move');
}

/** Filter choices on the page, in order. */
export const GROUPS: [Group | '' | 'active', () => string][] = [
  ['', () => L('所有解读', 'Any reading')],
  ['active', () => L('有动静的', 'Something happening')],
  ['volume', () => L('放量或缩量涨跌', 'Big moves, with volume')],
  ['move', () => L('其他涨跌', 'Other moves')],
  ['turn', () => L('回落或反弹', 'Turning after a week')],
  ['book', () => L('价格没动、挂单一边倒', 'Price flat, order book one-sided')],
  ['flat', () => L('价格平稳', 'Steady')],
  ['thin', () => L('成交太少', 'Too little trading')],
];
