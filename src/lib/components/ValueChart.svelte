<script lang="ts">
  // Total-value chart (TradingView Lightweight Charts). Gaps where the app was not running are
  // left open instead of being joined by a straight line.
  import { onMount } from 'svelte';
  import {
    AreaSeries, ColorType, CrosshairMode, LineStyle, createChart,
    type IChartApi, type IPriceLine, type ISeriesApi, type Time, type UTCTimestamp,
  } from 'lightweight-charts';
  import { f, stamp } from '../fmt';
  import { locale } from '../i18n.svelte';

  let { pts, gap, up, onhover }: {
    pts: [number, number][];
    gap: number;
    up: boolean;
    onhover: (p: { t: number; v: number } | null) => void;
  } = $props();

  let el: HTMLDivElement;
  let chart: IChartApi | undefined;
  let series: ISeriesApi<'Area'> | undefined;
  let base: IPriceLine | undefined;
  let ready = $state(false);

  const local = (t: Time) => new Date((t as number) * 1000);

  onMount(() => {
    chart = createChart(el, {
      autoSize: true,
      layout: {
        background: { type: ColorType.Solid, color: 'transparent' },
        textColor: '#a3947c',
        fontFamily: 'Microsoft YaHei UI, system-ui, sans-serif',
        fontSize: 12,
        // The required TradingView credit is in the page footer instead of on the chart.
        attributionLogo: false,
      },
      grid: { vertLines: { visible: false }, horzLines: { color: 'rgba(59,49,39,.45)' } },
      rightPriceScale: { borderVisible: false, scaleMargins: { top: 0.12, bottom: 0.08 } },
      timeScale: {
        borderVisible: false,
        timeVisible: true,
        secondsVisible: false,
        tickMarkFormatter: (t: Time) => {
          const d = local(t);
          return d.getHours() === 0 && d.getMinutes() === 0
            ? `${d.getMonth() + 1}/${d.getDate()}`
            : `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;
        },
      },
      localization: {
        locale: locale(),
        timeFormatter: (t: Time) => stamp(t as number),
        priceFormatter: (v: number) => f(v, 2),
      },
      crosshair: {
        mode: CrosshairMode.Magnet,
        vertLine: { color: 'rgba(238,227,204,.35)', labelBackgroundColor: '#3b3127' },
        horzLine: { color: 'rgba(238,227,204,.2)', labelBackgroundColor: '#3b3127' },
      },
      handleScroll: false,
      handleScale: false,
    });
    series = chart.addSeries(AreaSeries, { lineWidth: 2, priceLineVisible: false, lastValueVisible: true });
    chart.subscribeCrosshairMove((param) => {
      const d = param.time && param.point && series ? (param.seriesData.get(series) as { value?: number } | undefined) : undefined;
      onhover(d?.value != null ? { t: param.time as number, v: d.value } : null);
    });
    ready = true;
    return () => chart?.remove();
  });

  $effect(() => {
    if (!ready || !chart || !series) return;
    chart.applyOptions({ localization: { locale: locale(), timeFormatter: (t: Time) => stamp(t as number), priceFormatter: (v: number) => f(v, 2) } });
    const col = up ? '#7cc49a' : '#e5533a';
    series.applyOptions({ lineColor: col, topColor: up ? 'rgba(124,196,154,.24)' : 'rgba(229,83,58,.24)', bottomColor: 'rgba(0,0,0,0)' });
    // Whitespace points (time only) break the line across gaps.
    const data: ({ time: UTCTimestamp; value: number } | { time: UTCTimestamp })[] = [];
    let prev = -Infinity;
    for (const [t, v] of pts) {
      if (t <= prev) continue;
      if (t - prev > gap && data.length) data.push({ time: (prev + 1) as UTCTimestamp });
      data.push({ time: t as UTCTimestamp, value: v });
      prev = t;
    }
    series.setData(data);
    if (base) series.removePriceLine(base);
    base = pts.length
      ? series.createPriceLine({ price: pts[0][1], color: 'rgba(163,148,124,.6)', lineStyle: LineStyle.Dashed, lineWidth: 1, axisLabelVisible: false })
      : undefined;
    chart.timeScale().fitContent();
  });
</script>

<div bind:this={el} style="position:absolute;inset:0" role="img" aria-label="chart"></div>
