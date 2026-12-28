<script lang="ts">
  interface Props {
    size?: number;
    variant?: 'tile' | 'mark' | 'mono';
    class?: string;
  }

  let { size = 28, variant = 'tile', class: className = '' }: Props = $props();

  // Exact Gravity Gate (Parallel Cut) geometry synced with web/public/brand/
  const SMALL_RING =
    'M 197.88,60.12 A 96.00,96.00 0 1 0 217.27,168.00 L 163.23,168.00 A 52.00,52.00 0 1 1 166.77,91.23 Z';
  const SMALL_BAR = 'M 144.00,108.00 L 226.00,108.00 L 226.00,144.00 L 108.00,144.00 Z';

  const MARK_RING =
    'M 196.47,61.53 A 94.00,94.00 0 1 0 215.98,166.00 L 168.37,166.00 A 54.00,54.00 0 1 1 168.18,89.82 Z';
  const MARK_BAR = 'M 142.00,110.00 L 224.00,110.00 L 224.00,146.00 L 106.00,146.00 Z';
</script>

{#if variant === 'tile'}
  <svg
    width={size}
    height={size}
    viewBox="0 0 256 256"
    fill="none"
    aria-hidden="true"
    class="shrink-0 {className}"
  >
    <rect width="256" height="256" rx="56" fill="#0c0d10" />
    <g transform="translate(24,25.6) scale(0.8)">
      <path d={SMALL_RING} fill="#eef0f4" />
      <path d={SMALL_BAR} fill="#2dd4bf" />
    </g>
  </svg>
{:else if variant === 'mark'}
  <svg
    width={size}
    height={size}
    viewBox="0 0 256 256"
    fill="none"
    aria-hidden="true"
    class="shrink-0 {className}"
  >
    <path d={MARK_RING} fill="currentColor" />
    <path d={MARK_BAR} class="fill-accent" />
  </svg>
{:else}
  <svg
    width={size}
    height={size}
    viewBox="0 0 256 256"
    fill="none"
    aria-hidden="true"
    class="shrink-0 {className}"
  >
    <path d={MARK_RING} fill="currentColor" />
    <path d={MARK_BAR} fill="currentColor" />
  </svg>
{/if}
