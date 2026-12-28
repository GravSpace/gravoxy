<script lang="ts">
  import { t } from '../i18n/index.svelte';
  import Icons from '../ui/Icons.svelte';

  interface Props {
    onInsert: (snippet: string) => void;
  }

  let { onInsert }: Props = $props();
  let query = $state('');

  interface DirectiveEntry {
    syntax: string;
    snippet: string;
    desc: string;
  }

  const variables = [
    '$remote_addr',
    '$remote_port',
    '$scheme',
    '$host',
    '$server_name',
    '$request_uri',
    '$uri',
    '$args',
    '$query_string',
    '$request_method',
    '$http_user_agent',
    '$http_x_forwarded_for',
    '$proxy_add_x_forwarded_for',
  ];

  const categories = $derived<{ key: string; label: string; items: DirectiveEntry[] }[]>([
    {
      key: 'headers',
      label: t('custom.cat.headers'),
      items: [
        { syntax: 'proxy_set_header Nama Nilai|"";', snippet: 'proxy_set_header X-Real-IP $remote_addr;', desc: t('custom.dir.proxySetHeader') },
        { syntax: 'add_header Nama Nilai [always];', snippet: 'add_header Referrer-Policy "strict-origin-when-cross-origin" always;', desc: t('custom.dir.addHeader') },
        { syntax: 'remove_header | proxy_hide_header Nama;', snippet: 'proxy_hide_header X-Powered-By;', desc: t('custom.dir.removeHeader') },
        { syntax: 'server_tokens on|off;', snippet: 'server_tokens off;', desc: t('custom.dir.serverTokens') },
        { syntax: 'default_type application/json;', snippet: 'default_type application/json;', desc: t('custom.dir.defaultType') },
      ],
    },
    {
      key: 'routing',
      label: t('custom.cat.routing'),
      items: [
        { syntax: 'location /prefix { ... }', snippet: 'location /api {\n    proxy_read_timeout 90s;\n}', desc: t('custom.dir.location') },
        { syntax: 'location = /exact { ... }', snippet: 'location = /health {\n    return 200 "ok";\n}', desc: t('custom.dir.location') },
        { syntax: 'rewrite /lama /baru [break|permanent|redirect];', snippet: 'rewrite /old /new permanent;', desc: t('custom.dir.rewrite') },
        { syntax: 'redirect 301 https://tujuan;', snippet: 'redirect 301 https://example.com/new;', desc: t('custom.dir.redirect') },
        { syntax: 'return <code> [text|url];', snippet: 'return 200 "ok";', desc: t('custom.dir.return') },
        { syntax: 'try_files $uri [$uri/] /index.html;', snippet: 'try_files $uri $uri/ /index.html;', desc: t('custom.dir.tryFiles') },
      ],
    },
    {
      key: 'limits',
      label: t('custom.cat.limits'),
      items: [
        { syntax: 'client_max_body_size 16m;', snippet: 'client_max_body_size 16m;', desc: t('custom.dir.clientMaxBodySize') },
        { syntax: 'proxy_max_response_size 32m;', snippet: 'proxy_max_response_size 32m;', desc: t('custom.dir.proxyMaxResponseSize') },
        { syntax: 'client_body_timeout 20s;', snippet: 'client_body_timeout 20s;', desc: t('custom.dir.clientBodyTimeout') },
        { syntax: 'proxy_connect/read/send_timeout 60s;', snippet: 'proxy_connect_timeout 15s;\nproxy_read_timeout 60s;\nproxy_send_timeout 60s;', desc: t('custom.dir.timeouts') },
        { syntax: 'rate_limit 60/m;', snippet: 'rate_limit 60/m;', desc: t('custom.dir.rateLimit') },
      ],
    },
    {
      key: 'access',
      label: t('custom.cat.access'),
      items: [
        { syntax: 'allow | deny <IP|CIDR|all>;', snippet: 'allow 10.0.0.0/8;\ndeny all;', desc: t('custom.dir.allowDeny') },
        { syntax: 'allow_methods GET POST OPTIONS;', snippet: 'allow_methods GET HEAD OPTIONS;', desc: t('custom.dir.allowMethods') },
        { syntax: 'proxy_method GET;', snippet: 'proxy_method GET;', desc: t('custom.dir.proxyMethod') },
        { syntax: 'proxy_pass_request_headers on|off;', snippet: 'proxy_pass_request_headers off;', desc: t('custom.dir.passReqHeaders') },
        { syntax: 'proxy_pass_request_body on|off;', snippet: 'proxy_pass_request_body off;', desc: t('custom.dir.passReqBody') },
        { syntax: 'proxy_intercept_errors on|off;', snippet: 'proxy_intercept_errors on;', desc: t('custom.dir.interceptErrors') },
        { syntax: 'proxy_next_upstream_tries <1..5>;', snippet: 'proxy_next_upstream_tries 2;', desc: t('custom.dir.nextUpstreamTries') },
      ],
    },
  ]);

  const totalCount = $derived(categories.reduce((sum, cat) => sum + cat.items.length, 0));
  const normalizedQuery = $derived(query.trim().toLowerCase());
  const filteredCategories = $derived(
    categories
      .map((cat) => ({
        ...cat,
        items: normalizedQuery
          ? cat.items.filter(
              (item) =>
                item.syntax.toLowerCase().includes(normalizedQuery) ||
                item.desc.toLowerCase().includes(normalizedQuery),
            )
          : cat.items,
      }))
      .filter((cat) => cat.items.length > 0),
  );
  const matchingVars = $derived(
    normalizedQuery ? variables.filter((v) => v.toLowerCase().includes(normalizedQuery)) : variables,
  );
</script>

<details class="rounded-[10px] border border-hairline bg-surface/60 px-3.5 py-2.5 text-xs">
  <summary class="flex cursor-pointer select-none items-center justify-between font-medium text-text">
    <span>{t('custom.referenceTitle')}</span>
    <span class="font-mono text-[11px] font-normal text-text-muted tabular-nums">{totalCount}</span>
  </summary>

  <div class="mt-3 space-y-3 border-t border-hairline pt-3">
    <div class="relative">
      <span class="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-text-muted">
        <Icons name="search" size={14} />
      </span>
      <input
        type="search"
        bind:value={query}
        placeholder={t('custom.ref.searchPlaceholder')}
        class="gx-input h-8 w-full pl-8 text-xs"
      />
    </div>

    {#if filteredCategories.length === 0 && matchingVars.length === 0}
      <p class="py-2 text-text-muted">{t('custom.ref.empty')}</p>
    {:else}
      {#each filteredCategories as cat (cat.key)}
        <div class="space-y-1.5">
          <p class="text-[11px] font-medium text-text-muted">{cat.label}</p>
          <div class="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
            {#each cat.items as item (item.syntax)}
              <div class="flex items-start justify-between gap-2 rounded-[8px] border border-hairline bg-surface-raised px-2.5 py-2">
                <div class="min-w-0">
                  <p class="break-words font-mono text-[11px] text-text">{item.syntax}</p>
                  <p class="mt-0.5 leading-snug text-text-muted">{item.desc}</p>
                </div>
                <button
                  type="button"
                  onclick={() => onInsert(item.snippet)}
                  title={t('custom.ref.insertTitle')}
                  aria-label="{t('custom.ref.insertTitle')}: {item.syntax}"
                  class="shrink-0 cursor-pointer rounded-[6px] border border-hairline p-1 text-text-muted transition-colors hover:border-border hover:text-text"
                >
                  <Icons name="plus" size={14} />
                </button>
              </div>
            {/each}
          </div>
        </div>
      {/each}

      {#if matchingVars.length > 0}
        <div class="space-y-1.5 border-t border-hairline pt-2.5">
          <p class="text-[11px] font-medium text-text-muted">{t('custom.ref.varsTitle')}</p>
          <div class="flex flex-wrap gap-1">
            {#each matchingVars as v (v)}
              <button
                type="button"
                onclick={() => onInsert(`proxy_set_header X-Val ${v};`)}
                class="cursor-pointer rounded-[6px] border border-hairline bg-surface-inset px-1.5 py-0.5 font-mono text-[11px] text-text-muted transition-colors hover:border-border hover:text-text"
              >
                {v}
              </button>
            {/each}
          </div>
        </div>
      {/if}
    {/if}

    <p class="border-t border-hairline pt-2 text-[11px] leading-relaxed text-text-muted">
      {t('custom.ref.unsupported')}
    </p>
  </div>
</details>
