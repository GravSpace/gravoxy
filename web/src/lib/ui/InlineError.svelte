<script lang="ts">
  interface Props {
    messages: string[];
    id?: string;
  }

  let { messages, id }: Props = $props();
</script>

{#if messages.length > 0}
  <div {id} role="alert" class="rounded-control border border-status-danger bg-surface-raised p-3 text-sm text-status-danger">
    {#if messages.length === 1}
      <p>{messages[0]}</p>
    {:else}
      <ul class="list-disc space-y-1 pl-5">
        {#each messages as msg (msg)}
          <li>{msg}</li>
        {/each}
      </ul>
    {/if}
  </div>
{/if}
