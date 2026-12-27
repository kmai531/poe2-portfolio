<script lang="ts">
  import { api, WINDOW_HOURS, type CloseAction } from '../api';
  import { CHA, DIV, EXA, L, act } from '../i18n.svelte';
  import { f, fp } from '../fmt';
  import { CHAOS_PER_DIV, store } from '../store.svelte';
  import Icon from './Icon.svelte';
  import { updates } from '../update.svelte';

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

  async function setClose(a: CloseAction) {
    try { await api.setCloseAction(a); } catch (e) { console.error(e); }
    await store.load();
  }
  async function setAuto(on: boolean) {
    try { await api.setAutostart(on); } catch (e) { console.error(e); }
    await store.load();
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
        '按现在的价格判断，改完自动保存。触发时 app 顶部会出现红色提示，"提醒和设置"标签上显示数量；app 在托盘里时，鼠标放到托盘图标上能看到有几个提醒触发。不会弹 Windows 系统通知。',
        'Checked against current prices; changes save automatically. When one triggers, a red notice appears at the top of the app and the Alerts & settings tab shows a count; while the app is in the tray, hover its tray icon to see how many fired. No Windows notifications.')}</p>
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
        <label for="league">{L('赛季', 'League')}</label>
        <input id="league" type="text" value={cfg.league}
          onchange={(e) => { cfg.league = e.currentTarget.value.trim(); store.edited(); }} />
        <label class="check"><input type="checkbox" checked={st.autostart} onchange={(e) => setAuto(e.currentTarget.checked)} />{L('开机自动启动（在托盘里运行）', 'Start with Windows (runs in the tray)')}</label>
        <label for="closeact">{L('关闭窗口时', 'When I close the window')}</label>
        <select id="closeact" value={st.close_action} onchange={(e) => setClose(e.currentTarget.value as CloseAction)}>
          <option value="ask">{L('每次都问', 'Ask every time')}</option>
          <option value="tray">{L('最小化到托盘', 'Minimize to tray')}</option>
          <option value="quit">{L('完全退出', 'Quit')}</option>
        </select>
      </div>
    </div>
    <div class="panel">
      <h2>{L('数据', 'Data')}</h2>
      <p class="sub" style="margin:0 0 6px">{L('所有数据只存在这台电脑上：', 'Everything is stored only on this PC:')}</p>
      <div class="path">{st.data_dir}</div>
      <div class="set">
        <span class="lbl">{L('交易所数据', 'Exchange data')}</span>
        <p class="sub" style="margin:0">{L(`最近一周已有 ${st.sync.stored} / ${WINDOW_HOURS} 小时`, `${st.sync.stored} of ${WINDOW_HOURS} hours of the last week stored`)}</p>
        {#if st.sync.running && st.sync.total > 1}
          <p class="sub" style="margin:0">{L(`正在补 ${st.sync.done} / ${st.sync.total} 小时`, `Catching up ${st.sync.done} / ${st.sync.total} hours`)}</p>
          <progress max={st.sync.total} value={st.sync.done}></progress>
        {/if}
        {#if st.sync.error}<p class="err" style="margin:0">{L('上次没取到（会自动重试）：', 'Last attempt failed (retrying automatically): ')}{st.sync.error}</p>{/if}
        <p class="sub" style="margin:0">{L(
          '每小时从 GGG 官方的通货交易所记录（web.poecdn.com）取一份，压缩后约 200 KB。app 关着的时候不会取；再打开时自动补上缺的小时，最多补一周（第一次约 3 分钟）。',
          "One digest per hour from GGG's official exchange history (web.poecdn.com), about 200 KB compressed. Nothing is fetched while the app is closed; missing hours are filled in when you open it again, up to a week back (about 3 minutes the first time).")}</p>
      </div>
      <div class="set">
        <span class="lbl">{L('版本', 'Version')}</span>
        <div class="row" style="align-items:center;flex-wrap:wrap">
          <span>{st.version}</span>
          <button onclick={() => updates.check(true)} disabled={updates.checking || updates.installing}>{updates.checking ? L('正在检查…', 'Checking…') : L('检查更新', 'Check for updates')}</button>
          {#if updates.info}<button class="pri" onclick={() => updates.install()} disabled={updates.installing}>{L(`更新到 ${updates.info.version}`, `Update to ${updates.info.version}`)}</button>{/if}
        </div>
        {#if updates.result === 'none'}<p class="sub" style="margin:0">{L('已经是最新版本。', 'You have the newest version.')}</p>
        {:else if updates.result}<p class="err" style="margin:0">{L('检查失败：', 'Check failed: ')}{updates.result}</p>{/if}
        <p class="sub" style="margin:0">{L(
          'app 打开时会自动检查一次，之后每 12 小时一次。有新版本时顶部会提示，点"更新并重启"才会下载安装（约 3 MB），持仓和记录都会保留。',
          'The app checks when it opens and every 12 hours. A newer version shows a notice at the top; it downloads and installs (about 3 MB) only when you click Update and restart. Holdings and history are kept.')}</p>
      </div>
    </div>
  </div>
</div>
