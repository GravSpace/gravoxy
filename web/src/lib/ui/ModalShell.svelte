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
      <div class="flex min-w-0 items-start gap-3">
        {#if icon}
          <span class="mt-0.5 inline-flex size-9 shrink-0 items-center justify-center rounded-[8px] border border-hairline bg-surface-inset text-text-muted">
            <Icons name={icon} size={16} />
          </span>
        {/if}
        <div class="min-w-0">
          <DialogTitle class="text-base font-medium tracking-tight text-text">{title}</DialogTitle>
          {#if description}
            <DialogDescription class="mt-0.5 text-xs leading-relaxed text-text-muted">
              {description}
            </DialogDescription>
          {/if}
        </div>
      </div>
      <DialogClose
        aria-label="Tutup dialog"
        class="-mr-2 -mt-1.5 inline-flex min-h-11 min-w-11 shrink-0 cursor-pointer items-center justify-center rounded-[8px] text-text-muted transition-colors hover:bg-surface-inset hover:text-text"
      >
        <Icons name="x" size={17} />
      </DialogClose>
    </div>

    <div class="gx-dialog-body">
      {@render children()}
    </div>
  </DialogContent>
</Dialog>
