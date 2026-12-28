<script lang="ts">
  import {
    Toast,
    ToastClose,
    ToastDescription,
    ToastRegion,
    ToastTitle,
  } from '@ui-sdk/svelte/toast';
  import { t } from '../i18n/index.svelte';
  import Icons from './Icons.svelte';
</script>

<ToastRegion side="bottom" align="end" aria-label={t('common.notificationsLabel')}>
  <Toast>
    <span class="gx-toast-icon" aria-hidden="true">
      <Icons name="check" size={16} class="gx-toast-icon-success" />
      <Icons name="close" size={16} class="gx-toast-icon-error" />
      <Icons name="warning" size={16} class="gx-toast-icon-warning" />
      <Icons name="info-circle" size={16} class="gx-toast-icon-info" />
      <Icons name="refresh" size={15} class="gx-toast-icon-loading" />
    </span>
    <div class="min-w-0 flex-1">
      <ToastTitle />
      <ToastDescription />
    </div>
    <ToastClose
      aria-label={t('common.closeNotification')}
      class="-mr-1 -mt-1 inline-flex size-8 shrink-0 cursor-pointer items-center justify-center rounded-control text-text-muted transition-colors hover:bg-surface-inset hover:text-text"
    >
      <Icons name="x" size={14} />
    </ToastClose>
  </Toast>
</ToastRegion>
