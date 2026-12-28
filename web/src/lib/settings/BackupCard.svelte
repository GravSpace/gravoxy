<script lang="ts">
  import { toast } from '@ui-sdk/svelte/toast';
  import * as api from '../api';
  import { RequestError } from '../api';
  import { t } from '../i18n/index.svelte';
  import type { BackupBundle } from '../types';

  interface Props {
    canEdit: boolean;
    onRestored?: () => void;
  }

  let { canEdit, onRestored }: Props = $props();
  let busy = $state(false);
  let fileInput = $state<HTMLInputElement | null>(null);

  async function handleExport() {
    busy = true;
    try {
      const bundle = await api.exportBackup();
      const blob = new Blob([JSON.stringify(bundle, null, 2)], { type: 'application/json' });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `gravoxy-backup-${new Date().toISOString().slice(0, 10)}.json`;
      a.click();
      URL.revokeObjectURL(url);
      toast.success(t('backup.exportedToast'), { description: t('backup.exportedDesc') });
    } catch (err) {
      toast.error(err instanceof RequestError ? err.message : t('backup.exportError'));
    } finally {
      busy = false;
    }
  }

  async function handleFileChange(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    busy = true;
    try {
      const parsed = JSON.parse(await file.text()) as BackupBundle;
      const res = await api.importBackup(parsed);
      toast.success(t('backup.importedToast'), {
        description: res.draft_revision
          ? t('backup.importedDraftDesc', { id: res.draft_revision.slice(0, 10) })
          : t('backup.importedSettingsDesc'),
      });
      onRestored?.();
    } catch (err) {
      toast.error(err instanceof RequestError ? err.message : t('backup.importError'));
    } finally {
      input.value = '';
      busy = false;
    }
  }
</script>

<section class="gx-bento-tile space-y-4">
  <div class="border-b border-hairline pb-3">
    <h2 class="text-[15px] font-medium text-text">{t('backup.title')}</h2>
    <p class="mt-0.5 text-xs text-text-muted">{t('backup.subtitle')}</p>
  </div>

  <div class="grid gap-2.5 sm:grid-cols-2">
    <button type="button" disabled={!canEdit || busy} onclick={handleExport} class="gx-btn-outline justify-center">
      {t('backup.exportBtn')}
    </button>
    <input bind:this={fileInput} type="file" accept="application/json,.json" class="hidden" onchange={handleFileChange} />
    <button type="button" disabled={!canEdit || busy} onclick={() => fileInput?.click()} class="gx-btn-outline justify-center">
      {t('backup.importBtn')}
    </button>
  </div>
</section>
