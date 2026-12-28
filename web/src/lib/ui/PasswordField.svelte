<script lang="ts">
  import { PasswordInput, PasswordInputControl, PasswordInputToggle } from '@ui-sdk/svelte/password-input';
  import { t } from '../i18n/index.svelte';
  import type { IconName } from './iconsax-paths';
  import Icons from './Icons.svelte';

  interface Props {
    id: string;
    name?: string;
    value: string;
    placeholder?: string;
    autoComplete?: 'current-password' | 'new-password' | 'off';
    required?: boolean;
    enterkeyhint?: 'enter' | 'done' | 'go' | 'next' | 'previous' | 'search' | 'send';
    leadingIcon?: IconName;
    mono?: boolean;
    toggleLabel?: string;
    class?: string;
  }

  let {
    id,
    name,
    value = $bindable(),
    placeholder,
    autoComplete = 'off',
    required = false,
    enterkeyhint,
    leadingIcon,
    mono = false,
    toggleLabel,
    class: className = 'mt-1.5',
  }: Props = $props();
</script>

<PasswordInput bind:value {name} {required} {autoComplete} class="relative block {className}">
  {#if leadingIcon}
    <span class="pointer-events-none absolute left-3.5 top-1/2 z-10 -translate-y-1/2 text-text-muted">
      <Icons name={leadingIcon} size={16} />
    </span>
  {/if}
  <PasswordInputControl
    {id}
    {placeholder}
    {enterkeyhint}
    class="gx-input pr-12 {leadingIcon ? 'pl-10' : ''} {mono ? 'font-mono' : ''}"
  />
  <PasswordInputToggle
    aria-label={toggleLabel ?? t('common.togglePassword')}
    class="absolute right-0 top-1/2 inline-flex min-h-11 min-w-11 -translate-y-1/2 cursor-pointer items-center justify-center rounded-control text-text-muted transition-colors hover:text-text"
  >
    {#snippet children(state)}
      <Icons name={state.visible ? 'eye-off' : 'eye'} size={16} />
    {/snippet}
  </PasswordInputToggle>
</PasswordInput>
