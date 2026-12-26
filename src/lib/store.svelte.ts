// App state on the frontend: the latest snapshot from Rust plus the editable config.
import { api, type CatalogRow, type Config, type Holding, type Price, type Rule, type Snapshot } from './api';
import { catName, ui, ZH, type Lang } from './i18n.svelte';
import { liq, type Liq } from './fmt';

export const CHAOS_PER_DIV = '@chaos_per_div';
export type Tab = 'home' | 'hold' | 'rec' | 'set';
const TABS: Tab[] = ['home', 'hold', 'rec', 'set'];
export interface Row { h: Holding; p: Price | null; v: number | null; l: Liq }
export type SaveState = { kind: '' | 'dirty' | 'saving' | 'ok' | 'bad'; at?: Date };

const saved = localStorage.getItem('tab') as Tab | null;

class Store {
  /** Latest snapshot from the Rust side, replaced wholesale on every update. */
  st = $state.raw<Snapshot | null>(null);
  /** Editable copy of the config; saved back after a short debounce. */
  cfg = $state<Config | null>(null);
  tab = $state<Tab>(saved && TABS.includes(saved) ? saved : 'home');
  saveState = $state<SaveState>({ kind: '' });
  offline = $state(false);
  clock = $state(Date.now() / 1000);

  #timer: ReturnType<typeof setTimeout> | undefined;
  #pending = false;

  catMap = $derived(new Map<string, CatalogRow>((this.st?.catalog ?? []).map((c) => [c[0], c])));

  /** Price of an item: the tracked price, or the catalog price for something just added. */
  price(id: string): Price | null {
    const p = this.st?.prices[id];
    if (p) return p;
    const c = this.catMap.get(id);
    return c ? { id, name: c[1], cat: c[2], div: c[3], img: c[4], chg7: null, vol: null, spark: [] } : null;
  }
  img(id: string) { return this.price(id)?.img ?? null; }
  name(id: string) {
    const n = this.price(id)?.name ?? id;
    return ui.lang === 'en' ? n : ZH[id] || n;
  }
  /** Small line under a name: English name for the few items shown in Chinese, else the category. */
  sub(id: string, cat?: string) {
    return ZH[id] && ui.lang !== 'en' ? this.price(id)?.name ?? '' : catName(cat);
  }
  rulePrice(r: Rule) {
    return r.id === CHAOS_PER_DIV ? this.st?.rates.chaos ?? null : this.st?.prices[r.id]?.div ?? null;
  }

  rows = $derived.by((): Row[] => {
    if (!this.st || !this.cfg) return [];
    return this.cfg.holdings
      .map((h) => {
        const p = this.price(h.id);
        const v = p ? h.qty * p.div : null;
        return { h, p, v, l: liq(v, p?.vol) };
      })
      .sort((a, b) => (b.v ?? -1) - (a.v ?? -1));
  });
  total = $derived(this.rows.reduce((s, x) => s + (x.v ?? 0), 0));
  allPriced = $derived(this.rows.every((x) => x.v != null));
  hits = $derived.by(() =>
    (this.cfg?.rules ?? []).filter((r) => {
      const cur = this.rulePrice(r);
      return cur != null && (r.op === '<' ? cur < r.value : cur > r.value);
    }),
  );

  async load() {
    try {
      const s = await api.state();
      this.st = s;
      if (!this.#pending) this.cfg = structuredClone(s.cfg);
      this.offline = false;
    } catch (e) {
      console.error('get_state failed', e);
      this.offline = true;
    }
  }

  /** Call after any edit to cfg: saves 500 ms after the last change. */
  edited() {
    this.#pending = true;
    this.saveState = { kind: 'dirty' };
    clearTimeout(this.#timer);
    this.#timer = setTimeout(() => void this.flush(), 500);
  }

  async flush() {
    clearTimeout(this.#timer);
    if (!this.cfg) return;
    this.#pending = true;
    this.saveState = { kind: 'saving' };
    try {
      await api.save($state.snapshot(this.cfg));
      this.saveState = { kind: 'ok', at: new Date() };
    } catch (e) {
      console.error('save_config failed', e);
      this.saveState = { kind: 'bad' };
    }
    this.#pending = false;
    await this.load();
  }

  show(tab: Tab) {
    this.tab = tab;
    localStorage.setItem('tab', tab);
    scrollTo({ top: 0 });
  }

  setLang(lang: Lang) {
    ui.lang = lang;
    localStorage.setItem('lang', lang);
    document.documentElement.lang = lang === 'en' ? 'en' : 'zh-CN';
    void api.setLang(lang).catch(() => {});
  }
}

export const store = new Store();
