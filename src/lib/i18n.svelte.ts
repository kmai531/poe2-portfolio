// 中文 / English. Every user-facing string is written as L('中文', 'English') next to where it is
// used, so the two can't drift apart. The choice is kept in localStorage and sent to the Rust side
// (which uses it for desktop notifications).
import type { Flag } from './api';

export type Lang = 'zh' | 'en';
// English is the default; 中文 is used only after the user switches to it.
export const ui = $state({ lang: (localStorage.getItem('lang') === 'zh' ? 'zh' : 'en') as Lang });

export const L = (zh: string, en: string) => (ui.lang === 'en' ? en : zh);
export const P = (s: string) => L(`（${s}）`, ` (${s})`);
export const SEP = () => L('、', ', ');
export const DIV = () => L('神圣石', 'Divine');
export const CHA = () => L('混沌石', 'Chaos');
export const EXA = () => L('崇高石', 'Exalted');
export const locale = () => L('zh-CN', 'en-US');

export const ZH: Record<string, string> = { divine: '神圣石', chaos: '混沌石', exalted: '崇高石', annul: '剥离石' };
const CAT: Record<string, string> = {
  Currency: '通货', LineageSupportGems: '血脉宝石', Ritual: 'Ritual（预兆等）', Fragments: '碎片', Runes: '符文', Essences: '精华',
};
const CAT_EN: Record<string, string> = {
  LineageSupportGems: 'Lineage Gems', Ritual: 'Ritual (omens etc.)', SoulCores: 'Soul Cores', UncutGems: 'Uncut Gems',
};
export const catName = (c: string | undefined) =>
  ui.lang === 'en' ? CAT_EN[c ?? ''] || c || 'Uncategorized' : CAT[c ?? ''] || c || '未分类';

// Default alert actions are translated; text the user typed is shown as written.
const ACT_EN: Record<string, string> = {
  '卖一半换混沌石': 'Sell half for Chaos',
  '卖掉换混沌石': 'Sell for Chaos',
  '混沌石在贬值：换一部分回神圣石': 'Chaos is weakening: swap some back to Divine',
};
export const act = (a: string) => (ui.lang === 'en' ? ACT_EN[a] || a : a);

export const flagText = (x: Flag) => {
  switch (x.k) {
    case 'pumped': return L(`7 天已涨 ${x.chg7}%，追高风险`, `Up ${x.chg7}% in 7d, chasing risk`);
    case 'volatile': return L('波动很大', 'Very volatile');
    case 'fell_yesterday': return L('昨天在跌', 'Fell yesterday');
    case 'spike': return L('有过单日暴涨', 'Had a one-day spike');
  }
};
