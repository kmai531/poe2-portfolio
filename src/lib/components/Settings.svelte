<script lang="ts">
  import { api } from '../api';
  import { CHA, DIV, EXA, L, SEP, act } from '../i18n.svelte';
  import { f, fp } from '../fmt';
  import { CHAOS_PER_DIV, store } from '../store.svelte';
  import Icon from './Icon.svelte';

  const st = $derived(store.st!);
  const cfg = $derived(store.cfg!);
  const hitSet = $derived(new Set(store.hits));

  function setRule(i: number, raw: string) {
    const n = parseFloat(raw);
    if (!isFinite(n)) return;
    cfg.rules[i].value = n;
    store.edited();
  }
  function delRule(i: number) {
    cfg.rules.splice(i, 1);
    store.edited();
  }

  // New alert
  let nId = $state(CHAOS_PER_DIV);
  let nOp = $state<'<' | '>'>('<');
  let nVal = $state<number | null>(null);
  let nAct = $state('');
  function addRule(e: SubmitEvent) {
    e.preventDefault();
    if (nVal == null || !isFinite(Number(nVal))) return;
    cfg.rules.push({ id: nId, op: nOp, value: Number(nVal), action: nAct.trim() });
    nVal = null; nAct = '';
    store.edited();
  }

  async function setAuto(on: boolean) {
    try { await api.setAutostart(on); } catch (e) { console.error(e); }
    await store.load();
  }

  let dir = $state('');
  let importMsg = $state('');
  let importErr = $state(false);
  async function doImport() {
    importMsg = L('正在导入…', 'Importing…'); importErr = false;
    try {
      const r = await api.importLegacy(dir);
      importMsg = L(
        `导入完成：${r.holdings} 样持仓、${r.rules} 条提醒、${r.snapshots} 条总值记录、${r.item_prices} 条物品价格记录。`,
        `Imported ${r.holdings} holdings, ${r.rules} alerts, ${r.snapshots} value records and ${r.item_prices} item price records.`);
      await store.load();
    } catch (e) {
      importErr = true;
      importMsg = L('导入失败：', 'Import failed: ') + String(e);
    }
  }
</script>

<div class="cols">
  <div class="stack-col">
    <div class="panel">
      <h2>{L('卖出提醒', 'Sell alerts')}</h2>
      {#each cfg.rules as ru, i (i)}
        {const cpd = $derived(ru.id === CHAOS_PER_DIV)}
        {const cur = $derived(store.rulePrice(ru))}
        {const hit = $derived(hitSet.has(ru))}
        <div class="rule">
          <Icon src={store.img(cpd ? 'chaos' : ru.id)} />
          <div class="cond">
            {cpd ? L('1 神圣石换的混沌石', 'Chaos per 1 Divine') : store.name(ru.id) + L(' 单价', ' price')}
            {ru.op === '<' ? L('低于', 'below') : L('高于', 'above')}
            <input type="number" step="any" value={ru.value} aria-label={L('阈值', 'Threshold')} oninput={(e) => setRule(i, e.currentTarget.value)} />
            {cpd ? L('个', '') : DIV()}
          </div>
          <span class="chip {hit ? 'hit' : 'ok'}">{hit ? L('触发', 'Triggered') : L('正常', 'OK')}</span>
          <div class="now">
            {L('现在', 'Now')} {cpd ? f(cur, 2) : fp(cur)}{ru.action ? ` → ${act(ru.action)}` : ''}
            <button class="x" onclick={() => delRule(i)}>{L('删除', 'Delete')}</button>
          </div>
        </div>
      {:else}
        <p class="sub">{L('还没有提醒。', 'No alerts yet.')}</p>
      {/each}
      <form class="set" onsubmit={addRule}>
        <label for="nid">{L('新提醒', 'New alert')}</label>
        <div class="row">
          <select id="nid" bind:value={nId}>
            <option value={CHAOS_PER_DIV}>{L('1 神圣石换的混沌石', 'Chaos per 1 Divine')}</option>
            {#each store.rows as { h } (h.id)}<option value={h.id}>{store.name(h.id)}</option>{/each}
          </select>
          <select bind:value={nOp} aria-label={L('条件', 'Condition')}>
            <option value="<">{L('低于', 'below')}</option>
            <option value=">">{L('高于', 'above')}</option>
          </select>
          <input type="number" step="any" bind:value={nVal} placeholder={L('阈值', 'Threshold')} aria-label={L('阈值', 'Threshold')} />
        </div>
        <div class="row">
          <input bind:value={nAct} placeholder={L('触发时做什么（可不填）', 'What to do when it fires (optional)')} maxlength="120" />
          <button type="submit">{L('添加', 'Add')}</button>
        </div>
      </form>
      <p class="sub" style="margin:12px 0 0">{L(
        '按现在的价格判断，改完自动保存。触发时页面顶部变红，并弹出系统通知（窗口关掉、在托盘里运行时也会弹）。',
        'Checked against current prices; changes save automatically. When one triggers, the top of the page turns red and you get a system notification, even while the app runs in the tray.')}</p>
    </div>
  </div>
  <div class="stack-col">
    <div class="panel">
      <h2>{L('比价', 'Exchange rates')}</h2>
      {#if st.rates.chaos}
        <div class="rate"><Icon src={store.img('chaos')} /><b class="num">{f(st.rates.chaos, 2)}</b><span>{CHA()} = 1 {DIV()}</span></div>
      {/if}
      {#if st.rates.exalted}
        <div class="rate"><Icon src={store.img('exalted')} /><b class="num">{f(st.rates.exalted, 1)}</b><span>{EXA()} = 1 {DIV()}</span></div>
      {/if}
      <div class="set">
        <label for="mins">{L('价格刷新间隔（分钟）', 'Price refresh interval (minutes)')}</label>
        <input id="mins" type="number" min="1" max="120" step="1" value={cfg.refresh_minutes}
          onchange={(e) => { cfg.refresh_minutes = Math.min(120, Math.max(1, parseFloat(e.currentTarget.value) || 5)); store.edited(); }} />
        <label for="league">{L('赛季', 'League')}</label>
        <input id="league" type="text" value={cfg.league}
          onchange={(e) => { cfg.league = e.currentTarget.value.trim(); store.edited(); }} />
        <label class="check"><input type="checkbox" checked={st.autostart} onchange={(e) => setAuto(e.currentTarget.checked)} />{L('开机自动启动（在托盘里运行）', 'Start with Windows (runs in the tray)')}</label>
      </div>
      {#if st.error}<p class="err">{L('部分数据没取到（会沿用上次的价格）：', 'Some data failed to load (using the last prices): ')}{st.error}</p>{/if}
      {#if st.primary && st.primary !== 'divine'}<p class="err">{L(`注意：poe.ninja 主计价货币变成了 ${st.primary}，单价不再是神圣石。`, `Note: poe.ninja's base currency is now ${st.primary}, so prices are no longer in Divine.`)}</p>{/if}
    </div>
    <div class="panel">
      <h2>{L('数据', 'Data')}</h2>
      <p class="sub" style="margin:0 0 6px">{L('所有数据只存在这台电脑上：', 'Everything is stored only on this PC:')}</p>
      <div class="path">{st.data_dir}</div>
      <div class="set">
        <span class="lbl">{L('历史价格（用于研究和回测）', 'Price history (for research and backtests)')}</span>
        {#if st.hist.running && st.hist.total}
          <p class="sub" style="margin:0">{L(`正在下载 ${st.hist.league}：${st.hist.done} / ${st.hist.total} 个物品`, `Downloading ${st.hist.league}: ${st.hist.done} / ${st.hist.total} items`)}</p>
          <progress max={st.hist.total} value={st.hist.done}></progress>
        {:else if st.hist.running}
          <p class="sub" style="margin:0">{L('正在检查缺哪些天的数据…', 'Checking which days are missing…')}</p>
        {/if}
        {#each st.hist.stored as [lg, n] (lg)}
          <p class="sub" style="margin:0">{lg}{SEP()}{L(`${n} 个物品有每日历史`, `${n} items with daily history`)}</p>
        {:else}
          {#if !st.hist.running}<p class="sub" style="margin:0">{L('启动后会在后台自动下载。', 'Downloads automatically in the background after start.')}</p>{/if}
        {/each}
        {#if st.hist.error}<p class="err" style="margin:0">{st.hist.error}</p>{/if}
        <p class="sub" style="margin:0">{L('从 poe.ninja 慢速下载（每 1.2 秒一次请求），每次打开 app 都会补上缺的天数，不用一直开着。', 'Downloaded slowly from poe.ninja (one request every 1.2 s). Missing days are filled in whenever the app is open, so it does not need to run all the time.')}</p>
      </div>
      <div class="set">
        <label for="legacy">{L('从旧版（tracker.py）导入：data 文件夹路径', 'Import from the old tracker.py: path to its data folder')}</label>
        <div class="row">
          <input id="legacy" bind:value={dir} placeholder="…\asset_tracker\data" />
          <button onclick={doImport} disabled={!dir.trim()}>{L('导入', 'Import')}</button>
        </div>
        {#if importMsg}<p class={importErr ? 'err' : 'sub'} style="margin:4px 0 0">{importMsg}</p>{/if}
        <p class="sub" style="margin:4px 0 0">{L('导入会用旧版的持仓和提醒替换现在的，并把旧的走势记录合并进来。', 'Importing replaces the current holdings and alerts with the old ones and merges in the old value history.')}</p>
      </div>
    </div>
  </div>
</div>
