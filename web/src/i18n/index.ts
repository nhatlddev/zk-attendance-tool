import { createContext, useContext } from 'react';
import vi from './vi'; import en from './en'; import zhCN from './zh-CN'; import zhTW from './zh-TW';
export type Lang = 'vi' | 'en' | 'zh-CN' | 'zh-TW';
export const locales = { vi, en, 'zh-CN': zhCN, 'zh-TW': zhTW } as const;
export function detectLang(): Lang {
  const saved = localStorage.getItem('zk-lang') as Lang | null;
  if (saved && saved in locales) return saved;
  const n = navigator.language || 'en';
  if (n.startsWith('vi')) return 'vi';
  if (/zh-(TW|HK|Hant)/i.test(n)) return 'zh-TW';
  if (n.startsWith('zh')) return 'zh-CN';
  return 'en';
}
export interface I18n { lang: Lang; setLang: (l: Lang) => void; t: (k: string, vars?: Record<string, string | number>) => string; td: (k: string) => string; tc: (k: string) => string }
export const I18nContext = createContext<I18n>(null as unknown as I18n);
export const useI18n = () => useContext(I18nContext);
export function makeI18n(lang: Lang, setLang: (l: Lang) => void): I18n {
  const dict = locales[lang] as unknown as Record<string, Record<string, string>>;
  const fill = (s: string, vars?: Record<string, string | number>) => vars ? s.replace(/\{(\w+)\}/g, (_, k) => String(vars[k] ?? `{${k}}`)) : s;
  return { lang, setLang, t: (k, v) => fill(dict.app[k] ?? dict.common[k] ?? k, v), td: (k) => dict.docs[k] ?? k, tc: (k) => dict.common[k] ?? k };
}
