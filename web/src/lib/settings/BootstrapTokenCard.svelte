<script lang="ts">
  import { Button } from '@ui-sdk/svelte/button';
  import { toast } from '@ui-sdk/svelte/toast';
  import * as api from '../api';
  import { t } from '../i18n/index.svelte';
  import Icons from '../ui/Icons.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';

  interface Props {
    canEdit: boolean;
    configured: boolean;
  }

  let { canEdit, configured }: Props = $props();

  let generated = $state('');
  let busy = $state(false);

  async function createToken() {
    if (!canEdit) return;
    busy = true;
    try {
      const res = await api.generateBootstrapToken();
      generated = res.token;
      toast.success(t('bootstrap.createdToast'));
    } catch (err) {
      toast.error(err instanceof Error ? err.message : t('bootstrap.createError'));
    } finally {
      busy = false;
    }
  }

  async function copyToken() {
    if (!generated) return;
    try {
      await navigator.clipboard.writeText(generated);
      toast.success(t('bootstrap.copiedToast'));
    } catch {
      toast.error(t('bootstrap.copyError'));
    }
  }
</script>

<section class="gx-bento-tile space-y-4">
  <div class="flex flex-wrap items-center justify-between gap-2 border-b border-hairline pb-3">
    <div class="flex items-center gap-2.5">
      <span class="gx-bento-icon-box">
        <Icons name="key" size={14} />
      </span>
      <h2 class="text-[15px] font-medium text-text">{t('bootstrap.title')}</h2>
    </div>
    <StatusBadge
      tone={configured ? 'success' : 'neutral'}
      label={configured ? t('bootstrap.envActive') : t('bootstrap.loopbackOnly')}
    />
  </div>

  <p class="text-xs leading-relaxed text-text-muted">{t('bootstrap.desc')}</p>

  {#if generated}
    <div class="flex flex-wrap items-center gap-2 rounded-control border border-hairline bg-surface-inset p-3">
      <code class="min-w-0 flex-1 break-all font-mono text-xs text-text">{generated}</code>
      <Button type="button" onclick={copyToken} class="gx-btn-outline shrink-0">
        {t('bootstrap.copy')}
      </Button>
    </div>
  {/if}

  <div class="flex flex-wrap items-center justify-between gap-3">
    <code class="font-mono text-xs text-text-subtle">gravoxy-server --generate-bootstrap-token</code>
    <Button type="button" onclick={createToken} disabled={!canEdit || busy} class="gx-btn-outline">
      {busy ? t('bootstrap.generating') : t('bootstrap.generate')}
    </Button>
  </div>
</section>
