<script lang="ts">
  import { Button } from '@ui-sdk/svelte/button';
  import { Field, FieldDescription, FieldLabel } from '@ui-sdk/svelte/field';
  import { Input } from '@ui-sdk/svelte/input';
  import { toast } from '@ui-sdk/svelte/toast';
  import * as api from './api';
  import { RequestError } from './api';
  import AuthStatusTiles from './auth/AuthStatusTiles.svelte';
  import AuthTopBar from './auth/AuthTopBar.svelte';
  import { t } from './i18n/index.svelte';
  import type { SessionBody, StatusBody, ThemePreference } from './types';
  import Icons from './ui/Icons.svelte';
  import InlineError from './ui/InlineError.svelte';
  import PasswordField from './ui/PasswordField.svelte';
  import StatusBadge from './ui/StatusBadge.svelte';

  interface Props {
    status: StatusBody | null;
    theme: ThemePreference;
    onThemeChange: (next: ThemePreference) => void;
    onSignedIn: (session: SessionBody) => void;
    onRetryStatus: () => void;
  }

  let { status, theme, onThemeChange, onSignedIn, onRetryStatus }: Props = $props();

  let mode = $state<'login' | 'setup'>('login');
  let email = $state('');
  let displayName = $state('');
  let password = $state('');
  let confirmPassword = $state('');
  let bootstrapToken = $state('');
  let busy = $state(false);
  let fieldErrors = $state<{ email?: string; password?: string; confirm?: string }>({});

  $effect(() => {
    if (status?.bootstrap_required) mode = 'setup';
  });

  const adminUnavailable = $derived(status !== null && !status.database.reachable);
  const passwordStrong = $derived(password.length >= 12);

  function validateForm(cleanEmail: string): boolean {
    if (!cleanEmail || !cleanEmail.includes('@')) {
      fieldErrors = { email: t('auth.errEmailInvalid') };
      return false;
    }
    if (mode === 'login') {
      if (!password) {
        fieldErrors = { password: t('auth.errPasswordRequired') };
        return false;
      }
      return true;
    }
    if (password.length < 12) {
      fieldErrors = { password: t('auth.errPasswordMin') };
      return false;
    }
    if (password !== confirmPassword) {
      fieldErrors = { confirm: t('auth.errPasswordMismatch') };
      return false;
    }
    return true;
  }

  async function handleSubmit(event: SubmitEvent) {
    event.preventDefault();
    fieldErrors = {};

    const cleanEmail = email.trim().toLowerCase();
    if (!validateForm(cleanEmail)) return;

    busy = true;
    try {
      if (mode === 'setup') {
        const label = displayName.trim() || (cleanEmail.split('@')[0] ?? 'Admin');
        await api.bootstrap(cleanEmail, label, password, bootstrapToken);
      }
      const session = await api.login(cleanEmail, password);
      onSignedIn(session);
    } catch (error) {
      if (error instanceof RequestError) {
        toast.error(error.message, {
          description: error.correlation ? t('app.correlationId', { id: error.correlation }) : undefined,
        });
        if (mode === 'setup' && error.code === 'conflict') mode = 'login';
      } else {
        toast.error(t('app.unexpectedError'));
      }
    } finally {
      busy = false;
    }
  }
</script>

<main class="gx-auth-stage flex min-h-dvh items-center justify-center px-4 py-8 text-text sm:px-6 sm:py-10">
  <div class="grid w-full max-w-[42rem] grid-cols-2 gap-3 sm:grid-cols-12">
    <AuthTopBar version={status?.version ?? null} {theme} {onThemeChange} />

    <section class="gx-bento-tile gx-enter col-span-2 p-6 sm:col-span-12 sm:p-8">
      <div class="flex flex-wrap items-start justify-between gap-3">
        <div class="min-w-0">
          <h1 class="text-2xl font-medium tracking-tight text-text">
            {mode === 'setup' ? t('auth.setupTitle') : t('auth.loginTitle')}
          </h1>
          <p class="mt-1.5 max-w-[46ch] text-sm leading-relaxed text-text-muted">
            {mode === 'setup' ? t('auth.setupDesc') : t('auth.loginDesc')}
          </p>
        </div>
        <StatusBadge
          tone={mode === 'setup' ? 'warning' : 'neutral'}
          label={mode === 'setup' ? t('auth.modeBootstrap') : t('auth.modeOperator')}
        />
      </div>

      {#if adminUnavailable}
        <div role="alert" class="mt-5 rounded-control border border-status-danger bg-status-danger-bg p-4 text-sm">
          <p class="font-medium text-status-danger">{t('auth.dbErrorTitle')}</p>
          <p class="mt-1 text-text-muted">
            {t('auth.dbErrorDesc')}
          </p>
          <Button type="button" onclick={onRetryStatus} class="gx-btn-outline mt-3">
            <Icons name="refresh" size={16} />
            <span>{t('auth.recheckStatus')}</span>
          </Button>
        </div>
      {/if}

      <form class="mt-6 flex flex-col gap-4" onsubmit={handleSubmit} novalidate>
        <Field name="email" invalid={fieldErrors.email ? true : undefined}>
          <FieldLabel for={mode === 'setup' ? 'setup-email' : 'login-email'} class="block text-sm font-medium">
            {t('auth.email')}
          </FieldLabel>
          <div class="relative mt-1.5">
            <span class="pointer-events-none absolute left-3.5 top-1/2 -translate-y-1/2 text-text-muted">
              <Icons name="sms" size={16} />
            </span>
            <Input
              id={mode === 'setup' ? 'setup-email' : 'login-email'}
              name="email"
              type="email"
              autocomplete="username"
              spellcheck={false}
              enterkeyhint="next"
              required
              bind:value={email}
              placeholder="operator@example.com"
              class="gx-input pl-10"
            />
          </div>
          <InlineError messages={fieldErrors.email ? [fieldErrors.email] : []} />
        </Field>

        {#if mode === 'setup'}
          <Field name="displayName">
            <FieldLabel for="setup-name" class="block text-sm font-medium">{t('auth.displayName')}</FieldLabel>
            <div class="relative mt-1.5">
              <span class="pointer-events-none absolute left-3.5 top-1/2 -translate-y-1/2 text-text-muted">
                <Icons name="user" size={16} />
              </span>
              <Input
                id="setup-name"
                name="displayName"
                type="text"
                autocomplete="name"
                enterkeyhint="next"
                bind:value={displayName}
                placeholder={t('auth.displayNamePlaceholder')}
                class="gx-input pl-10"
              />
            </div>
          </Field>
        {/if}

        <Field name="password" invalid={fieldErrors.password ? true : undefined}>
          <FieldLabel for={mode === 'setup' ? 'setup-password' : 'login-password'} class="block text-sm font-medium">
            {t('auth.password')}
          </FieldLabel>
          <PasswordField
            id={mode === 'setup' ? 'setup-password' : 'login-password'}
            name="password"
            bind:value={password}
            autoComplete={mode === 'setup' ? 'new-password' : 'current-password'}
            required
            enterkeyhint={mode === 'setup' ? 'next' : 'done'}
            leadingIcon="key"
          />
          {#if mode === 'setup'}
            <FieldDescription class="mt-1.5 flex items-center gap-1.5 text-xs {passwordStrong ? 'text-status-success' : 'text-text-muted'}">
              <Icons name="check" size={14} />
              <span>{t('auth.passwordMinHint')}</span>
            </FieldDescription>
          {/if}
          <InlineError messages={fieldErrors.password ? [fieldErrors.password] : []} />
        </Field>

        {#if mode === 'setup'}
          <Field name="confirm" invalid={fieldErrors.confirm ? true : undefined}>
            <FieldLabel for="setup-confirm" class="block text-sm font-medium">{t('auth.confirmPassword')}</FieldLabel>
            <div class="relative mt-1.5">
              <span class="pointer-events-none absolute left-3.5 top-1/2 -translate-y-1/2 text-text-muted">
                <Icons name="key" size={16} />
              </span>
              <Input
                id="setup-confirm"
                name="confirmPassword"
                type="password"
                autocomplete="new-password"
                enterkeyhint="done"
                required
                bind:value={confirmPassword}
                class="gx-input pl-10"
              />
            </div>
            <InlineError messages={fieldErrors.confirm ? [fieldErrors.confirm] : []} />
          </Field>
        {/if}

        {#if mode === 'setup' && status?.bootstrap_token_required}
          <Field name="bootstrapToken">
            <FieldLabel for="setup-bootstrap-token" class="block text-sm font-medium">
              {t('auth.bootstrapToken')}
            </FieldLabel>
            <div class="relative mt-1.5">
              <span class="pointer-events-none absolute left-3.5 top-1/2 -translate-y-1/2 text-text-muted">
                <Icons name="key" size={16} />
              </span>
              <Input
                id="setup-bootstrap-token"
                name="bootstrapToken"
                type="password"
                autocomplete="off"
                spellcheck={false}
                required
                bind:value={bootstrapToken}
                placeholder={t('auth.bootstrapTokenPlaceholder')}
                class="gx-input pl-10 font-mono"
              />
            </div>
            <FieldDescription class="mt-1 text-xs text-text-muted">
              {t('auth.bootstrapTokenHint')}
            </FieldDescription>
          </Field>
        {/if}

        <Button type="submit" disabled={busy || adminUnavailable} class="gx-btn-primary mt-1 w-full">
          <span>
            {busy
              ? mode === 'setup'
                ? t('auth.submittingSetup')
                : t('auth.submittingLogin')
              : mode === 'setup'
                ? t('auth.submitSetup')
                : t('auth.submitLogin')}
          </span>
          <Icons name="arrow-right" size={16} />
        </Button>
      </form>
    </section>

    <AuthStatusTiles {status} {mode} />
  </div>
</main>
