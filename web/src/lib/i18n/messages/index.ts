import { analyticsEn, analyticsId } from './analytics';
import { authEn, authId } from './auth';
import { commonEn, commonId } from './common';
import { dashboardEn, dashboardId } from './dashboard';
import { hostsEn, hostsId } from './hosts';
import { hostsCustomEn, hostsCustomId } from './hostsCustom';
import { logsEn, logsId } from './logs';
import { securityEn, securityId } from './security';
import { settingsEn, settingsId } from './settings';
import { settingsPolicyEn, settingsPolicyId } from './settingsPolicy';
import { usersEn, usersId } from './users';

export type Locale = 'id' | 'en';

export const idMessages = {
  ...commonId,
  ...authId,
  ...dashboardId,
  ...analyticsId,
  ...hostsId,
  ...hostsCustomId,
  ...securityId,
  ...logsId,
  ...usersId,
  ...settingsId,
  ...settingsPolicyId,
} as const;

export type TranslationKey = keyof typeof idMessages;

export const enMessages: Record<TranslationKey, string> = {
  ...commonEn,
  ...authEn,
  ...dashboardEn,
  ...analyticsEn,
  ...hostsEn,
  ...hostsCustomEn,
  ...securityEn,
  ...logsEn,
  ...usersEn,
  ...settingsEn,
  ...settingsPolicyEn,
};

export const messages: Record<Locale, Record<TranslationKey, string>> = {
  id: idMessages,
  en: enMessages,
};
