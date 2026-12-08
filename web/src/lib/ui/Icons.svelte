<script lang="ts">
  import { ICONSAX_PATHS, type IconName, type IconPath } from './iconsax-paths';

  interface Props {
    name: IconName;
    size?: number;
    class?: string;
  }

  let { name, size = 16, class: className = '' }: Props = $props();

  const paths: readonly IconPath[] = $derived(ICONSAX_PATHS[name]);
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  aria-hidden="true"
  class="shrink-0 {className}"
>
  {#each paths as seg, idx (idx)}
    <path
      d={seg.d}
      stroke="currentColor"
      stroke-width={seg.sw ?? '1.5'}
      stroke-miterlimit="10"
      stroke-linecap="round"
      stroke-linejoin="round"
    />
  {/each}
</svg>
