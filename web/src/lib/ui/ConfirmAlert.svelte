<script lang="ts">
  import {
    AlertDialog,
    AlertDialogBackdrop,
    AlertDialogClose,
    AlertDialogContent,
    AlertDialogDescription,
    AlertDialogTitle,
  } from '@ui-sdk/svelte/alert-dialog';
  import Icons from './Icons.svelte';

  interface Props {
    open: boolean;
    title: string;
    body: string;
    consequences?: string[];
    confirmLabel: string;
    danger?: boolean;
    onConfirm: () => void | Promise<void>;
    onCancel: () => void;
  }

  let {
    open,
    title,
    body,
    consequences = [],
    confirmLabel,
    danger = false,
    onConfirm,
    onCancel,
  }: Props = $props();
</script>

<AlertDialog
  {open}
  onOpenChange={(next, details) => {
    if (!next) {
      if (details.reason === 'close-press' && details.returnValue === 'confirm') {
        void onConfirm();
      } else {
        onCancel();
      }
    }
  }}
>
  <AlertDialogBackdrop />
  <AlertDialogContent>
    <div class="gx-dialog-body">
      <div class="flex items-start gap-3">
        <span
          class="mt-0.5 inline-flex size-9 shrink-0 items-center justify-center rounded-[10px] border border-hairline bg-surface {danger
            ? 'text-status-danger'
            : 'text-accent'}"
        >
          <Icons name={danger ? 'security-safe' : 'check'} size={18} />
        </span>
        <div class="min-w-0">
          <AlertDialogTitle class="text-base font-semibold tracking-tight text-text">
            {title}
          </AlertDialogTitle>
          <AlertDialogDescription class="mt-1 text-sm leading-relaxed text-text-muted">
            {body}
          </AlertDialogDescription>
        </div>
      </div>

      {#if consequences.length > 0}
        <ul class="gx-inset mt-4 list-disc space-y-1.5 py-3 pl-8 pr-4 text-xs leading-relaxed text-text-muted">
          {#each consequences as item (item)}
            <li>{item}</li>
          {/each}
        </ul>
      {/if}

      <div class="gx-dialog-footer">
        <AlertDialogClose value="cancel" class="gx-btn-outline">
          Batal
        </AlertDialogClose>
        <AlertDialogClose
          value="confirm"
          class={danger
            ? 'inline-flex min-h-11 items-center justify-center rounded-control bg-status-danger px-4 py-2 text-sm font-medium text-chrome-text transition-opacity hover:opacity-90'
            : 'gx-btn-primary'}
        >
          {confirmLabel}
        </AlertDialogClose>
      </div>
    </div>
  </AlertDialogContent>
</AlertDialog>
