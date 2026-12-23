import vi from './vi';
import en from './en';
import zhCN from './zh-CN';
import zhTW from './zh-TW';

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

export type Translate = (key: string, vars?: Record<string, string | number>) => string;

export function makeTranslators(lang: Lang): { t: Translate; td: Translate; tc: Translate } {
  const dict = locales[lang] as unknown as Record<string, Record<string, string>>;
  const fill = (s: string, vars?: Record<string, string | number>) =>
    vars ? s.replace(/\{(\w+)\}/g, (_, k: string) => String(vars[k] ?? `{${k}}`)) : s;
  return {
    t: (k, v) => fill(dict.app[k] ?? dict.common[k] ?? k, v),
    td: (k) => fill(dict.docs[k] ?? k),
    tc: (k) => fill(dict.common[k] ?? k),
  };
}
