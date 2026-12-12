<script lang="ts">
  import {
    Toast,
    ToastClose,
    ToastDescription,
    ToastRegion,
    ToastTitle,
  } from '@ui-sdk/svelte/toast';
  import Icons from './Icons.svelte';
</script>

<ToastRegion aria-label="Notifikasi sistem">
  <Toast>
    <div class="min-w-0 flex-1">
      <ToastTitle />
      <ToastDescription />
    </div>
    <ToastClose
      aria-label="Tutup notifikasi"
      class="-mr-1 -mt-1 inline-flex size-11 shrink-0 items-center justify-center rounded-control text-text-muted transition-colors hover:bg-surface-inset hover:text-text"
    >
      <Icons name="x" size={16} />
    </ToastClose>
  </Toast>
</ToastRegion>
