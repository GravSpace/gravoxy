<script lang="ts">
  import { Button } from '@ui-sdk/svelte/button';
  import { Field, FieldDescription, FieldLabel } from '@ui-sdk/svelte/field';
  import { Input } from '@ui-sdk/svelte/input';
  import { PasswordInput, PasswordInputControl, PasswordInputToggle } from '@ui-sdk/svelte/password-input';
  import * as api from './api';
  import { RequestError } from './api';
  import AuthShowcase from './auth/AuthShowcase.svelte';
  import AuthTopBar from './auth/AuthTopBar.svelte';
  import type { SessionBody, StatusBody, ThemePreference } from './types';
  import Icons from './ui/Icons.svelte';
  import InlineError from './ui/InlineError.svelte';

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
  let busy = $state(false);
  let formError = $state<string | null>(null);
  let correlation = $state<string | null>(null);
  let fieldErrors = $state<{ email?: string; password?: string; confirm?: string }>({});

  $effect(() => {
    if (status?.bootstrap_required) {
      mode = 'setup';
    }
  });

  const adminUnavailable = $derived(status !== null && !status.database.reachable);
  const passwordStrong = $derived(password.length >= 12);

  async function submitLogin(event: SubmitEvent) {
    event.preventDefault();
    formError = null;
    correlation = null;
    fieldErrors = {};

    const cleanEmail = email.trim().toLowerCase();
    if (!cleanEmail || !cleanEmail.includes('@')) {
      fieldErrors = { email: 'Masukkan alamat email yang valid.' };
      return;
    }
    if (!password) {
      fieldErrors = { password: 'Kata sandi wajib diisi.' };
      return;
    }

    busy = true;
    try {
      const session = await api.login(cleanEmail, password);
      onSignedIn(session);
    } catch (error) {
      if (error instanceof RequestError) {
        formError = error.message;
        correlation = error.correlation || null;
      } else {
        formError = 'Terjadi kesalahan yang tidak terduga.';
      }
    } finally {
      busy = false;
    }
  }

  async function submitSetup(event: SubmitEvent) {
    event.preventDefault();
    formError = null;
    correlation = null;
    fieldErrors = {};

    const cleanEmail = email.trim().toLowerCase();
    if (!cleanEmail || !cleanEmail.includes('@')) {
      fieldErrors = { email: 'Masukkan alamat email administrator yang valid.' };
      return;
    }
    if (password.length < 12) {
      fieldErrors = { password: 'Kata sandi minimal 12 karakter.' };
      return;
    }
    if (password !== confirmPassword) {
      fieldErrors = { confirm: 'Kedua kata sandi tidak sama.' };
      return;
    }

    busy = true;
    try {
      await api.bootstrap(cleanEmail, displayName.trim() || (cleanEmail.split('@')[0] ?? 'Admin'), password);
      const session = await api.login(cleanEmail, password);
      onSignedIn(session);
    } catch (error) {
      if (error instanceof RequestError) {
        formError = error.message;
        correlation = error.correlation || null;
        if (error.code === 'conflict') mode = 'login';
      } else {
        formError = 'Terjadi kesalahan yang tidak terduga.';
      }
    } finally {
      busy = false;
    }
  }
</script>

<div class="flex min-h-dvh bg-surface text-text">
  <AuthShowcase />

  <main class="flex flex-1 flex-col justify-between px-4 py-6 sm:px-8 lg:px-12">
    <AuthTopBar {theme} {onThemeChange} />

    <div class="mx-auto my-auto w-full max-w-[27rem] py-6">
      <div class="mb-4 inline-flex items-center gap-2 rounded-control border border-hairline bg-surface-raised px-3 py-1 text-xs font-medium text-text-muted">
        <Icons name={mode === 'setup' ? 'user' : 'lock'} size={14} />
        <span>{mode === 'setup' ? 'Registrasi Administrator Pertama' : 'Akses Panel Kontrol'}</span>
      </div>

      <div class="gx-card gx-enter p-6 sm:p-7">
        <h1 class="text-2xl font-semibold tracking-tight">
          {mode === 'setup' ? 'Siapkan administrator' : 'Masuk ke Gravoxy'}
        </h1>
        <p class="mt-1.5 text-sm leading-relaxed text-text-muted">
          {#if mode === 'setup'}
            Belum ada administrator. Daftarkan akun pengelola pertama dari mesin tempat Gravoxy berjalan.
          {:else}
            Masuk menggunakan email dan kata sandi untuk mengelola host, akses, dan sertifikat TLS.
          {/if}
        </p>

        {#if adminUnavailable}
          <div role="alert" class="mt-4 rounded-control border border-status-danger bg-surface p-4 text-sm">
            <p class="font-medium text-status-danger">Koneksi database bermasalah.</p>
            <p class="mt-1 text-text-muted">
              Sesi admin tidak dapat diverifikasi saat database tidak terjangkau. Proxy publik tetap
              berjalan bila snapshot terakhir tersedia.
            </p>
            <Button
              type="button"
              onclick={onRetryStatus}
              class="mt-3 inline-flex min-h-11 items-center gap-2 rounded-control border border-border bg-surface-raised px-3 py-2 text-sm font-medium text-text"
            >
              <Icons name="refresh" size={16} />
              <span>Periksa status lagi</span>
            </Button>
          </div>
        {/if}

        <form class="mt-5 flex flex-col gap-4" onsubmit={mode === 'setup' ? submitSetup : submitLogin} novalidate>
          <InlineError messages={formError ? [formError] : []} id="auth-error" />

          <Field name="email" invalid={fieldErrors.email ? true : undefined}>
            <FieldLabel for={mode === 'setup' ? 'setup-email' : 'login-email'} class="block text-sm font-medium">
              Email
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
                class="min-h-11 w-full rounded-control border border-border bg-surface pl-10 pr-3 py-2 text-base text-text"
              />
            </div>
            <InlineError messages={fieldErrors.email ? [fieldErrors.email] : []} />
          </Field>

          {#if mode === 'setup'}
            <Field name="displayName">
              <FieldLabel for="setup-name" class="block text-sm font-medium">Nama tampilan</FieldLabel>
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
                  placeholder="Operator Utama"
                  class="min-h-11 w-full rounded-control border border-border bg-surface pl-10 pr-3 py-2 text-base text-text"
                />
              </div>
            </Field>
          {/if}

          <Field name="password" invalid={fieldErrors.password ? true : undefined}>
            <FieldLabel for={mode === 'setup' ? 'setup-password' : 'login-password'} class="block text-sm font-medium">
              Kata sandi
            </FieldLabel>
            <PasswordInput
              bind:value={password}
              autoComplete={mode === 'setup' ? 'new-password' : 'current-password'}
              class="mt-1.5 flex items-center gap-2"
            >
              <div class="relative flex-1">
                <span class="pointer-events-none absolute left-3.5 top-1/2 -translate-y-1/2 text-text-muted">
                  <Icons name="key" size={16} />
                </span>
                <PasswordInputControl
                  id={mode === 'setup' ? 'setup-password' : 'login-password'}
                  name="password"
                  required
                  enterkeyhint={mode === 'setup' ? 'next' : 'done'}
                  class="min-h-11 w-full rounded-control border border-border bg-surface pl-10 pr-3 py-2 text-base text-text"
                />
              </div>
              <PasswordInputToggle
                aria-label="Tampilkan atau sembunyikan kata sandi"
                class="inline-flex min-h-11 min-w-11 items-center justify-center rounded-control border border-border bg-surface px-2.5 text-text hover:bg-surface-raised"
              >
                {#snippet children(state)}
                  <Icons name={state.visible ? 'eye-off' : 'eye'} size={16} />
                {/snippet}
              </PasswordInputToggle>
            </PasswordInput>
            {#if mode === 'setup'}
              <FieldDescription class="mt-1.5 flex items-center gap-1.5 text-xs {passwordStrong ? 'text-status-success' : 'text-text-muted'}">
                <Icons name="check" size={14} />
                <span>Minimal 12 karakter.</span>
              </FieldDescription>
            {/if}
            <InlineError messages={fieldErrors.password ? [fieldErrors.password] : []} />
          </Field>

          {#if mode === 'setup'}
            <Field name="confirm" invalid={fieldErrors.confirm ? true : undefined}>
              <FieldLabel for="setup-confirm" class="block text-sm font-medium">Ulangi kata sandi</FieldLabel>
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
                  class="min-h-11 w-full rounded-control border border-border bg-surface pl-10 pr-3 py-2 text-base text-text"
                />
              </div>
              <InlineError messages={fieldErrors.confirm ? [fieldErrors.confirm] : []} />
            </Field>
          {/if}

          <Button
            type="submit"
            disabled={busy || adminUnavailable}
            class="mt-1 inline-flex min-h-11 w-full items-center justify-center gap-2 rounded-control bg-accent px-4 py-2 text-sm font-semibold text-accent-text disabled:opacity-50"
          >
            <span>
              {busy
                ? mode === 'setup'
                  ? 'Menyiapkan akun…'
                  : 'Memeriksa sesi…'
                : mode === 'setup'
                  ? 'Buat administrator'
                  : 'Masuk'}
            </span>
            <Icons name="arrow-right" size={16} />
          </Button>

          {#if correlation}
            <p class="text-xs text-text-muted">
              ID korelasi: <span class="font-mono">{correlation}</span>
            </p>
          {/if}
        </form>
      </div>

      <p class="mt-4 text-center text-xs text-text-muted">
        {#if mode === 'setup'}
          Registrasi publik dinonaktifkan demi keamanan. Admin dapat menambahkan operator lain melalui menu Users.
        {:else}
          Akun operator baru dikelola oleh Administrator melalui menu Users setelah masuk.
        {/if}
      </p>
    </div>

    <div class="flex flex-wrap items-center justify-between gap-2 text-xs text-text-muted">
      <span>Gravoxy {status ? `v${status.version}` : ''}</span>
      <span>
        {#if status}
          Snapshot: {status.snapshot.ready ? 'Siap' : 'Belum aktif'}
        {:else}
          Menghubungkan ke panel…
        {/if}
      </span>
    </div>
  </main>
</div>
