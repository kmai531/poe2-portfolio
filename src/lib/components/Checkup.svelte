<script lang="ts">
  // Holdings check: for each holding, what is worth knowing before keeping or swapping it.
  // Only measured things: the past-league analog (research/analog.py: useful in league days
  // 0–28, the bottom of the ranking most of all), and what selling would cost now.
  import type { Analog, Price } from '../api';
  import { DIV, L } from '../i18n.svelte';
  import { f, liq } from '../fmt';
  import { store } from '../store.svelte';
  import Icon from './Icon.svelte';

  const TAIL = 0.2, LAST_DAY = 28;

  /** Round-trip cost of swapping out, from the measured gap between pairs (by 24h volume). */
  function cost(vol: number | null | undefined): number | null {
    if (vol == null) return null;
    return vol < 2_000 ? 9 : vol < 10_000 ? 6 : vol < 50_000 ? 3 : 1.5;
  }
  const short = (lg: string) => lg.split(' ').map((w) => w[0]).join('');
  const sg = (v: number) => `${v >= 0 ? '+' : ''}${f(v, 0)}%`;

  type Note = { tone: 'good' | 'bad' | 'mid'; text: string };
  function notes(p: Price | null, a: Analog | undefined, v: number | null, analogOn: boolean): Note[] {
    const out: Note[] = [];
    if (analogOn && a) {
      const past = a.past.map((x) => `${short(x.league)} ${sg(x.change)}`).join(L('、', ', '));
      const mkt = a.past.map((x) => sg(x.market)).join(L('、', ', '));
      if (a.rank <= TAIL && a.past.every((x) => x.change < x.market)) {
        out.push({ tone: 'bad', text: L(`历史同期跑输：往期接下来 14 天 ${past}（同期大盘 ${mkt}）`, `Lagged in past leagues: the next 14 days went ${past} (market ${mkt})`) });
      } else if (a.rank >= 1 - TAIL && a.past.every((x) => x.change > x.market)) {
        out.push({ tone: 'good', text: L(`历史同期跑赢：往期接下来 14 天 ${past}（同期大盘 ${mkt}）`, `Led in past leagues: the next 14 days went ${past} (market ${mkt})`) });
      }
    }
    const c = cost(p?.vol);
    if (c != null && c >= 6) {
      out.push({ tone: 'mid', text: L(`成交少：现在换掉大约要让价 ${c}%`, `Thinly traded: swapping out now costs about ${c}%`) });
    }
    const l = liq(v, p?.vol);
    if (l.k === 'bad') out.push({ tone: 'mid', text: L(`持有量${l.s}，一次卖完会压价，要分几天卖`, `You hold ${l.s}; selling it all at once would push the price down, so spread it over days`) });
    return out;
  }

  const st = $derived(store.st);
  const day = $derived(st?.league.day ?? null);
  const analogOn = $derived(day != null && day >= 0 && day <= LAST_DAY && (st?.league.past.length ?? 0) > 0);
  const rows = $derived(
    store.rows
      .filter((r) => r.h.id !== 'divine')
      .map((r) => ({ ...r, a: st?.analog[r.h.id], n: notes(r.p, st?.analog[r.h.id], r.v, analogOn) })),
  );
  const flagged = $derived(rows.filter((r) => r.n.length));
  const noRef = $derived(analogOn ? rows.filter((r) => !r.a && r.p).length : 0);
</script>

{#if st && store.rows.length}
  <h2 class="sec">
    <span>{L('持仓体检', 'Holdings check')}</span>
    <span class="sub">{day != null ? L(`赛季第 ${day + 1} 天`, `League day ${day + 1}`) : ''}{analogOn ? L(` · 对照 ${st.league.past.join('、')}`, ` · compared with ${st.league.past.join(', ')}`) : ''}</span>
  </h2>
  <div class="panel checkup">
    <p class="sub phase">
      {#if day == null}
        {L('这个赛季还没有往期对照数据，更新 app 后会有。下面只看卖出成本。', 'There is no past-league data for this league yet; an update will add it. Below is only what selling would cost.')}
      {:else if analogOn}
        {L('赛季头 4 周，往期同一段时间里谁涨谁跌的排名，对这个赛季有参考价值（回测里排名相关性 +0.2 到 +0.5）。只参考排名和方向，往期的涨跌幅度不是预测。',
          'In the first 4 weeks, how items ranked over the same days in past leagues has carried over (rank correlation +0.2 to +0.5 in backtests). Go by the ranking and direction only; past sizes of moves are not forecasts.')}
      {:else}
        {L(`赛季已经过了 4 周。回测显示这之后往期走势基本没有参考价值，所以下面只看卖出成本。`, 'The league is past its first 4 weeks; backtests show past leagues tell little after that, so below is only what selling would cost.')}
      {/if}
    </p>
    {#each flagged as r (r.h.id)}
      <div class="ck">
        <div class="item"><Icon src={r.p?.img} /><div><b>{store.name(r.h.id)}</b><small>{r.v != null ? `${f(r.v, 1)} ${DIV()}` : '—'}</small></div></div>
        <ul>{#each r.n as n, i (i)}<li class={n.tone}>{n.text}</li>{/each}</ul>
      </div>
    {/each}
    <p class="sub foot">
      {flagged.length
        ? L(`其余 ${rows.length - flagged.length} 个持仓没有需要特别注意的地方。`, `The other ${rows.length - flagged.length} holdings have nothing that stands out.`)
        : L('你的持仓没有需要特别注意的地方。', 'Nothing in your holdings stands out.')}
      {noRef ? L(` 其中 ${noRef} 个没有往期参考（新物品，或往期这时候成交太少）。`, ` ${noRef} have no past-league reference (new items, or too little trading then).`) : ''}
      {L('这里写的是往期发生过的事和现在的成交情况，不是买卖建议。', 'This is what happened in past leagues and how the item trades now, not advice to buy or sell.')}
    </p>
  </div>
{/if}
