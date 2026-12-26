<script lang="ts">
  import { BAND, HORIZON } from '../api';
  import { L, SEP, catName, flagText } from '../i18n.svelte';
  import { f, fp } from '../fmt';
  import { store } from '../store.svelte';
  import Icon from './Icon.svelte';
  import Pct from './Pct.svelte';

  const st = $derived(store.st!);
  const adv = $derived(st.advice);
  const a = $derived(adv.action);
  const pctN = (x: number) => f(x * 100, 0) + '%';
  const targetText = $derived(
    adv.target >= 0.99 ? L('可以拿流动性好的物品', 'Fine to hold liquid items')
    : adv.target > 0.01 ? L('物品和神圣石各一半左右', 'About half items, half Divine')
    : L('拿着神圣石', 'Hold Divine'));
  // League day → calendar date (today is adv.league_day).
  const dateOf = (d: number) => {
    const t = new Date(st.now * 1000 + (d - (adv.league_day ?? 0)) * 86_400_000);
    return t.toLocaleDateString(L('zh-CN', 'en-US'), { month: 'short', day: 'numeric' });
  };
  const change = $derived(adv.outlook.find(([, e]) => e !== adv.target) ?? null);
  const hist = $derived(st.hist);
</script>

<h2>
  <span>{L('今晚该怎么拿', 'What to hold tonight')}</span>
  <span class="sub">{adv.league_day == null ? '' : L(`赛季第 ${adv.league_day} 天 · 参考 ${adv.past_leagues} 个往期赛季`, `League day ${adv.league_day} · based on ${adv.past_leagues} past leagues`)}</span>
</h2>

{#if adv.league_day == null}
  <div class="panel recbest">
    <span class="tag">{L('还在准备', 'Getting ready')}</span>
    <p class="big">{L('拿着神圣石', 'Hold Divine')}</p>
    <p class="sub">{hist.running && hist.total
      ? L(`正在下载历史价格（${hist.league}：${hist.done} / ${hist.total}），下载完就会给出建议。`, `Downloading price history (${hist.league}: ${hist.done} / ${hist.total}); advice appears when it's done.`)
      : L('还没有这个赛季的历史价格。app 开着时会自动下载。', 'No price history for this league yet. It downloads automatically while the app is open.')}</p>
  </div>
{:else}
<div class="recgrid">
  <div class="panel recbest">
    <span class="tag">{L('目标', 'Target')}</span>
    <p class="big">{targetText}</p>
    <div class="split">
      <span>{L('目标物品占比', 'Target in items')}</span><div class="bar"><i style="width:{adv.target * 100}%"></i></div><b>{pctN(adv.target)}</b>
      {#if adv.current != null}
        <span>{L('你现在', 'You now')}</span><div class="bar cur"><i style="width:{adv.current * 100}%"></i></div><b>{pctN(adv.current)}</b>
      {/if}
    </div>
    <p class="sub" style="margin:2px 0 0">{L('神圣石以外的东西都算"物品"（包括混沌石、崇高石）。', 'Everything except Divine counts as "items" (Chaos and Exalted too).')}</p>

    <div class="act">
      {#if a.k === 'hold'}
        <h3>{L('今晚不用操作', 'No action tonight')}</h3>
        <p class="sub" style="margin:0">{adv.current == null
          ? L('还没有持仓。上面是现在建议的比例。', 'No holdings yet. The split above is what is advised now.')
          : L(`你的比例离目标不到 ${pctN(BAND)}。每换一次来回要付 3–9%，差不多就别动。`, `Your split is within ${pctN(BAND)} of the target. Every swap costs 3–9% round trip, so close enough is good enough.`)}</p>
      {:else if a.k === 'unpriced'}
        <h3>{L('有持仓还没价格', 'Some holdings have no price')}</h3>
        <p class="sub" style="margin:0">{L('等价格取到以后才能算比例。', 'The split can be computed once every holding is priced.')}</p>
      {:else if a.k === 'no_divine'}
        <h3>{L('不用操作', 'Nothing to do')}</h3>
        <p class="sub" style="margin:0">{L('建议多拿物品，但你的持仓里没有可以换的神圣石。', 'More items are advised, but there is no Divine in your holdings to swap.')}</p>
      {:else if a.k === 'buy'}
        <h3>{L(`把约 ${f(a.amount, 0)} 个神圣石分散换成这些`, `Swap about ${f(a.amount, 0)} Divine into this basket`)}</h3>
        {#each a.lines as l (l.id)}
          <div class="plan">
            <Icon src={l.img} />
            <div class="nm">{store.name(l.id)}<small>{catName(l.cat)} · {L(`约 ${f(l.spend, 1)} 神圣石 · 日成交 ${f(l.vol, 0)}`, `≈ ${f(l.spend, 1)} Divine · ${f(l.vol, 0)} Div/day traded`)}</small></div>
            <div class="q">{L(`${f(l.units, 0)} 个`, `×${f(l.units, 0)}`)}</div>
          </div>
        {/each}
        <p class="sub" style="margin:8px 0 0">{L('只挑成交量最大的物品、平均分配，不猜哪个会涨得最多（回测里猜不准）。', 'Only the most traded items, split evenly. No guessing which will rise most: backtests showed that does not work.')}</p>
      {:else if a.k === 'sell'}
        <h3>{L(`把约 ${f(a.amount, 0)} 个神圣石的物品换回神圣石`, `Convert about ${f(a.amount, 0)} Divine of items back to Divine`)}</h3>
        {#each a.lines as l (l.id)}
          <div class="plan">
            <Icon src={l.img} />
            <div class="nm">{store.name(l.id)}<small>{L(`约 ${f(l.value, 1)} 神圣石 · 成本约 ${f(l.cost, 0)}%`, `≈ ${f(l.value, 1)} Divine · ~${f(l.cost, 0)}% cost`)}{
              l.hard ? L(' · 难卖，分几晚慢慢卖', ' · hard to sell, spread it out') : ''}{
              l.nights && l.nights > 1 ? L(` · 约 ${l.nights} 晚卖完`, ` · ~${l.nights} nights`) : ''}</small></div>
            <div class="q">{L(`${f(l.qty, 0)} 个`, `×${f(l.qty, 0)}`)}</div>
          </div>
        {/each}
        <p class="sub" style="margin:8px 0 0">{L('最好卖、成本最低的排在前面。每晚不超过该物品日成交量的 10%。', 'Cheapest to sell first. Never more than 10% of an item\'s daily volume in one night.')}</p>
      {/if}
    </div>
  </div>

  <div class="panel recside">
    <h3 style="font:600 16px/1.3 var(--serif);color:var(--gold);margin:0 0 6px">{L('依据：往期赛季的这个阶段', 'Why: past leagues at this point')}</h3>
    {#if adv.votes.length}
      <table class="mini">
        <thead><tr><th>{L('赛季', 'League')}</th><th>{L('物品篮子 14 天 vs 神圣石', 'Item basket 14d vs Divine')}</th><th>{L('亏的天数', 'Days lost')}</th></tr></thead>
        <tbody>
          {#each adv.votes as v (v.league)}
            <tr><td>{v.league}</td><td><Pct v={v.median} d={1} /></td><td>{pctN(v.lost)}</td></tr>
          {/each}
        </tbody>
      </table>
      <p class="sub" style="margin:6px 0 0">{L(`已扣 3% 来回成本。${adv.votes.filter((v) => v.beat).length} / ${adv.votes.length} 个赛季在这个阶段拿物品跑赢神圣石。`, `After a 3% round trip. ${adv.votes.filter((v) => v.beat).length} of ${adv.votes.length} leagues: items beat Divine at this point.`)}</p>
    {:else}
      <p class="sub">{L('往期赛季没有这么长的数据，保守起见拿神圣石。', 'No past league has data this far in, so the safe default is Divine.')}</p>
    {/if}

    {#if adv.outlook.length}
      <h3 style="font:600 16px/1.3 var(--serif);color:var(--gold);margin:16px 0 4px">{L('接下来 4 周', 'Next 4 weeks')}</h3>
      <div class="outlook">
        {#each adv.outlook as [d, e] (d)}<i class={e >= 0.99 ? 'e1' : e > 0.01 ? 'e5' : ''} title={L(`第 ${d} 天（${dateOf(d)}）：物品 ${pctN(e)}`, `Day ${d} (${dateOf(d)}): ${pctN(e)} items`)}></i>{/each}
      </div>
      <div class="outlook-ax"><span>{dateOf(adv.outlook[0][0])}</span><span>{dateOf(adv.outlook[adv.outlook.length - 1][0])}</span></div>
      <p class="sub" style="margin:6px 0 0">{change
        ? L(`按往期规律，大约第 ${change[0]} 天（${dateOf(change[0])}）起建议改成物品 ${pctN(change[1])}。`, `By past leagues, from about day ${change[0]} (${dateOf(change[0])}) the advice changes to ${pctN(change[1])} items.`)
        : L('未来 4 周建议不变。', 'No change expected in the next 4 weeks.')}</p>
    {/if}
  </div>
</div>

{#if adv.track.length}
  <div class="panel" style="margin-top:16px;padding:16px 20px">
    <h3 style="font:600 16px/1.3 var(--serif);color:var(--gold);margin:0 0 6px">{L('回测：照这个规则做会怎样', 'Backtest: following this rule')}</h3>
    <table class="mini">
      <thead><tr><th>{L('赛季', 'League')}</th><th>{L('照规则做', 'Follow the rule')}</th><th>{L('最大回撤', 'Worst drop')}</th><th>{L('一直拿物品', 'Always items')}</th><th>{L('最大回撤', 'Worst drop')}</th><th>{L('一直拿神圣石', 'Always Divine')}</th></tr></thead>
      <tbody>
        {#each adv.track as t (t.league)}
          <tr><td>{t.league}</td><td><Pct v={t.follow} d={0} /></td><td>{f(t.follow_dd, 0)}%</td><td><Pct v={t.always} d={0} /></td><td>{f(t.always_dd, 0)}%</td><td>0%</td></tr>
        {/each}
      </tbody>
    </table>
    <p class="sub" style="margin:6px 0 0">{L(
      '每个赛季只用"其他赛季"的数据来决定，避免拿答案去对答案。相对神圣石计算，已扣成本。只有这几个赛季的样本，结果仅供参考。',
      'Each league is judged only with rules built from the other leagues, so it never sees its own answers. Versus Divine, after costs. Only a few leagues of data, so treat it as a guide.')}</p>
  </div>
{/if}
{/if}

<details class="movers">
  <summary>{L('市场异动（仅供参考，不是推荐）', 'Market movers (for information, not advice)')}</summary>
  <div class="panel scroll recrank">
    <table class="stack">
      <thead><tr><th>#</th><th>{L('物品', 'Item')}</th><th>{L(`${HORIZON} 天趋势估计`, `${HORIZON}d trend est.`)}</th><th>{L('日波动', 'Daily vol.')}</th><th>{L('昨天', 'Yesterday')}</th><th>{L('7 天', '7d')}</th><th>{L('日成交（神圣石）', 'Daily volume (Div)')}</th><th>{L('单价', 'Price')}</th></tr></thead>
      <tbody>
        {#each st.recs as r, i (r.id)}
          <tr>
            <td>{i + 1}</td>
            <td><div class="item"><Icon src={r.img} /><div><b>{store.name(r.id)}</b><small>{catName(r.cat)}{r.flags.length ? ' · ' + r.flags.map(flagText).join(SEP()) : ''}</small></div></div></td>
            <td data-l={L(`${HORIZON} 天趋势估计`, `${HORIZON}d trend est.`)}><Pct v={r.exp_net} d={2} /></td>
            <td data-l={L('日波动', 'Daily vol.')}>{f(r.sigma, 1)}%</td>
            <td data-l={L('昨天', 'Yesterday')}><Pct v={r.d1} /></td>
            <td data-l={L('7 天', '7d')}><Pct v={r.chg7} d={0} /></td>
            <td data-l={L('日成交（神圣石）', 'Daily volume (Div)')}>{f(r.vol, 0)}</td>
            <td data-l={L('单价', 'Price')}>{fp(r.div)}</td>
          </tr>
        {:else}
          <tr><td colspan="8" class="empty">{L('还在取数据…', 'Still loading…')}</td></tr>
        {/each}
      </tbody>
    </table>
  </div>
  <p class="sub note">{L('短期趋势在回测里没有稳定的预测力（追涨在赛季中后期反而亏），所以这里只是让你看看市场在动什么。', 'Short-term trends had no reliable predictive power in backtests (chasing rises lost money after the first weeks), so this only shows what the market is doing.')}</p>
</details>

<div class="sub note">
  <p style="margin:0">{L(
    '怎么算的：在每个往期赛季，把同一天成交量 1 万神圣石以上的物品等权组成一篮子，看持有 14 天、扣掉 3% 成本后是否跑赢神圣石（取前后 3 天的中位数）。往期赛季里跑赢的比例，就是现在建议的物品占比。每结束一个赛季，样本就多一个，规则会自动更新。',
    'How it works: in each past league, take an equal-weight basket of items trading over 10,000 Divine a day on this league day, hold 14 days, subtract a 3% round trip, and check whether it beat Divine (median of the surrounding ±3 days). The share of past leagues where it did is the advised share in items. Every league that ends adds a sample, and the rule updates itself.')}</p>
</div>
