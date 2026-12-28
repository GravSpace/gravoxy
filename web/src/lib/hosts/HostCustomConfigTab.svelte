<script lang="ts">
  import { Field, FieldDescription, FieldLabel } from '@ui-sdk/svelte/field';
  import { t } from '../i18n/index.svelte';
  import InlineError from '../ui/InlineError.svelte';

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
      snippet: 'add_header Referrer-Policy "strict-origin-when-cross-origin";\nremove_header Server;',
    },
    {
      label: t('custom.preset.rateLimit'),
      snippet: 'rate_limit 60/m;',
    },
    {
      label: t('custom.preset.timeout'),
      snippet: 'proxy_connect_timeout 15s;\nproxy_read_timeout 60s;\nproxy_send_timeout 60s;',
    },
    {
      label: t('custom.preset.location'),
      snippet: 'location /api {\n    rewrite /api /v2;\n    proxy_read_timeout 90s;\n}',
    },
    {
      label: t('custom.preset.allowDeny'),
      snippet: 'allow 10.0.0.0/8;\ndeny all;',
    },
  ]);

  const directives = $derived([
    { syntax: 'proxy_set_header Nama Nilai;', desc: t('custom.dir.proxySetHeader') },
    { syntax: 'add_header Nama Nilai;', desc: t('custom.dir.addHeader') },
    { syntax: 'remove_header Nama;', desc: t('custom.dir.removeHeader') },
    { syntax: 'client_max_body_size 16m;', desc: t('custom.dir.clientMaxBodySize') },
    { syntax: 'rate_limit 60/m;', desc: t('custom.dir.rateLimit') },
    { syntax: 'proxy_connect/read/send_timeout 60s;', desc: t('custom.dir.timeouts') },
    { syntax: 'allow / deny <IP|CIDR|all>;', desc: t('custom.dir.allowDeny') },
    { syntax: 'rewrite /lama /baru;', desc: t('custom.dir.rewrite') },
    { syntax: 'redirect 301 https://tujuan;', desc: t('custom.dir.redirect') },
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

  <details class="rounded-[10px] border border-hairline bg-surface/60 px-3.5 py-2.5 text-xs">
    <summary class="cursor-pointer select-none font-medium text-text">
      {t('custom.referenceTitle')}
    </summary>
    <div class="mt-3 grid grid-cols-1 gap-x-4 gap-y-2.5 border-t border-hairline pt-3 sm:grid-cols-2">
      {#each directives as item (item.syntax)}
        <div>
          <p class="font-mono text-text">{item.syntax}</p>
          <p class="mt-0.5 text-text-muted">{item.desc}</p>
        </div>
      {/each}
      <div class="rounded-[8px] border border-hairline bg-surface-raised p-2.5 sm:col-span-2">
        <p class="font-mono text-text">location /prefix &#123; ... &#125;</p>
        <p class="mt-1 text-text-muted">{t('custom.dir.location')}</p>
      </div>
    </div>
  </details>
</div>
