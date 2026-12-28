<script lang="ts">
  import { Button } from '@ui-sdk/svelte/button';
  import { t } from '../i18n/index.svelte';

  interface Props {
    saving: boolean;
    onDiscard: () => void;
    onSave: () => void;
  }

  let { saving, onDiscard, onSave }: Props = $props();
</script>

<div
  role="region"
  aria-label={t('settings.unsavedTitle')}
  class="sticky bottom-4 z-20 flex flex-wrap items-center justify-between gap-3 rounded-panel border border-border bg-surface-raised px-4 py-3 shadow-[var(--token-popover-shadow)]"
>
  <div class="min-w-0">
    <p class="flex items-center gap-2 text-sm font-medium text-text">
      <span class="h-2 w-2 shrink-0 rounded-full bg-status-warning" aria-hidden="true"></span>
      <span>{t('settings.unsavedTitle')}</span>
    </p>
    <p class="mt-0.5 text-xs text-text-muted">{t('settings.unsavedDesc')}</p>
  </div>

  <div class="flex shrink-0 items-center gap-2">
    <Button type="button" disabled={saving} onclick={onDiscard} class="gx-btn-outline">
      {t('settings.cancelBtn')}
    </Button>
    <Button type="button" disabled={saving} onclick={onSave} class="gx-btn-primary">
      {saving ? t('settings.savingBtn') : t('settings.saveBtn')}
    </Button>
  </div>
</div>
