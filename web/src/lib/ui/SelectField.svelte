<script lang="ts">
  import {
    Select,
    SelectContent,
    SelectItem,
    SelectItemIndicator,
    SelectTrigger,
    SelectValue,
  } from '@ui-sdk/svelte/select';
  import { t } from '../i18n/index.svelte';
  import Icons from './Icons.svelte';

  export interface SelectOption {
    value: string;
    label: string;
    description?: string;
    disabled?: boolean;
  }

  interface Props {
    id?: string;
    ariaLabel?: string;
    value: string;
    options: readonly SelectOption[];
    placeholder?: string;
    disabled?: boolean;
    align?: 'start' | 'center' | 'end';
    class?: string;
    onChange?: (next: string) => void;
  }

  const EMPTY_SENTINEL = '__gx_empty__';

  let {
    id,
    ariaLabel,
    value = $bindable(),
    options,
    placeholder,
    disabled = false,
    align = 'start',
    class: className = 'w-full',
    onChange,
  }: Props = $props();

  const normalized = $derived(
    options.map((opt) => ({
      ...opt,
      internal: opt.value === '' ? EMPTY_SENTINEL : opt.value,
    })),
  );

  const itemsData = $derived(
    normalized.map((opt) => ({
      value: opt.internal,
      label: opt.label,
      disabled: opt.disabled,
    })),
  );

  const currentInternal = $derived(
    value === '' && normalized.some((o) => o.value === '')
      ? EMPTY_SENTINEL
      : value || null,
  );
</script>

<Select
  items={itemsData}
  value={currentInternal}
  {disabled}
  placeholder={placeholder ?? t('common.selectPlaceholder')}
  onValueChange={(next) => {
    const raw = typeof next === 'string' ? next : '';
    const mapped = raw === EMPTY_SENTINEL ? '' : raw;
    if (mapped !== value) {
      value = mapped;
      onChange?.(mapped);
    }
  }}
>
  <SelectTrigger
    {id}
    aria-label={ariaLabel}
    class="gx-select-trigger {className}"
  >
    <SelectValue class="min-w-0 flex-1 truncate text-left" />
    <Icons name="chevron-down" size={15} class="gx-select-chevron shrink-0 text-text-muted" />
  </SelectTrigger>

  <SelectContent sideOffset={6} collisionPadding={16} {align} class="gx-select-content">
    {#each normalized as opt (opt.internal)}
      <SelectItem value={opt.internal} label={opt.label} disabled={opt.disabled}>
        <div class="min-w-0 flex-1">
          <div class="truncate">{opt.label}</div>
          {#if opt.description}
            <div class="mt-0.5 text-xs leading-snug text-text-muted">{opt.description}</div>
          {/if}
        </div>
        <SelectItemIndicator>
          <Icons name="check" size={15} />
        </SelectItemIndicator>
      </SelectItem>
    {/each}
  </SelectContent>
</Select>
