import { createContext, useContext } from 'react';
import type { Lang, Translate } from './locales';
import type { ThemeMode } from './preferencesReducer';

export interface Preferences {
  lang: Lang;
  setLang: (lang: Lang) => void;
  themeMode: ThemeMode;
  setThemeMode: (mode: ThemeMode) => void;
  dark: boolean;
  /** App strings (falls back to common), docs strings, common strings. */
  t: Translate;
  td: Translate;
  tc: Translate;
}

export const PreferencesContext = createContext<Preferences | null>(null);

export function usePreferences(): Preferences {
  const ctx = useContext(PreferencesContext);
  if (!ctx) throw new Error('usePreferences must be used within PreferencesProvider');
  return ctx;
}

/** Back-compat alias: most components only need translation. */
export const useI18n = usePreferences;
