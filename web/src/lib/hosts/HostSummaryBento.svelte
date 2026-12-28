<script lang="ts">
  import type { HostView, StreamView } from '../types';
  import BentoStatTile from '../ui/BentoStatTile.svelte';

  type HostTab = 'all' | 'proxy' | 'load_balance' | 'redirect' | 'not_found' | 'streams';

  interface Props {
    serving: HostView[];
    servingStreams: StreamView[];
    draftCount: number;
    streamDraftCount: number;
    dirty: boolean;
    tab: HostTab;
    onSelectTab: (next: HostTab) => void;
  }

  let { serving, servingStreams, draftCount, streamDraftCount, dirty, tab, onSelectTab }: Props =
    $props();

  const proxyCount = $derived(serving.filter((h) => h.host_type === 'proxy').length);
  const lbCount = $derived(serving.filter((h) => Boolean(h.load_balance)).length);
  const redirectGroupCount = $derived(
    serving.filter((h) => h.host_type === 'redirect' || h.host_type === 'not_found').length,
  );
  const redirectOnlyCount = $derived(serving.filter((h) => h.host_type === 'redirect').length);
</script>

<div class="gx-bento">
  <BentoStatTile
    label="Proxy & LB aktif"
    value={proxyCount}
    meta="{lbCount} load balance"
    icon="hosts"
    active={tab === 'proxy' || tab === 'load_balance'}
    onclick={() => onSelectTab(tab === 'proxy' ? 'all' : 'proxy')}
  />
  <BentoStatTile
    label="Redirect & 404"
    value={redirectGroupCount}
    meta="{redirectOnlyCount} redirect"
    icon="arrow-right"
    active={tab === 'redirect' || tab === 'not_found'}
    onclick={() => onSelectTab(tab === 'redirect' ? 'all' : 'redirect')}
  />
  <BentoStatTile
    label="Streams L4"
    value={servingStreams.length}
    meta="{streamDraftCount} di draf"
    icon="global"
    active={tab === 'streams'}
    onclick={() => onSelectTab(tab === 'streams' ? 'all' : 'streams')}
  />
  <BentoStatTile
    label="Status draf"
    value={dirty ? 'Berubah' : 'Sinkron'}
    meta={dirty ? 'Simpan & tinjau diff' : `${draftCount} host di draf`}
    icon="layer"
    tone={dirty ? 'warning' : 'success'}
  />
</div>
