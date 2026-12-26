<script lang="ts">
  import { L, SEP, ZH, catName, flagText, ui } from '../i18n.svelte';
  import { f, fp, units } from '../fmt';
  import { store } from '../store.svelte';
  import Icon from './Icon.svelte';
  import Pct from './Pct.svelte';

  const st = $derived(store.st!);
  const recs = $derived(st.recs);
  const good = $derived(recs.filter((r) => r.score > 0));
  const b = $derived(good[0]);
  let amt = $state(Number(localStorage.getItem('recamt') ?? 10));
  const age = $derived(st.catalog_at ? Math.round((st.now - st.catalog_at) / 60) : null);

  // Split across the top 3 affordable picks by score, whole units only; leftovers go to the
  // pick furthest below its target share.
  const plan = $derived.by(() => {
    const a = Math.max(0, Number(amt) || 0);
    const top = good.filter((r) => r.div <= a).slice(0, 3);
    const sum = top.reduce((s, r) => s + r.score, 0);
    const alloc = top.map((r) => { const goal = (a * r.score) / sum; return { r, goal, n: Math.floor(goal / r.div) }; });
    let used = alloc.reduce((s, x) => s + x.n * x.r.div, 0);
    for (let guard = 0; guard < 5000; guard++) {
      const fit = alloc.filter((x) => x.r.div <= a - used + 1e-9);
      if (!fit.length) break;
      const x = fit.reduce((p, c) => (c.goal - c.n * c.r.div > p.goal - p.n * p.r.div ? c : p));
      x.n++; used += x.r.div;
    }
    return { a, used, lines: alloc.filter((x) => x.n > 0) };
  });
</script>

<h2>
  <span>{L('现在把神圣石换成什么', 'What to swap Divine into now')}</span>
  <span class="sub">{age == null ? '' : L(`全部分类 ${age < 1 ? '刚刚' : age + ' 分钟前'}更新`, `All categories updated ${age < 1 ? 'just now' : age + ' min ago'}`)}</span>
</h2>
<div class="recgrid">
  <div class="panel recbest">
    {#if !recs.length}
      <span class="sub">{L('等 poe.ninja 全部分类取完就会出推荐（启动后大约半分钟）…', 'Picks appear once all poe.ninja categories are loaded (about 30 seconds after start)…')}</span>
    {:else if !b}
      <span class="tag">{L('建议', 'Advice')}</span>
      <div class="who"><Icon src={store.img('divine')} /><div><b>{L('先拿着神圣石', 'Hold Divine for now')}</b><small>{L('现在没有哪种通货的走势比神圣石好（所有候选分数都 ≤ 0）', 'Nothing is trending better than Divine right now (every candidate scores ≤ 0)')}</small></div></div>
    {:else}
      <span class="tag">{L('现在最推荐', 'Top pick')}</span>
      <div class="who">
        <Icon src={b.img} />
        <div>
          <b>{store.name(b.id)}</b>
          <small>{ZH[b.id] && ui.lang !== 'en' ? b.name + ' · ' : ''}{catName(b.cat)} · {L(`单价 ${fp(b.div)} 神圣石 · ${f(b.score, 1)} 分`, `${fp(b.div)} Divine each · score ${f(b.score, 1)}`)}</small>
        </div>
      </div>
      <div class="why">
        <div><small>{L('近 3 天平均每天', 'Avg per day, last 3d')}</small><b><Pct v={b.trend} /></b></div>
        <div><small>{L('7 天里上涨', 'Up days in 7d')}</small><b>{b.up} / {b.days}{L(' 天', '')}</b></div>
        <div><small>{L('7 天累计', '7d total')}</small><b><Pct v={b.chg7} d={0} /></b></div>
        <div><small>{L('每天成交（神圣石）', 'Daily volume (Div)')}</small><b>{f(b.vol, 0)}</b></div>
        <div><small>{L('每天波动', 'Daily volatility')}</small><b>{f(b.volat, 1)}%</b></div>
      </div>
      {#each b.flags as x, i (i)}<span class="flag">{flagText(x)}</span>{/each}
      <p style="margin:12px 0 0">
        {#if b.div >= 1}{L('1 个 = ', '1 = ')}<b>{fp(b.div)}</b>{L(' 个神圣石', ' Divine')}
        {:else}{L('1 个神圣石 ≈ ', '1 Divine ≈ ')}<b>{units(1 / b.div)}</b>{L(' 个', '')}{/if}
      </p>
    {/if}
  </div>
  <div class="panel recside">
    <div class="recamt">
      <label for="recamt">{L('要换多少个神圣石', 'How many Divine to swap')}</label>
      <input id="recamt" type="number" min="0" step="any" bind:value={amt} oninput={() => localStorage.setItem('recamt', String(amt ?? ''))} />
    </div>
    {#if !good.length}
      <p class="sub">{L('没有分数大于 0 的选择，建议这次不换。', 'Nothing scores above 0, so skip swapping this time.')}</p>
    {:else if !plan.lines.length}
      <p class="sub">{plan.a
        ? L(`${f(plan.a, 0)} 个神圣石买不起推荐的东西，多攒一点再换。`, `${f(plan.a, 0)} Divine can't afford any of the picks. Save up a bit more first.`)
        : L('填一下要换多少个神圣石。', 'Enter how many Divine to swap.')}</p>
    {:else}
      <div class="sub" style="margin-bottom:4px">{L(`按分数分给买得起的前 ${plan.lines.length} 名：`, `Split by score across the top ${plan.lines.length} affordable picks:`)}</div>
      {#each plan.lines as { r, n } (r.id)}
        <div class="plan">
          <Icon src={r.img} />
          <div class="nm">{store.name(r.id)}<small>{L(`${f(r.score, 1)} 分 · 约 ${f(n * r.div, 1)} 个神圣石`, `Score ${f(r.score, 1)} · ≈ ${f(n * r.div, 1)} Divine`)}</small></div>
          <div class="q">{L(`${f(n, 0)} 个`, `×${f(n, 0)}`)}</div>
        </div>
      {/each}
      {#if plan.a - plan.used > 0.05}
        <p class="sub" style="margin:8px 0 0">{L(`剩下约 ${f(plan.a - plan.used, 1)} 个神圣石凑不成整个，可以留着或者换混沌石。`, `About ${f(plan.a - plan.used, 1)} Divine left over that can't buy a whole unit. Keep it or swap it to Chaos.`)}</p>
      {/if}
    {/if}
  </div>
</div>
<div class="panel scroll recrank">
  <table class="stack">
    <thead><tr><th>#</th><th>{L('物品', 'Item')}</th><th>{L('分数', 'Score')}</th><th>{L('近 3 天 / 天', 'Last 3d / day')}</th><th>{L('昨天', 'Yesterday')}</th><th>{L('7 天', '7d')}</th><th>{L('上涨天数', 'Up days')}</th><th>{L('日成交（神圣石）', 'Daily vol (Div)')}</th><th>{L('单价', 'Price')}</th></tr></thead>
    <tbody>
      {#each recs as r, i (r.id)}
        <tr class={r === b ? 'top' : ''}>
          <td>{i + 1}</td>
          <td><div class="item"><Icon src={r.img} /><div><b>{store.name(r.id)}</b><small>{catName(r.cat)}{r.flags.length ? ' · ' + r.flags.map(flagText).join(SEP()) : ''}</small></div></div></td>
          <td data-l={L('分数', 'Score')} class="val {r.score > 0 ? 'up' : 'down'}">{f(r.score, 1)}</td>
          <td data-l={L('近 3 天 / 天', 'Last 3d / day')}><Pct v={r.trend} /></td>
          <td data-l={L('昨天', 'Yesterday')}><Pct v={r.d1} /></td>
          <td data-l={L('7 天', '7d')}><Pct v={r.chg7} d={0} /></td>
          <td data-l={L('上涨天数', 'Up days')}>{r.up} / {r.days}</td>
          <td data-l={L('日成交（神圣石）', 'Daily vol (Div)')}>{f(r.vol, 0)}</td>
          <td data-l={L('单价', 'Price')}>{fp(r.div)}</td>
        </tr>
      {:else}
        <tr><td colspan="9" class="empty">{L('还在取数据…', 'Still loading…')}</td></tr>
      {/each}
    </tbody>
  </table>
</div>
<p class="sub note">{L(
  '怎么打分：近 3 天和 7 天的涨势（单日涨跌先截到 ±15%，一天暴涨拉不高分）＋ 上涨天数多加分 − 波动大扣分 ＋ 成交量大加分 − 7 天已涨超过 100% 扣分 − 昨天跌了扣分。拿着神圣石本身是 0 分，分数越高越值得换。只算每天成交 500 神圣石以上的东西（换了能卖回去）。数据是 poe.ninja 过去 7 天的市场走势，每次刷新重算；按走势排序，不保证接下来还会涨。',
  "How the score works: 3-day and 7-day trend (each day capped at ±15% so one spike can't inflate it) + more up days − high volatility + high volume − already up over 100% in 7 days − fell yesterday. Holding Divine scores 0; the higher the score, the better the swap. Only items trading over 500 Divine a day count (so you can sell back). Based on poe.ninja's last 7 days, recalculated every refresh; it ranks the trend and does not promise the price keeps rising.")}</p>
