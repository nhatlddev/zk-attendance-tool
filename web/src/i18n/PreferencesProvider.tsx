import { useEffect, useMemo, useReducer, type ReactNode } from 'react';
import { detectLang, makeTranslators, type Lang } from './locales';
import {
  isDarkTheme,
  preferencesReducer,
  type PreferencesState,
  type ThemeMode,
} from './preferencesReducer';
import { PreferencesContext, type Preferences } from './PreferencesContext';

const LANG_KEY = 'zk-lang';
const THEME_KEY = 'zk-theme';

function initialState(): PreferencesState {
  const savedTheme = localStorage.getItem(THEME_KEY) as ThemeMode | null;
  return {
    lang: detectLang(),
    themeMode: savedTheme === 'light' || savedTheme === 'dark' ? savedTheme : 'system',
    systemDark: matchMedia('(prefers-color-scheme: dark)').matches,
  };
}

/**
 * Client-state provider: language + theme via useReducer, persisted
 * to localStorage, following the OS color scheme in "system" mode.
 */
export default function PreferencesProvider({ children }: { children: ReactNode }) {
  const [state, dispatch] = useReducer(preferencesReducer, undefined, initialState);

  useEffect(() => {
    const mq = matchMedia('(prefers-color-scheme: dark)');
    const onChange = () => dispatch({ type: 'systemThemeChanged', systemDark: mq.matches });
    mq.addEventListener('change', onChange);
    return () => mq.removeEventListener('change', onChange);
  }, []);

  // Keep <html lang> in sync for accessibility; translate="no" in
  // index.html stays, so browser auto-translate never mangles the UI.
  useEffect(() => {
    document.documentElement.lang = state.lang;
  }, [state.lang]);

  const value = useMemo<Preferences>(
    () => ({
      lang: state.lang,
      themeMode: state.themeMode,
      dark: isDarkTheme(state),
      setLang: (lang: Lang) => {
        localStorage.setItem(LANG_KEY, lang);
        dispatch({ type: 'languageChanged', lang });
      },
      setThemeMode: (themeMode: ThemeMode) => {
        localStorage.setItem(THEME_KEY, themeMode);
        dispatch({ type: 'themeChanged', themeMode });
      },
      ...makeTranslators(state.lang),
    }),
    [state],
  );

  return <PreferencesContext.Provider value={value}>{children}</PreferencesContext.Provider>;
}
