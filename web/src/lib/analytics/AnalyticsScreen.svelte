<script lang="ts">
  import BentoStatTile from '../ui/BentoStatTile.svelte';
  import Icons from '../ui/Icons.svelte';
  import InlineError from '../ui/InlineError.svelte';
  import PageHeader from '../ui/PageHeader.svelte';
  import AccessEventsTable from './AccessEventsTable.svelte';
  import AnalyticsFilterBar from './AnalyticsFilterBar.svelte';
  import EventDetailDrawer from './EventDetailDrawer.svelte';
  import OutcomeBreakdownCard from './OutcomeBreakdownCard.svelte';
  import RankedBarListCard from './RankedBarListCard.svelte';
  import TrafficTimelineCard from './TrafficTimelineCard.svelte';
  import { exportAnalyticsUrl, getAnalyticsOverview, listAnalyticsEvents } from './api';
  import { formatBytes, formatDelta, formatNumber } from './format';
  import type {
    AccessEventRow,
    AnalyticsFilterState,
    AnalyticsOverview,
    AnalyticsWindow,
  } from './types';

  const WINDOWS: readonly AnalyticsWindow[] = ['1h', '24h', '7d', '30d'];
  const LIMIT = 50;

  let filter = $state<AnalyticsFilterState>({ window: '24h' });
  let searchDraft = $state('');
  let overview = $state<AnalyticsOverview | null>(null);
  let events = $state<AccessEventRow[]>([]);
  let totalEvents = $state(0);
  let offset = $state(0);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let selectedEvent = $state<AccessEventRow | null>(null);

  let targetTab = $state<'hosts' | 'paths'>('hosts');
  let originTab = $state<'referers' | 'origins' | 'countries' | 'cities' | 'asns'>('countries');
  let agentTab = $state<'agents' | 'kinds' | 'os'>('agents');

  const activeChips = $derived(
    Object.entries(filter).filter(([k, v]) => k !== 'window' && Boolean(v)) as [
      keyof AnalyticsFilterState,
      string,
    ][],
  );

  async function loadAll(nextOffset = offset) {
    loading = true;
    error = null;
    try {
      const [ov, ev] = await Promise.all([
        getAnalyticsOverview(filter),
        listAnalyticsEvents(filter, LIMIT, nextOffset),
      ]);
      overview = ov;
      events = ev.events;
      totalEvents = ev.total;
      offset = ev.offset;
      if (!ov.geo_city_loaded && (originTab === 'countries' || originTab === 'cities')) {
        originTab = 'referers';
      }
    } catch (err) {
      error = err instanceof Error ? err.message : 'Gagal memuat data analitik.';
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    void loadAll(0);
  });

  function applyFilter<K extends keyof AnalyticsFilterState>(key: K, val: AnalyticsFilterState[K]) {
    filter = { ...filter, [key]: val || undefined };
    offset = 0;
  }

  function clearAllFilters() {
    searchDraft = '';
    filter = { window: filter.window };
    offset = 0;
  }

  const originItems = $derived(
    !overview
      ? []
      : originTab === 'referers'
        ? overview.top_referers
        : originTab === 'origins'
          ? overview.top_origins
          : originTab === 'cities'
            ? overview.top_cities
            : originTab === 'asns'
              ? overview.top_asns
              : overview.top_countries,
  );

  const agentItems = $derived(
    !overview
      ? []
      : agentTab === 'kinds'
        ? overview.agent_kinds
        : agentTab === 'os'
          ? overview.top_os
          : overview.top_agents,
  );
</script>

<section class="gx-enter space-y-5">
  <PageHeader
    title="Analytics"
    subtitle="Siapa yang mengakses, domain & path teratas, asal jaringan/GeoIP, agent, IP klien, serta status trafik proxy."
  >
    {#snippet actions()}
      <div class="inline-flex rounded-control border border-hairline bg-surface-inset p-0.5">
        {#each WINDOWS as win (win)}
          <button
            type="button"
            onclick={() => applyFilter('window', win)}
            class="min-h-9 cursor-pointer rounded-[6px] px-3 font-mono text-xs font-medium transition-colors {filter.window === win
              ? 'bg-surface-raised text-text shadow-[var(--token-card-shadow)]'
              : 'text-text-muted hover:text-text'}"
          >
            {win}
          </button>
        {/each}
      </div>

      <a href={exportAnalyticsUrl(filter, 'csv')} class="gx-btn-outline" download>
        <Icons name="audit" size={15} />
        <span>CSV</span>
      </a>
      <a href={exportAnalyticsUrl(filter, 'json')} class="gx-btn-outline" download>
        <Icons name="audit" size={15} />
        <span>JSON</span>
      </a>
      <button type="button" onclick={() => loadAll(offset)} class="gx-btn-outline" aria-label="Segarkan analitik">
        <Icons name="refresh" size={15} />
      </button>
    {/snippet}
  </PageHeader>

  <InlineError messages={error ? [error] : []} />

  <AnalyticsFilterBar
    chips={activeChips}
    onRemove={(key) => applyFilter(key, undefined)}
    onClearAll={clearAllFilters}
  />

  {#if overview && overview.dropped_events > 0}
    <div role="status" class="gx-bento-tile border-status-warning bg-status-warning-bg py-3 text-xs text-status-warning">
      {formatNumber(overview.dropped_events)} event dilewati karena antrean analitik sempat penuh (data plane tetap tidak terblokir).
    </div>
  {/if}

  {#if loading && !overview}
    <p class="text-sm text-text-muted" role="status">Memuat ringkasan analitik…</p>
  {:else if overview}
    <div class="gx-bento">
      <BentoStatTile
        label="Total permintaan"
        value={formatNumber(overview.totals.requests)}
        meta={formatDelta(overview.totals.requests, overview.totals.prev_requests, overview.window)}
        icon="activity"
        tone="accent"
      />
      <BentoStatTile
        label="IP klien unik"
        value={formatNumber(overview.totals.unique_ips)}
        meta={formatDelta(overview.totals.unique_ips, overview.totals.prev_unique_ips, overview.window)}
        icon="global"
      />
      <BentoStatTile
        label="Diblokir / 401"
        value={formatNumber(overview.totals.blocked)}
        meta={formatDelta(overview.totals.blocked, overview.totals.prev_blocked, overview.window)}
        icon="shield"
        tone={overview.totals.blocked > 0 ? 'warning' : 'default'}
        onclick={() => applyFilter('status_class', '4xx')}
      />
      <BentoStatTile
        label="Latensi & Bandwidth"
        value="{overview.totals.avg_latency_ms} ms"
        meta="p95 {overview.totals.p95_latency_ms} ms · {formatBytes(overview.totals.resp_bytes)}"
        icon="layer"
      />

      <TrafficTimelineCard
        buckets={overview.timeseries}
        startTs={overview.start_ts}
        endTs={overview.end_ts}
        bucketSecs={overview.bucket_secs}
        windowLabel={overview.window}
      />

      <OutcomeBreakdownCard
        statusClasses={overview.status_classes}
        outcomes={overview.outcomes}
        onSelectStatus={(cls) => applyFilter('status_class', cls)}
        onSelectOutcome={(out) => applyFilter('outcome', out)}
      />

      <RankedBarListCard
        title={targetTab === 'hosts' ? 'Domain Terpopuler' : 'Path Terpopuler'}
        subtitle="Klik domain untuk memfilter"
        icon="hosts"
        mono
        items={targetTab === 'hosts' ? overview.top_hosts : overview.top_paths}
        tabs={[{ id: 'hosts', label: 'Domain' }, { id: 'paths', label: 'Path' }]}
        activeTab={targetTab}
        onTabChange={(id) => (targetTab = id as 'hosts' | 'paths')}
        onSelect={(item) => {
          const host = targetTab === 'hosts' ? item.label : item.label.split('/')[0];
          if (host) applyFilter('host', host);
        }}
      />

      <RankedBarListCard
        title="IP Klien Teratas"
        subtitle="Sumber alamat IP & cakupan jaringan"
        icon="global"
        mono
        items={overview.top_ips}
        onSelect={(item) => applyFilter('ip', item.label)}
      />

      <RankedBarListCard
        title="Asal Trafik & GeoIP"
        subtitle={overview.geo_city_loaded ? 'GeoLite2 City & ASN lokal aktif' : 'Referer & Origin (MMDB tidak dimuat)'}
        icon="global"
        span="4"
        items={originItems}
        tabs={[
          { id: 'countries', label: 'Negara' },
          { id: 'cities', label: 'Kota' },
          { id: 'asns', label: 'ASN' },
          { id: 'referers', label: 'Referer' },
          { id: 'origins', label: 'Origin' },
        ]}
        activeTab={originTab}
        onTabChange={(id) => (originTab = id as typeof originTab)}
        onSelect={originTab === 'countries' ? (item) => { if (item.label !== 'Unknown') applyFilter('country', item.label); } : undefined}
      />

      <RankedBarListCard
        title="Agent, Browser & OS"
        subtitle="Klasifikasi User-Agent otomatis"
        icon="monitor"
        span="4"
        items={agentItems}
        tabs={[{ id: 'agents', label: 'Agent' }, { id: 'kinds', label: 'Tipe' }, { id: 'os', label: 'OS' }]}
        activeTab={agentTab}
        onTabChange={(id) => (agentTab = id as typeof agentTab)}
        onSelect={agentTab === 'kinds' ? (item) => applyFilter('agent_kind', item.label) : undefined}
      />

      <RankedBarListCard
        title="Siapa yang Mengakses"
        subtitle="Aktor Basic Auth, anonim & upaya ditolak"
        icon="user"
        span="4"
        mono
        items={overview.top_actors}
        onSelect={(item) => applyFilter('actor', item.label)}
      />

      <AccessEventsTable
        {events}
        total={totalEvents}
        {offset}
        limit={LIMIT}
        search={searchDraft}
        {loading}
        onSearchChange={(q) => (searchDraft = q)}
        onSearchSubmit={() => applyFilter('q', searchDraft.trim() || undefined)}
        onPageChange={(next) => void loadAll(next)}
        onSelect={(ev) => (selectedEvent = ev)}
      />
    </div>
  {/if}
</section>

<EventDetailDrawer
  event={selectedEvent}
  onClose={() => (selectedEvent = null)}
  onFilterHost={(h) => applyFilter('host', h)}
  onFilterIp={(ip) => applyFilter('ip', ip)}
/>
