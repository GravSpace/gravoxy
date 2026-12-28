<script lang="ts">
  import { Field, FieldDescription, FieldLabel } from '@ui-sdk/svelte/field';
  import { t } from '../i18n/index.svelte';
  import InlineError from '../ui/InlineError.svelte';
  import HostCustomConfigRef from './HostCustomConfigRef.svelte';

  interface Props {
    customConfig: string;
    error?: string;
  }

  let { customConfig = $bindable(), error }: Props = $props();

  const byteCount = $derived(new TextEncoder().encode(customConfig).length);
  const overLimit = $derived(byteCount > 8192);

  const presets = $derived([
    {
      label: t('custom.preset.headers'),
      snippet: 'server_tokens off;\nadd_header Referrer-Policy "strict-origin-when-cross-origin" always;\nproxy_hide_header X-Powered-By;',
    },
    {
      label: t('custom.preset.rateLimit'),
      snippet: 'rate_limit 60/m;',
    },
    {
      label: t('custom.preset.timeout'),
      snippet: 'client_body_timeout 20s;\nproxy_connect_timeout 15s;\nproxy_read_timeout 60s;\nproxy_send_timeout 60s;',
    },
    {
      label: t('custom.preset.location'),
      snippet: 'location /api {\n    rewrite /api /v2;\n    proxy_read_timeout 90s;\n}',
    },
    {
      label: t('custom.preset.spa'),
      snippet: 'try_files $uri $uri/ /index.html;',
    },
    {
      label: t('custom.preset.methods'),
      snippet: 'allow_methods GET HEAD OPTIONS;',
    },
    {
      label: t('custom.preset.allowDeny'),
      snippet: 'allow 10.0.0.0/8;\ndeny all;',
    },
  ]);

  function insertSnippet(snippet: string) {
    const trimmed = customConfig.trimEnd();
    customConfig = trimmed ? `${trimmed}\n\n${snippet}\n` : `${snippet}\n`;
  }
</script>

<div class="space-y-4">
  <Field name="custom_config" invalid={error || overLimit ? true : undefined}>
    <div class="flex flex-wrap items-center justify-between gap-2">
      <FieldLabel for="host-custom-config" class="block text-sm font-medium">
        {t('custom.label')}
      </FieldLabel>
      <span class="gx-chip-mono py-0.5 tabular-nums {overLimit ? 'border-status-danger text-status-danger' : 'text-text-muted'}">
        {byteCount} / 8192 B
      </span>
    </div>

    <div class="mt-2 flex flex-wrap gap-1.5" aria-label={t('custom.presetsAria')}>
      {#each presets as preset (preset.label)}
        <button
          type="button"
          onclick={() => insertSnippet(preset.snippet)}
          class="cursor-pointer rounded-[7px] border border-hairline bg-surface-inset px-2.5 py-1 text-xs font-medium text-text-muted transition-colors hover:border-border hover:text-text"
        >
          + {preset.label}
        </button>
      {/each}
    </div>

    <textarea
      id="host-custom-config"
      bind:value={customConfig}
      rows="10"
      spellcheck={false}
      autocomplete="off"
      placeholder={t('custom.placeholder')}
      class="gx-input mt-2 min-h-[14rem] resize-y font-mono text-xs leading-relaxed"
    ></textarea>

    <FieldDescription class="mt-2 text-xs leading-relaxed text-text-muted">
      {t('custom.description')}
    </FieldDescription>

    <InlineError messages={error ? [error] : []} />
  </Field>

  <HostCustomConfigRef onInsert={insertSnippet} />
</div>
