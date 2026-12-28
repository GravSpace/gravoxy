<script lang="ts">
  import type { Snippet } from 'svelte';
  import {
    Dialog,
    DialogBackdrop,
    DialogClose,
    DialogContent,
    DialogDescription,
    DialogTitle,
  } from '@ui-sdk/svelte/dialog';
  import { t } from '../i18n/index.svelte';
  import type { IconName } from './iconsax-paths';
  import Icons from './Icons.svelte';

  interface Props {
    open: boolean;
    title: string;
    description?: string;
    icon?: IconName;
    onOpenChange: (open: boolean) => void;
    children: Snippet;
  }

  let {
    open = $bindable(),
    title,
    description = '',
    icon,
    onOpenChange,
    children,
  }: Props = $props();
</script>

<Dialog {open} {onOpenChange}>
  <DialogBackdrop />
  <DialogContent>
    <div class="flex shrink-0 items-start justify-between gap-4 border-b border-hairline px-6 py-4">
      <div class="min-w-0">
        <div class="flex items-center gap-2">
          {#if icon}
            <Icons name={icon} size={15} class="shrink-0 text-text-subtle" />
          {/if}
          <DialogTitle class="text-[15px] font-medium tracking-tight text-text">{title}</DialogTitle>
        </div>
        {#if description}
          <DialogDescription class="mt-1 text-xs leading-relaxed text-text-muted">
            {description}
          </DialogDescription>
        {/if}
      </div>
      <DialogClose
        aria-label={t('common.closeDialog')}
        class="-mr-1.5 -mt-1 inline-flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-control text-text-muted transition-colors hover:bg-surface-inset hover:text-text"
      >
        <Icons name="x" size={16} />
      </DialogClose>
    </div>

    <div class="gx-dialog-body">
      {@render children()}
    </div>
  </DialogContent>
</Dialog>
