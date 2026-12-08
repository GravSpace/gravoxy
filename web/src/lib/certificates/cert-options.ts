import type { SelectOption } from '../ui/SelectField.svelte';

export const AUTOMATION_MODE_OPTIONS: readonly SelectOption[] = [
  {
    value: 'letsencrypt_http01',
    label: "Let's Encrypt — HTTP-01 Challenge",
    description: 'Verifikasi domain melalui listener port 80 publik',
  },
  {
    value: 'letsencrypt_dns_cf',
    label: "Let's Encrypt — DNS-01 via Cloudflare Token",
    description: 'Mendukung wildcard dan domain di balik proxy Cloudflare',
  },
  {
    value: 'cloudflare_origin',
    label: 'Cloudflare Origin CA',
    description: 'Sertifikat origin hingga 15 tahun untuk SSL Full Strict',
  },
];

export const ORIGIN_VALIDITY_OPTIONS: readonly SelectOption[] = [
  { value: '365', label: '1 tahun (365 hari)' },
  { value: '1095', label: '3 tahun (1095 hari)' },
  { value: '5475', label: '15 tahun (5475 hari)' },
];
