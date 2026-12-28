import { t } from '../i18n/index.svelte';
import type { SelectOption } from '../ui/SelectField.svelte';

export function getAutomationModeOptions(): readonly SelectOption[] {
  return [
    {
      value: 'letsencrypt_http01',
      label: t('certs.opt.http01Label'),
      description: t('certs.opt.http01Desc'),
    },
    {
      value: 'letsencrypt_dns_cf',
      label: t('certs.opt.dns01Label'),
      description: t('certs.opt.dns01Desc'),
    },
    {
      value: 'cloudflare_origin',
      label: t('certs.opt.originLabel'),
      description: t('certs.opt.originDesc'),
    },
  ];
}

export function getOriginValidityOptions(): readonly SelectOption[] {
  return [
    { value: '365', label: t('certs.opt.valid365') },
    { value: '1095', label: t('certs.opt.valid1095') },
    { value: '5475', label: t('certs.opt.valid5475') },
  ];
}
