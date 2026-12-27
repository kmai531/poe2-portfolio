<script lang="ts">
  // Price changes: every item that traded in the league this week, as measured on GGG's exchange.
  // Plain numbers to sort and filter; no recommendation is made here.
  import type { Price } from '../api';
  import { DIV, L, ZH, catName } from '../i18n.svelte';
  import { ago, f, fp } from '../fmt';
  import { store } from '../store.svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import Icon from './Icon.svelte';
  import Pct from './Pct.svelte';
  import { GROUPS, read, type Reading } from '../read';

  type Key = 'name' | 'div' | 'ch24' | 'ch7' | 'vol' | 'supply_ch' | 'demand_ch';
  const saved = (k: string, d: string) => localStorage.getItem('mkt.' + k) ?? d;
  let q = $state('');
  let cat = $state(saved('cat', ''));
  let minVol = $state(Number(saved('minVol', '100')));
  let mine = $state(saved('mine', '') === '1');
  let grp = $state(saved('grp', ''));
  // Items whose reading is opened to show the numbers behind it.
  const opened = new SvelteSet<string>();
  let key = $state<Key>(saved('key', 'vol') as Key);
  let desc = $state(saved('desc', '1') === '1');
  $effect(() => {
    localStorage.setItem('mkt.cat', cat);
    localStorage.setItem('mkt.minVol', String(minVol));
    localStorage.setItem('mkt.mine', mine ? '1' : '');
    localStorage.setItem('mkt.grp', grp);
    localStorage.setItem('mkt.key', key);
    localStorage.setItem('mkt.desc', desc ? '1' : '');
  });

  const LIMIT = 200;
  const held = $derived(new Set(store.cfg?.holdings.map((h) => h.id) ?? []));
  const cats = $derived([...new Set(store.all.map((p) => p.cat))].sort((a, b) => catName(a).localeCompare(catName(b))));
  const norm = (s: string) => s.toLowerCase().replace(/[^a-z0-9\u4e00-\u9fff]+/g, ' ').trim();

  // Readings depend on the language, so they are worked out again when it changes.
  const readings = $derived(new Map<string, Reading>(store.all.map((p) => [p.id, read(p)])));
  const rows = $derived.by(() => {
    const words = norm(q).split(' ').filter(Boolean);
    const want = (p: Price) => {
      const g = readings.get(p.id)?.group;
      return !grp || (grp === 'active' ? g !== 'flat' && g !== 'thin' : g === grp);
    };
    // Divine is the unit every price is in, so it never moves: leave it out.
    const list = store.all.filter((p) => p.id !== 'divine' &&
      (!cat || p.cat === cat) &&
      (!mine || held.has(p.id)) &&
      (mine || (p.vol ?? 0) >= minVol) &&
      want(p) &&
      words.every((w) => norm(`${p.name} ${ZH[p.id] ?? ''}`).includes(w)));
    const val = (p: Price): number | string | null => (key === 'name' ? store.name(p.id) : p[key]);
    // Missing values always sort last, whichever direction.
    return list.sort((a, b) => {
      const x = val(a), y = val(b);
      if (x == null || y == null) return x == null ? (y == null ? 0 : 1) : -1;
      const c = typeof x === 'string' ? x.localeCompare(y as string) : x - (y as number);
      return desc ? -c : c;
    });
  });

  function sortBy(k: Key) {
    if (key === k) desc = !desc;
    else { key = k; desc = k !== 'name'; }
  }
  const COLS: [Key, () => string][] = [
    ['name', () => L('物品', 'Item')],
    ['div', () => L('单价', 'Price')],
    ['ch24', () => L('24 小时', '24h')],
    ['ch7', () => L('7 天', '7d')],
    ['vol', () => L('24 小时成交', '24h volume')],
    ['supply_ch', () => L('卖盘 24 小时', 'Sell side 24h')],
    ['demand_ch', () => L('买盘 24 小时', 'Buy side 24h')],
  ];

  /** 7 daily prices as a small line, rising in green and falling in red. */
  function spark(s: (number | null)[]) {
    const pts = s.map((v, i) => [i, v] as const).filter((p): p is readonly [number, number] => p[1] != null);
    if (pts.length < 2) return null;
    const ys = pts.map((p) => p[1]);
    const lo = Math.min(...ys), hi = Math.max(...ys);
    const line = pts.map(([i, v]) => `${(i / 6) * 68 + 1},${hi > lo ? 21 - ((v - lo) / (hi - lo)) * 20 : 11}`).join(' ');
    return { line, up: ys[ys.length - 1] >= ys[0] };
  }
  const now = $derived(store.st?.data_hour != null ? store.st.data_hour + 3600 : store.clock);
</script>

<div class="filters">
  <input type="search" bind:value={q} placeholder={L('搜索物品', 'Search items')} aria-label={L('搜索物品', 'Search items')} />
  <select bind:value={cat} aria-label={L('类别', 'Category')}>
    <option value="">{L('所有类别', 'All categories')}</option>
    {#each cats as c (c)}<option value={c}>{catName(c)}</option>{/each}
  </select>
  <select bind:value={minVol} disabled={mine} aria-label={L('最低成交额', 'Minimum volume')}>
    <option value={0}>{L('不限成交额', 'Any volume')}</option>
    <option value={10}>{L('24 小时成交 ≥ 10', '24h volume ≥ 10')} {DIV()}</option>
    <option value={100}>{L('24 小时成交 ≥ 100', '24h volume ≥ 100')} {DIV()}</option>
    <option value={1000}>{L('24 小时成交 ≥ 1,000', '24h volume ≥ 1,000')} {DIV()}</option>
  </select>
  <select bind:value={grp} aria-label={L('解读', 'Reading')}>
    {#each GROUPS as [g, label] (g)}<option value={g}>{label()}</option>{/each}
  </select>
  <label class="check"><input type="checkbox" bind:checked={mine} />{L('只看我的持仓', 'Only my holdings')}</label>
</div>

<h2 class="sec">
  <span>{L('价格变动', 'Price changes')}</span>
  <span class="sub">{rows.length > LIMIT ? L(`显示前 ${LIMIT} 个，共 ${rows.length} 个`, `Showing ${LIMIT} of ${rows.length}`) : L(`${rows.length} 个物品`, `${rows.length} items`)}</span>
</h2>
<div class="panel scroll">
  <table class="stack mkt">
    <thead><tr>
      {#each COLS as [k, label] (k)}
        <th aria-sort={key === k ? (desc ? 'descending' : 'ascending') : undefined}>
          <button onclick={() => sortBy(k)}>{label()}{key === k ? (desc ? ' ↓' : ' ↑') : ''}</button>
        </th>
        {#if k === 'ch7'}<th>{L('7 天走势', '7d trend')}</th>{/if}
      {/each}
    </tr></thead>
    <tbody>
      {#each rows.slice(0, LIMIT) as p (p.id)}
        {const sp = $derived(spark(p.spark))}
        {const rd = $derived(readings.get(p.id))}
        <tr class={{ thin: rd?.tone === 'thin' }}>
          <td><div class="item"><Icon src={p.img} /><div>
            <b>{store.name(p.id)}</b>
            <small>{catName(p.cat)}{held.has(p.id) ? L(' · 持有', ' · held') : ''}{p.hours ? '' : L(' · 最后成交 ', ' · last traded ') + ago(p.last_trade, now)}</small>
            {#if rd}
              <button class="read {rd.tone}" aria-expanded={opened.has(p.id)} title={L('点一下看依据', 'Click for the numbers')}
                onclick={() => (opened.has(p.id) ? opened.delete(p.id) : opened.add(p.id))}>{rd.text}{#if rd.extra}<em>{rd.extra}</em>{/if}</button>
              {#if opened.has(p.id)}<small class="why">{rd.why}</small>{/if}
            {/if}
          </div></div></td>
          <td data-l={L('单价', 'Price')}>{fp(p.div)}</td>
          <td data-l={L('24 小时', '24h')}><Pct v={p.ch24} /></td>
          <td data-l={L('7 天', '7d')}><Pct v={p.ch7} /></td>
          <td data-l={L('7 天走势', '7d trend')}>
            {#if sp}<svg class="spark {sp.up ? 'up' : 'down'}" width="70" height="22" aria-hidden="true"><polyline points={sp.line} /></svg>{:else}—{/if}
          </td>
          <td data-l={L('24 小时成交', '24h volume')}>{f(p.vol, (p.vol ?? 0) >= 100 ? 0 : 1)}</td>
          <td data-l={L('卖盘 24 小时', 'Sell side 24h')}><Pct v={p.supply_ch} d={0} /></td>
          <td data-l={L('买盘 24 小时', 'Buy side 24h')}><Pct v={p.demand_ch} d={0} /></td>
        </tr>
      {:else}
        <tr><td colspan="8" class="empty">{store.all.length
          ? L('没有符合条件的物品', 'No items match these filters')
          : L('市场数据还在下载，稍等一下', 'Market data is still downloading, one moment')}</td></tr>
      {/each}
    </tbody>
  </table>
</div>
<p class="sub note">{L(
  '数据来自 GGG 官方通货交易所的成交记录，每小时一份。单价是最近 6 小时按成交量加权的均价，单位神圣石。24 小时和 7 天：最近 24 小时的均价，比前一个 24 小时、比一周前的同一个 24 小时。成交额是最近 24 小时这样物品在所有交易对里成交的神圣石价值。卖盘、买盘：交易所里挂着卖这样物品的数量，和挂着用神圣石、崇高石、混沌石来买它的总价值，最近 24 小时的平均跟前 24 小时的平均比；有成交的小时不到一半时留空。',
  "From GGG's official Currency Exchange trade history, one digest per hour. Price is the volume-weighted average of the last 6 hours, in Divine. 24h and 7d compare the last 24 hours' average with the 24 hours before and with the same 24 hours a week earlier. Volume is the Divine value of the item traded in the last 24 hours, across all its pairs. Sell side and buy side: how much of the item is listed for sale, and how much Divine, Exalted and Chaos is bid for it, averaged over the last 24 hours against the 24 hours before; blank when fewer than half the hours traded.")}</p>
