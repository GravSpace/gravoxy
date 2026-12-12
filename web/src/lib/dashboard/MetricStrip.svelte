<script lang="ts">
  import type { DashboardSummary, Screen } from '../types';
  import Icons from '../ui/Icons.svelte';

  interface Props {
    counts: DashboardSummary['counts'];
    onNavigate: (screen: Screen) => void;
  }

  let { counts, onNavigate }: Props = $props();

  const metrics = $derived([
    {
      label: 'Proxy & LB',
      value: counts.proxy + counts.load_balance,
      meta: `${counts.proxy} proxy · ${counts.load_balance} LB`,
      icon: 'hosts' as const,
      target: 'hosts' as Screen,
      accent: false,
    },
    {
      label: 'Redirect & 404',
      value: counts.redirect + counts.not_found,
      meta: `${counts.redirect} redirect · ${counts.not_found} 404`,
      icon: 'arrow-right' as const,
      target: 'hosts' as Screen,
      accent: false,
    },
    {
      label: 'Streams L4',
      value: counts.streams,
      meta: `${counts.access_lists} access list`,
      icon: 'global' as const,
      target: 'hosts' as Screen,
      accent: false,
    },
    {
      label: 'Sertifikat TLS',
      value: counts.certificates,
      meta: 'Aktif & siap SNI',
      icon: 'shield' as const,
      target: 'certificates' as Screen,
      accent: true,
    },
  ]);
</script>

<div class="gx-card grid grid-cols-2 divide-y divide-hairline overflow-hidden sm:grid-cols-4 sm:divide-x sm:divide-y-0">
  {#each metrics as item (item.label)}
    <button
      type="button"
      onclick={() => onNavigate(item.target)}
      class="flex min-h-28 cursor-pointer flex-col justify-between p-5 text-left transition-colors hover:bg-surface-inset"
    >
      <span class="flex items-center justify-between gap-2 text-xs font-medium text-text-muted">
        <span>{item.label}</span>
        <Icons name={item.icon} size={15} class={item.accent ? 'text-accent' : 'text-text-muted'} />
      </span>
      <div class="mt-4">
        <span class="block text-3xl font-medium leading-none tabular-nums tracking-tight {item.accent ? 'text-accent' : 'text-text'}">
          {item.value}
        </span>
        <span class="mt-2 block text-xs tabular-nums text-text-muted">{item.meta}</span>
      </div>
    </button>
  {/each}
</div>
