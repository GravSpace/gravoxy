<script lang="ts">
  import { Field, FieldLabel } from '@ui-sdk/svelte/field';
  import { toast } from '@ui-sdk/svelte/toast';
  import * as api from '../api';
  import { RequestError } from '../api';
  import { t } from '../i18n/index.svelte';
  import type { SessionSummary } from '../types';
  import PasswordField from '../ui/PasswordField.svelte';
  import StatusBadge from '../ui/StatusBadge.svelte';

  let currentPassword = $state('');
  let newPassword = $state('');
  let saving = $state(false);
  let sessions = $state<SessionSummary[]>([]);
  let loadingSessions = $state(true);
  let revoking = $state(false);

  async function loadSessions() {
    loadingSessions = true;
    try {
      const res = await api.listOwnSessions();
      sessions = res.sessions;
    } catch {
      sessions = [];
    } finally {
      loadingSessions = false;
    }
  }

  $effect(() => {
    void loadSessions();
  });

  async function submitPassword(event: SubmitEvent) {
    event.preventDefault();
    if (!currentPassword || newPassword.length < 12) {
      toast.error(t('acct.errPwMin'));
      return;
    }
    saving = true;
    try {
      await api.changeOwnPassword(currentPassword, newPassword);
      currentPassword = '';
      newPassword = '';
      toast.success(t('acct.pwUpdated'), { description: t('acct.pwUpdatedDesc') });
      await loadSessions();
    } catch (err) {
      toast.error(err instanceof RequestError ? err.message : t('acct.pwError'));
    } finally {
      saving = false;
    }
  }

  async function logoutOthers() {
    revoking = true;
    try {
      const res = await api.logoutOtherSessions();
      toast.success(t('acct.revokedToast', { count: res.revoked }));
      await loadSessions();
    } catch (err) {
      toast.error(err instanceof RequestError ? err.message : t('acct.revokeError'));
    } finally {
      revoking = false;
    }
  }
</script>

<section class="gx-bento-tile space-y-5">
  <div class="border-b border-hairline pb-3">
    <h2 class="text-[15px] font-medium text-text">{t('acct.title')}</h2>
    <p class="mt-0.5 text-xs text-text-muted">{t('acct.subtitle')}</p>
  </div>

  <form onsubmit={submitPassword} class="space-y-3.5">
    <div class="grid gap-3.5 sm:grid-cols-2">
      <Field>
        <FieldLabel for="acct-curr-pw" class="block text-sm font-medium text-text">{t('acct.currentPw')}</FieldLabel>
        <PasswordField id="acct-curr-pw" bind:value={currentPassword} />
      </Field>
      <Field>
        <FieldLabel for="acct-new-pw" class="block text-sm font-medium text-text">{t('acct.newPw')}</FieldLabel>
        <PasswordField id="acct-new-pw" bind:value={newPassword} />
      </Field>
    </div>
    <div class="flex justify-end">
      <button type="submit" disabled={saving} class="gx-btn-primary">
        {saving ? t('acct.saving') : t('acct.changePw')}
      </button>
    </div>
  </form>

  <div class="border-t border-hairline pt-4">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <p class="text-xs font-medium text-text-muted">{t('acct.activeSessions', { count: sessions.length })}</p>
      <button
        type="button"
        disabled={revoking || sessions.filter((s) => !s.current).length === 0}
        onclick={logoutOthers}
        class="gx-btn-outline py-1 text-xs"
      >
        {revoking ? t('acct.revoking') : t('acct.logoutOthers')}
      </button>
    </div>

    {#if loadingSessions}
      <p class="mt-2.5 text-xs text-text-muted">{t('acct.loadingSessions')}</p>
    {:else if sessions.length === 0}
      <p class="mt-2.5 text-xs text-text-muted">{t('acct.noExtraSessions')}</p>
    {:else}
      <ul class="mt-2.5 divide-y divide-hairline text-xs">
        {#each sessions as s (s.id)}
          <li class="flex items-center justify-between gap-3 py-2.5">
            <span class="truncate font-mono text-text-muted">{s.id}</span>
            <StatusBadge tone={s.current ? 'success' : 'neutral'} label={s.current ? t('acct.thisDevice') : t('acct.otherDevice')} />
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</section>
