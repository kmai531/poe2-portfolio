<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from './lib/api';
  import { DIV, L, act, ui } from './lib/i18n.svelte';
  import { f, tm } from './lib/fmt';
  import { CHAOS_PER_DIV, store, type Tab } from './lib/store.svelte';
  import Holdings from './lib/components/Holdings.svelte';
  import Portfolio from './lib/components/Portfolio.svelte';
  import Recommend from './lib/components/Recommend.svelte';
  import Settings from './lib/components/Settings.svelte';

  let flash = $state('');

  onMount(() => {
    document.documentElement.lang = ui.lang === 'en' ? 'en' : 'zh-CN';
    void api.setLang(ui.lang).catch(() => {});
    void store.load();
    const unlisten = api.onChange(() => void store.load());
    const t = setInterval(() => (store.clock = Date.now() / 1000), 1000);
    return () => { clearInterval(t); void unlisten.then((u) => u()); };
  });

  const ready = $derived(!!store.st && !!store.cfg);
  const status = $derived.by(() => {
    const st = store.st;
    if (store.offline) return L('连不上后台，请重启程序', 'Lost contact with the backend, please restart the app');
    if (!st?.fetched_at) return L('正在从 poe.ninja 取价格（第一次要十几秒）…', 'Fetching prices from poe.ninja (first load takes 10–20 seconds)…');
    const next = st.fetched_at + (store.cfg?.refresh_minutes ?? 5) * 60 - store.clock;
    const d = new Date(st.fetched_at * 1000);
    const today = d.toDateString() === new Date().toDateString();
    const hm = (today ? '' : `${d.getMonth() + 1}/${d.getDate()} `) + tm(d, { hour: '2-digit', minute: '2-digit' });
    const cd = `${Math.floor(next / 60)}:${String(Math.floor(next % 60)).padStart(2, '0')}`;
    return L(`价格 ${hm} 更新`, `Prices updated ${hm}`) + (next > 0 ? L(` · ${cd} 后再取`, ` · next in ${cd}`) : L(' · 正在取…', ' · fetching…'));
  });

  $effect(() => {
    document.title = store.st?.fetched_at && store.rows.length ? `${f(store.total, 1)} ${DIV()} · PoE2 Portfolio` : 'PoE2 Portfolio';
  });

  async function refresh() {
    const r = await api.refresh().catch(() => null);
    flash = r?.ok ? L('正在刷新…', 'Refreshing…')
      : r?.reason === 'cooldown' ? L('30 秒内只能刷新一次', 'You can refresh once every 30 seconds')
      : L('刷新失败', 'Refresh failed');
    setTimeout(() => (flash = ''), 4000);
  }

  const TABS: [Tab, () => string][] = [
    ['home', () => L('资产', 'Portfolio')],
    ['hold', () => L('编辑持仓', 'Edit holdings')],
    ['rec', () => L('持仓建议', 'What to hold')],
    ['set', () => L('提醒和设置', 'Alerts & settings')],
  ];
  const who = (id: string) => (id === CHAOS_PER_DIV ? L('混沌石比价', 'Chaos rate') : store.name(id));
  const fresh = $derived(ready && !store.cfg!.holdings.length && !store.st!.history.length);
</script>

<header class="band"><div class="in">
  <div class="brand">
    <h1>{L('PoE2 资产', 'PoE2 Assets')}</h1>
    <span class="league">{store.cfg?.league ?? '—'}</span>
    {#if store.tab !== 'home' && store.st?.fetched_at}<span class="mini num">{f(store.total, 1)} {DIV()}</span>{/if}
  </div>
  <div class="act">
    <span class="sub"><span class="dot {store.st?.fetched_at && !store.st.error && !store.offline ? '' : 'wait'}"></span>{flash || status}</span>
    <button onclick={refresh}>{L('立即刷新', 'Refresh now')}</button>
    <button class="langbtn" title="中文 / English" aria-label="Switch language / 切换语言" onclick={() => store.setLang(ui.lang === 'en' ? 'zh' : 'en')}>{L('EN', '中文')}</button>
  </div>
</div></header>

<nav class="band tabs"><div class="in" role="tablist">
  {#each TABS as [id, label] (id)}
    <button role="tab" aria-selected={store.tab === id} onclick={() => store.show(id)}>
      {label()}
      {#if id === 'set' && store.hits.length}<span class="badge">{store.hits.length}</span>{/if}
    </button>
  {/each}
</div></nav>

<div class="band"><div class="in">
  {#if store.hits.length}
    <div class="alert" role="alert">
      {#each store.hits as h, i (i)}<div><b>{who(h.id)}</b>{L('：', ': ')}{act(h.action) || L('触发了', 'triggered')}</div>{/each}
    </div>
  {/if}
  {#if fresh && store.tab === 'home'}
    <div class="banner">
      <span>{L('第一次使用？可以从旧版 tracker.py 导入持仓和走势记录，或者直接添加持仓。', 'First time here? Import holdings and history from the old tracker.py, or just add your holdings.')}</span>
      <span class="row"><button onclick={() => store.show('set')}>{L('导入旧数据', 'Import old data')}</button><button class="pri" onclick={() => store.show('hold')}>{L('添加持仓', 'Add holdings')}</button></span>
    </div>
  {/if}
</div></div>

{#if ready}
  <section class="band tab"><div class="in">
    {#if store.tab === 'home'}<Portfolio />
    {:else if store.tab === 'hold'}<Holdings />
    {:else if store.tab === 'rec'}<Recommend />
    {:else}<Settings />{/if}
  </div></section>
{/if}

<footer class="band"><div class="in">
  {L('价格来自 poe.ninja（国际服），单价和总值都按神圣石计。', 'Prices from poe.ninja (international realm). Prices and values are in Divine Orbs.')}
  <br />{L('图表：TradingView Lightweight Charts™，© TradingView, Inc.（tradingview.com）', 'Charts: TradingView Lightweight Charts™, © TradingView, Inc. (tradingview.com)')}
</div></footer>
