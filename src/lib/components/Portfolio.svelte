<script lang="ts">
  import { CHA, DIV, EXA, L, P, SEP, catName } from '../i18n.svelte';
  import { PAL, d1, f, fp, signed, stamp } from '../fmt';
  import { store } from '../store.svelte';
  import Icon from './Icon.svelte';
  import ValueChart from './ValueChart.svelte';

  const st = $derived(store.st!);
  const tot = $derived(store.total);
  const priced = $derived(store.rows.filter((x) => x.v != null));
  const color = $derived(new Map(priced.map((x, i) => [x.h.id, PAL[i % PAL.length]])));

  // Today's P&L like a stock app: each holding's 24h market move (adding/removing items not counted).
  const day = $derived.by(() => {
    let pnl = 0, known = 0;
    for (const x of priced) {
      const d = d1(x.p);
      if (d != null && x.v != null) { pnl += (x.v * d) / (100 + d); known += x.v; }
    }
    return known ? { pnl, pct: (pnl / (tot - pnl)) * 100 } : null;
  });

  // Chart
  const RANGES = [86400, 604800, 0] as const;
  let range = $state<number>(Number(localStorage.getItem('range') ?? 86400));
  const rangeLabel = (r: number) => (r === 86400 ? L('1 天', '1D') : r === 604800 ? L('7 天', '7D') : L('全部', 'All'));
  const all = $derived.by(() => {
    const pts = (st.history ?? []).slice();
    // Add a "now" point so a holdings edit shows up immediately.
    if (tot > 0 && store.allPriced && (!pts.length || st.now - pts[pts.length - 1][0] > 5)) pts.push([Math.round(st.now), tot]);
    return pts;
  });
  const pts = $derived(range ? all.filter((p) => p[0] >= st.now - range) : all);
  const first = $derived(pts[0]?.[1] ?? 0);
  const rch = $derived(pts.length >= 2 ? pts[pts.length - 1][1] - first : null);
  const gap = $derived(Math.max(1800, (store.cfg?.refresh_minutes ?? 5) * 180));
  let hover = $state<{ t: number; v: number } | null>(null);

  // Allocation
  const cats = $derived.by(() => {
    const m = new Map<string, number>();
    for (const x of priced) { const c = x.h.cat || x.p?.cat || ''; m.set(c, (m.get(c) ?? 0) + (x.v ?? 0)); }
    return [...m].sort((a, b) => b[1] - a[1]);
  });
  const top = $derived(priced[0]);
  const top3 = $derived(priced.slice(0, 3));
  const easy = $derived(priced.filter((x) => x.l.k === 'good').reduce((s, x) => s + (x.v ?? 0), 0));
  const hard = $derived(priced.filter((x) => x.l.k === 'bad'));
  const adv = $derived(st.advice);
  const missing = $derived(store.rows.length - priced.length);
  const pctOf = (v: number | null) => (v != null && tot ? (v / tot) * 100 : null);
</script>

<div class="acct">
  <div class="sub">{L('我的资产 · 神圣石', 'My assets · Divine')}</div>
  <div class="total num"><Icon src={store.img('divine')} /><span>{f(hover ? hover.v : tot, 2)}</span></div>
  <div class="vs">
    {#if hover}
      {const ch = $derived(hover.v - first)}
      <strong class={ch >= 0 ? 'up' : 'down'}>{signed(ch)}{P(`${ch >= 0 ? '+' : ''}${f(first ? (ch / first) * 100 : 0, 2)}%`)}</strong>
      <span class="sub">{stamp(hover.t)} · {L(`比${rangeLabel(range)}起点`, `vs start of ${rangeLabel(range)}`)}</span>
    {:else if day}
      <strong class={day.pnl >= 0 ? 'up' : 'down'}>{signed(day.pnl)}{P(`${day.pnl >= 0 ? '+' : ''}${f(day.pct, 2)}%`)}</strong>
      <span class="sub">{L('24 小时市场涨跌', '24h market move')}</span>
    {/if}
  </div>
  {#if st.rates.chaos && st.rates.exalted}
    <div class="eq">
      <span><Icon src={store.img('chaos')} />≈ <b>{f(tot * st.rates.chaos, 0)}</b> {CHA()}</span>
      <span><Icon src={store.img('exalted')} />≈ <b>{f(tot * st.rates.exalted, 0)}</b> {EXA()}</span>
    </div>
  {/if}
</div>

<div class="chartwrap">
  <ValueChart {pts} {gap} up={(rch ?? 0) >= 0} onhover={(p) => (hover = p)} />
  {#if pts.length < 2}
    <div class="empty-chart">
      {all.length < 2
        ? L(`记满两次以后显示（每 ${store.cfg?.refresh_minutes} 分钟记一次）`, `Shows up after two records (one every ${store.cfg?.refresh_minutes} min)`)
        : L('这段时间记录太少，换个范围看看', 'Too few records in this range, try another one')}
    </div>
  {/if}
</div>
<div class="rangebar">
  <div class="seg">
    {#each RANGES as r (r)}
      <button aria-pressed={range === r} onclick={() => { range = r; localStorage.setItem('range', String(r)); }}>{rangeLabel(r)}</button>
    {/each}
  </div>
  {#if rch != null}
    <span class="sub">
      {L(`${rangeLabel(range)}总资产`, `${rangeLabel(range)} total`)}
      <span class={rch >= 0 ? 'up' : 'down'}>{signed(rch)}{P(`${rch >= 0 ? '+' : ''}${f(first ? (rch / first) * 100 : 0, 1)}%`)}</span>
      · {L('含加减仓', 'incl. adding/removing items')}
    </span>
  {/if}
</div>

<h2 class="sec">
  <span>{L('持仓', 'Holdings')}</span>
  <span class="sub">
    {store.rows.length
      ? L(`${store.rows.length} 种${missing ? `，${missing} 种暂时没有价格，没算进总值` : ''}`, `${store.rows.length} items${missing ? `, ${missing} without a price (not counted)` : ''}`)
      : L('还没有持仓：到"编辑持仓"里添加', 'No holdings yet: add some under Edit holdings')}
  </span>
</h2>
<div class="panel scroll">
  <table class="stack pos">
    <thead><tr><th>{L('物品', 'Item')}</th><th>{L('数量', 'Qty')}</th><th>{L('现价', 'Price')}</th><th>{L('市值', 'Value')}</th><th>{L('占比', 'Share')}</th><th>{L('24 小时', '24h')}</th></tr></thead>
    <tbody>
      {#each store.rows as { h, p, v } (h.id)}
        {const d = $derived(d1(p))}
        <tr>
          <td><div class="item"><Icon src={p?.img} /><div><b>{store.name(h.id)}</b><small>{store.sub(h.id, h.cat || p?.cat)}</small></div></div></td>
          <td data-l={L('数量', 'Qty')}>{f(h.qty, h.qty % 1 ? 2 : 0)}</td>
          <td data-l={L('现价', 'Price')}>{#if p}{fp(p.div)}{:else}<span class="sub">{L('暂无', 'n/a')}</span>{/if}</td>
          <td data-l={L('市值', 'Value')} class="val">{f(v, 2)}</td>
          <td data-l={L('占比', 'Share')}>{pctOf(v) == null ? '—' : f(pctOf(v), 1) + '%'}</td>
          <td data-l={L('24 小时', '24h')}>
            {#if d == null}<span class="pill na">—</span>
            {:else}
              <span class="pill {d >= 0 ? 'up' : 'down'}">{d >= 0 ? '+' : ''}{f(d, 2)}%</span>
              {#if v != null}<span class="sub2">{signed((v * d) / (100 + d))}</span>{/if}
            {/if}
          </td>
        </tr>
      {:else}
        <tr><td colspan="6" class="empty">{L('还没有持仓。到"编辑持仓"里搜索物品添加。', 'No holdings yet. Search for items under Edit holdings to add them.')}</td></tr>
      {/each}
    </tbody>
  </table>
</div>

<h2 class="sec">{L('资产配置', 'Allocation')}</h2>
<div class="mix">
  {#each priced.filter((x) => (x.v ?? 0) > 0) as x (x.h.id)}
    <i style="width:{pctOf(x.v)}%;background:{color.get(x.h.id)}" title={store.name(x.h.id)}></i>
  {/each}
</div>
<div class="legend">
  {#each priced.filter((x) => (x.v ?? 0) > 0) as x (x.h.id)}
    <span><i style="background:{color.get(x.h.id)}"></i>{store.name(x.h.id)} <b class="num">{f(pctOf(x.v), 0)}%</b></span>
  {/each}
</div>
<div class="lower">
  <div class="panel cats">
    <h2 style="font-size:17px">{L('按类别', 'By category')}</h2>
    {#each cats as [c, v], i (c)}
      <div class="cat">
        <span>{catName(c)}</span>
        <div class="bar"><i style="width:{pctOf(v)}%;background:{PAL[i % PAL.length]}"></i></div>
        <span class="v">{f(v, 1)}<small>{f(pctOf(v), 0)}%</small></span>
      </div>
    {:else}
      <p class="sub">{L('还没有持仓', 'No holdings yet')}</p>
    {/each}
  </div>
  {#if top && tot}
    {const share = $derived((top.v ?? 0) / tot)}
    <div class="cards">
      <div class="panel card">
        <small>{L('最大的一样', 'Largest holding')}</small>
        <div class="who"><Icon src={top.p?.img} /><b>{store.name(top.h.id)}</b></div>
        <p>
          <span class={share > 0.3 ? 'bad' : 'good'}>{L(`占 ${f(share * 100, 0)}%`, `${f(share * 100, 0)}% of total`)}</span>{share > 0.3
            ? L('，太集中了：它一跌，整体跟着跌', '. Too concentrated: if it drops, everything drops')
            : L('，不算太集中', '. Not too concentrated')}
        </p>
      </div>
      <div class="panel card">
        <small>{L('前 3 样合计', 'Top 3 combined')}</small>
        <b>{f((top3.reduce((s, x) => s + (x.v ?? 0), 0) / tot) * 100, 0)}%</b>
        <p>{top3.map((x) => store.name(x.h.id)).join(SEP())}</p>
      </div>
      <div class="panel card">
        <small>{L('随时好卖的部分', 'Easy to sell anytime')}</small>
        <b class={easy / tot >= 0.6 ? 'good' : 'mid'}>{f((easy / tot) * 100, 0)}%</b>
        <p>{hard.length ? L('难卖：', 'Hard to sell: ') + hard.map((x) => store.name(x.h.id)).join(SEP()) : L('没有特别难卖的东西', 'Nothing hard to sell')}</p>
      </div>
      {#if adv.league_day != null}
        <div class="panel card">
          <small>{L(`今晚的建议 · 赛季第 ${adv.league_day} 天`, `Tonight · league day ${adv.league_day}`)}</small>
          <b class={adv.action.k === 'sell' ? 'mid' : 'good'}>{
            adv.action.k === 'sell' ? L(`换回约 ${f(adv.action.amount, 0)} 神圣石`, `Convert ~${f(adv.action.amount, 0)} Div back`)
            : adv.action.k === 'buy' ? L(`换入约 ${f(adv.action.amount, 0)} 神圣石的物品`, `Swap ~${f(adv.action.amount, 0)} Div into items`)
            : L('不用操作', 'No action')}</b>
          <p>{L(`目标：物品占 ${f(adv.target * 100, 0)}%`, `Target: ${f(adv.target * 100, 0)}% in items`)}{adv.current != null ? L(`，现在 ${f(adv.current * 100, 0)}%`, `, now ${f(adv.current * 100, 0)}%`) : ''}</p>
          <button onclick={() => store.show('rec')}>{L('看详情', 'See details')}</button>
        </div>
      {/if}
    </div>
  {/if}
</div>
