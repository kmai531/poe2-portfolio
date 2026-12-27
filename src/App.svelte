<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from './lib/api';
  import { DIV, L, act, ui } from './lib/i18n.svelte';
  import { f, tm } from './lib/fmt';
  import { CHAOS_PER_DIV, store, type Tab } from './lib/store.svelte';
  import { updates } from './lib/update.svelte';
  import Holdings from './lib/components/Holdings.svelte';
  import Portfolio from './lib/components/Portfolio.svelte';
  import Market from './lib/components/Market.svelte';
  import Settings from './lib/components/Settings.svelte';

  // Closing the window asks whether to quit or keep running in the tray (unless remembered).
  let closing = $state(false);
  let remember = $state(false);
  let quitBtn = $state<HTMLButtonElement>();
  $effect(() => { if (closing) quitBtn?.focus(); });
  async function close(action: 'tray' | 'quit') {
    closing = false;
    await api.closeWindow(action, remember).catch((e) => console.error('close_window failed', e));
    remember = false;
  }

  onMount(() => {
    document.documentElement.lang = ui.lang === 'en' ? 'en' : 'zh-CN';
    void api.setLang(ui.lang).catch(() => {});
    void store.load();
    const unlisten = api.onChange(() => void store.load());
    const unClose = api.onCloseRequested(() => { closing = true; });
    const stopUpdates = updates.start();
    const t = setInterval(() => (store.clock = Date.now() / 1000), 1000);
    return () => { clearInterval(t); stopUpdates(); void unlisten.then((u) => u()); void unClose.then((u) => u()); };
  });

  const ready = $derived(!!store.st && !!store.cfg);
  const status = $derived.by(() => {
    const st = store.st;
    if (store.offline) return L('连不上后台，请重启程序', 'Lost contact with the backend, please restart the app');
    const sy = st?.sync;
    const prog = sy?.running && sy.total > 1 ? L(` · 正在补数据 ${sy.done}/${sy.total} 小时`, ` · catching up ${sy.done}/${sy.total} hours`) : '';
    if (st?.data_hour == null) {
      return sy?.running ? L('正在从 GGG 交易所下载最近的数据…', 'Downloading recent data from the GGG exchange…') + prog
        : sy?.error ? L('取不到交易所数据，稍后自动重试', 'Could not reach the exchange data, retrying shortly')
        : L('正在连接交易所数据…', 'Connecting to the exchange data…');
    }
    // Data covers whole hours: show when the newest one ended, in local time.
    const d = new Date((st.data_hour + 3600) * 1000);
    const today = d.toDateString() === new Date().toDateString();
    const hm = (today ? '' : `${d.getMonth() + 1}/${d.getDate()} `) + tm(d, { hour: '2-digit', minute: '2-digit' });
    const next = (sy?.next_check ?? 0) - store.clock;
    const cd = next >= 3600 ? `${Math.floor(next / 3600)}:${String(Math.floor((next % 3600) / 60)).padStart(2, '0')} h` : `${Math.floor(next / 60)}:${String(Math.floor(next % 60)).padStart(2, '0')}`;
    return L(`市场数据截至 ${hm}`, `Market data to ${hm}`) + (prog || (sy?.running ? L(' · 正在取…', ' · fetching…') : next > 0 ? L(` · ${cd} 后再取`, ` · next in ${cd}`) : ''));
  });

  $effect(() => {
    document.title = store.st?.data_hour != null && store.rows.length ? `${f(store.total, 1)} ${DIV()} · PoE2 Portfolio` : 'PoE2 Portfolio';
  });

  const TABS: [Tab, () => string][] = [
    ['home', () => L('资产', 'Portfolio')],
    ['hold', () => L('编辑持仓', 'Edit holdings')],
    ['market', () => L('价格变动', 'Price changes')],
    ['set', () => L('提醒和设置', 'Alerts & settings')],
  ];
  const who = (id: string) => (id === CHAOS_PER_DIV ? L('混沌石比价', 'Chaos rate') : store.name(id));
  const fresh = $derived(ready && !store.cfg!.holdings.length && !store.st!.history.length);
</script>

<header class="band"><div class="in">
  <div class="brand">
    <h1>{L('PoE2 资产', 'PoE2 Assets')}</h1>
    <span class="league">{store.cfg?.league ?? '—'}</span>
    {#if store.tab !== 'home' && store.st?.data_hour != null}<span class="mini num">{f(store.total, 1)} {DIV()}</span>{/if}
  </div>
  <div class="act">
    <span class="sub"><span class="dot {store.st?.data_hour != null && !store.st.sync.error && !store.offline ? '' : 'wait'}"></span>{status}</span>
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
  {#if updates.info && !updates.dismissed}
    <div class="banner upd">
      <span>{L(`有新版本 ${updates.info.version}（你现在是 ${updates.info.current}）。`, `Version ${updates.info.version} is available (you have ${updates.info.current}).`)}
        {#if updates.installing}{L('正在下载', 'Downloading')}{updates.total ? ` ${Math.round((updates.got / updates.total) * 100)}%` : '…'}{/if}
        {#if updates.result}<span class="err">{L('更新失败：', 'Update failed: ')}{updates.result}</span>{/if}</span>
      <span class="row">
        {#if !updates.installing}<button onclick={() => (updates.dismissed = true)}>{L('稍后', 'Later')}</button>{/if}
        <button class="pri" disabled={updates.installing} onclick={() => updates.install()}>{L('更新并重启', 'Update and restart')}</button>
      </span>
    </div>
  {/if}
  {#if store.hits.length}
    <div class="alert" role="alert">
      {#each store.hits as h, i (i)}<div><b>{who(h.id)}</b>{L('：', ': ')}{act(h.action) || L('触发了', 'triggered')}</div>{/each}
    </div>
  {/if}
  {#if fresh && store.tab === 'home'}
    <div class="banner">
      <span>{L('第一次使用？先添加你手里的通货和物品，总资产会按交易所价格自动算出来。', 'First time here? Add the currency and items you hold, and your total is worked out from exchange prices.')}</span>
      <span class="row"><button class="pri" onclick={() => store.show('hold')}>{L('添加持仓', 'Add holdings')}</button></span>
    </div>
  {/if}
</div></div>

{#if ready}
  <section class="band tab"><div class="in">
    {#if store.tab === 'home'}<Portfolio />
    {:else if store.tab === 'hold'}<Holdings />
    {:else if store.tab === 'market'}<Market />
    {:else}<Settings />{/if}
  </div></section>
{/if}

<footer class="band"><div class="in">
  {L('价格来自 GGG 官方通货交易所的公开成交记录（国际服），每小时更新，单价和总值都按神圣石计。物品图标来自 poe.ninja。', "Prices from GGG's public Currency Exchange trade history (international realm), updated hourly. Prices and values are in Divine Orbs. Item icons from poe.ninja.")}
  <br />{L('图表：TradingView Lightweight Charts™，© TradingView, Inc.（tradingview.com）', 'Charts: TradingView Lightweight Charts™, © TradingView, Inc. (tradingview.com)')}
</div></footer>

{#if closing}
  <div class="modal" role="presentation" onclick={(e) => { if (e.target === e.currentTarget) closing = false; }}>
    <div class="panel dialog" role="dialog" aria-modal="true" aria-labelledby="close-t" tabindex="-1"
      onkeydown={(e) => { if (e.key === 'Escape') closing = false; }}>
      <h2 id="close-t">{L('关闭 PoE2 资产？', 'Close PoE2 Portfolio?')}</h2>
      <p class="sub">{L(
        '最小化到托盘：窗口关掉，app 继续每小时记录价格、检查提醒。完全退出：停止记录，下次打开时再补上缺的小时（最多补一周）。',
        'Minimize to tray: the window closes, and the app keeps recording prices every hour and checking your alerts. Quit: recording stops, and missing hours are filled in the next time you open it (up to a week back).')}</p>
      <label class="check"><input type="checkbox" bind:checked={remember} />{L('记住我的选择（可以在"提醒和设置"里改）', 'Remember my choice (you can change it in Alerts & settings)')}</label>
      <div class="row end">
        <button onclick={() => (closing = false)}>{L('取消', 'Cancel')}</button>
        <button onclick={() => close('quit')} bind:this={quitBtn}>{L('完全退出', 'Quit')}</button>
        <button class="pri" onclick={() => close('tray')}>{L('最小化到托盘', 'Minimize to tray')}</button>
      </div>
    </div>
  </div>
{/if}
