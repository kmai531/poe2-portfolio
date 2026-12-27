<script lang="ts">
  import type { Price } from '../api';
  import { L, ZH, catName, ui } from '../i18n.svelte';
  import { f, fp, tm } from '../fmt';
  import { store } from '../store.svelte';
  import Icon from './Icon.svelte';

  const tot = $derived(store.total);

  // Keep row order still while a quantity is being typed, so the input doesn't jump away.
  let frozen = $state<string[] | null>(null);
  const rows = $derived.by(() => {
    if (!frozen) return store.rows;
    const idx = new Map(frozen.map((id, i) => [id, i]));
    return [...store.rows].sort((a, b) => (idx.get(a.h.id) ?? 1e9) - (idx.get(b.h.id) ?? 1e9));
  });

  function setQty(id: string, raw: string, final = false) {
    const h = store.cfg?.holdings.find((x) => x.id === id);
    if (!h) return;
    const n = parseFloat(raw);
    // While typing, an empty or half-typed box keeps the old value instead of snapping to 0.
    if (!isFinite(n) && !final) return;
    h.qty = Math.max(0, n || 0);
    store.edited();
  }
  function remove(id: string) {
    if (!store.cfg) return;
    store.cfg.holdings = store.cfg.holdings.filter((x) => x.id !== id);
    store.edited();
  }

  const saveText = $derived.by(() => {
    const s = store.saveState;
    return s.kind === 'dirty' ? L('有改动，马上自动保存…', 'Unsaved changes, saving shortly…')
      : s.kind === 'saving' ? L('正在保存…', 'Saving…')
      : s.kind === 'ok' ? `${L('已保存', 'Saved')} ${tm(s.at!, { hour12: false })}`
      : s.kind === 'bad' ? L('保存失败', 'Save failed') : '';
  });

  // Search to add
  let q = $state('');
  let qty = $state<number | null>(null);
  let picked = $state<Price | null>(null);
  let open = $state(false);
  let sel = $state(0);
  let msg = $state('');
  let qtyEl: HTMLInputElement;
  const norm = (s: string) => String(s || '').toLowerCase().replace(/[^a-z0-9\u4e00-\u9fff]+/g, ' ').trim();
  function search(text: string): Price[] {
    const n = norm(text);
    if (!n) return [];
    const words = n.split(' ');
    const out: [number, Price][] = [];
    for (const c of store.all) {
      const hay = norm(`${c.name} ${c.id} ${ZH[c.id] || ''}`);
      if (!words.every((w) => hay.includes(w))) continue;
      const name = norm(c.name);
      const rank = name.startsWith(n) || (ZH[c.id] || '').startsWith(n) ? 0 : (' ' + name).includes(' ' + words[0]) ? 1 : 2;
      out.push([rank, c]);
    }
    // Then by how much trades, so the item people mean comes first.
    return out.sort((a, b) => a[0] - b[0] || (b[1].vol ?? 0) - (a[1].vol ?? 0)).slice(0, 30).map((x) => x[1]);
  }
  const matches = $derived(open ? search(q) : []);
  function choose(c: Price) { picked = c; q = c.name; open = false; qtyEl?.focus(); }
  function onKey(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') { e.preventDefault(); if (!open) open = true; else if (matches.length) sel = (sel + 1) % matches.length; }
    else if (e.key === 'ArrowUp') { e.preventDefault(); if (matches.length) sel = (sel - 1 + matches.length) % matches.length; }
    else if (e.key === 'Enter' && open && matches[sel]) { e.preventDefault(); choose(matches[sel]); }
    else if (e.key === 'Escape') open = false;
  }
  function add(e: SubmitEvent) {
    e.preventDefault();
    if (!store.cfg) return;
    const n = Math.max(0, Number(qty) || 0);
    const found = search(q);
    const c = picked || found.find((c) => norm(c.name) === norm(q)) || (found.length === 1 ? found[0] : null);
    if (!c) { msg = L('请先从下拉列表里选一个物品', 'Pick an item from the list first'); open = true; return; }
    const ex = store.cfg.holdings.find((h) => h.id === c.id);
    if (ex) ex.qty += n; else store.cfg.holdings.push({ id: c.id, cat: c.cat, qty: n });
    picked = null; q = ''; qty = null; msg = '';
    store.edited();
  }
</script>

<svelte:document onmousedown={(e) => { if (!(e.target as Element).closest('.pick')) open = false; }} />

<div class="holdbar">
  <h2><span>{L('持仓', 'Holdings')}</span> <span class="sub">{rows.length ? L(`${rows.length} 种 · 按总值排序`, `${rows.length} items · sorted by value`) : ''}</span></h2>
  <div class="savebox"><span class="savestate {store.saveState.kind}">{saveText}</span><button class="pri" onclick={() => store.flush()}>{L('保存', 'Save')}</button></div>
</div>
<div class="panel tbl scroll">
  <table class="stack">
    <thead><tr><th>{L('物品', 'Item')}</th><th>{L('数量', 'Qty')}</th><th>{L('单价', 'Price')}</th><th>{L('总值', 'Value')}</th><th>{L('占比', 'Share')}</th><th>{L('好不好卖', 'Liquidity')}</th><th></th></tr></thead>
    <tbody onfocusin={() => (frozen = store.rows.map((r) => r.h.id))} onfocusout={() => (frozen = null)}>
      {#each rows as { h, p, v, l } (h.id)}
        <tr>
          <td><div class="item"><Icon src={p?.img} /><div><b>{store.name(h.id)}</b><small>{store.sub(h.id, h.cat || p?.cat)}</small></div></div></td>
          <td data-l={L('数量', 'Qty')}><input type="number" min="0" step="any" value={h.qty} aria-label={L('数量', 'Quantity')} oninput={(e) => setQty(h.id, e.currentTarget.value)} onchange={(e) => setQty(h.id, e.currentTarget.value, true)} /></td>
          <td data-l={L('单价', 'Price')}>{#if p}{fp(p.div)}{:else}<span class="sub">{L('暂无价格', 'No price')}</span>{/if}</td>
          <td data-l={L('总值', 'Value')} class="val">{f(v, 2)}</td>
          <td data-l={L('占比', 'Share')}>{#if v != null && tot}<div class="share"><i style="width:{Math.max(3, (v / tot) * 70)}px"></i>{f((v / tot) * 100, 0)}%</div>{:else}—{/if}</td>
          <td data-l={L('好不好卖', 'Liquidity')} class="liq"><b class={l.k}>{l.t}</b><small>{l.s}</small></td>
          <td><button class="x" aria-label="{L('删除', 'Delete')} {store.name(h.id)}" onclick={() => remove(h.id)}>{L('删除', 'Delete')}</button></td>
        </tr>
      {:else}
        <tr><td colspan="7" class="empty">{L('还没有持仓。在下面搜索物品、填数量，点"添加"。', 'No holdings yet. Search for an item below, enter a quantity and click Add.')}</td></tr>
      {/each}
    </tbody>
  </table>
</div>

<form class="add" onsubmit={add}>
  <div class="pick">
    <input
      bind:value={q}
      placeholder={L('搜索物品添加：chaos、omen、混沌…', 'Search items to add: chaos, omen, divine…')}
      autocomplete="off" role="combobox" aria-expanded={open} aria-controls="sugg" aria-autocomplete="list"
      aria-label={L('搜索物品', 'Search items')}
      oninput={() => { picked = null; open = !!q.trim(); sel = 0; }}
      onfocus={() => { if (q.trim() && !picked) open = true; }}
      onkeydown={onKey}
    />
    {#if open && q.trim()}
      <ul class="sugg" id="sugg" role="listbox">
        {#each matches as c, i (c.id)}
          <li class="opt" role="option" aria-selected={i === sel} onmousedown={(e) => { e.preventDefault(); choose(c); }}>
            <Icon src={c.img} />
            <span class="nm">{ZH[c.id] && ui.lang !== 'en' ? ZH[c.id] + ' · ' : ''}{c.name}<small>{catName(c.cat)}</small></span>
            <span class="pr">{fp(c.div)}</span>
          </li>
        {:else}
          <li class="sub">{L('没有匹配的物品', 'No matching items')}{store.all.length ? '' : L('（市场数据还没下载好，稍等再试）', ' (market data is still downloading, try again shortly)')}</li>
        {/each}
      </ul>
    {/if}
  </div>
  <input bind:this={qtyEl} bind:value={qty} type="number" min="0" step="any" placeholder={L('数量', 'Qty')} aria-label={L('数量', 'Quantity')} />
  <button type="submit" class="pri">{L('添加', 'Add')}</button>
</form>
<div class="saved">{msg}</div>
<p class="sub note">{L(
  '"好不好卖"看的是这样东西你手里的总值，占它在交易所最近 24 小时成交额的多少：不到 1% 算好卖，1%–10% 要分几次卖，超过 10% 一下子很难出完。',
  'Liquidity compares what you hold of an item with how much of it traded on the exchange in the last 24 hours: under 1% is easy to sell, 1%–10% means selling in a few batches, over 10% is hard to sell all at once.')}</p>
