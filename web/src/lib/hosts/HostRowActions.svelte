<script lang="ts">
  import {
    Menu,
    MenuContent,
    MenuItem,
    MenuSeparator,
    MenuTrigger,
  } from '@ui-sdk/svelte/menu';
  import { t } from '../i18n/index.svelte';
  import Icons from '../ui/Icons.svelte';

  interface Props {
    targetLabel: string;
    enabled: boolean;
    disabled: boolean;
    canClone?: boolean;
    onEdit: () => void;
    onClone?: () => void;
    onToggle: () => void;
    onRemove: () => void;
  }

  let {
    targetLabel,
    enabled,
    disabled,
    canClone = false,
    onEdit,
    onClone,
    onToggle,
    onRemove,
  }: Props = $props();

  function handleAction(value: string) {
    if (value === 'clone') onClone?.();
    else if (value === 'toggle') onToggle();
    else if (value === 'remove') onRemove();
  }
</script>

<div class="inline-flex items-center justify-end gap-1">
  <button type="button" {disabled} onclick={onEdit} class="gx-btn-sm">
    {t('common.edit')}
  </button>

  <Menu onAction={handleAction}>
    <MenuTrigger
      {disabled}
      aria-label={t('hosts.actions.moreAria', { target: targetLabel })}
      class="gx-btn-icon-sm"
    >
      <Icons name="more" size={16} />
    </MenuTrigger>

    <MenuContent align="end" side="bottom" sideOffset={6} collisionPadding={12}>
      {#if canClone && onClone}
        <MenuItem value="clone">{t('hosts.draft.clone')}</MenuItem>
      {/if}
      <MenuItem value="toggle">
        {enabled ? t('hosts.draft.disable') : t('hosts.draft.enable')}
      </MenuItem>
      <MenuSeparator />
      <MenuItem value="remove" destructive class="gx-menu-danger">
        {t('common.delete')}
      </MenuItem>
    </MenuContent>
  </Menu>
</div>
