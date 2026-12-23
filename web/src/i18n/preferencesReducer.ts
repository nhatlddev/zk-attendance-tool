import type { Lang } from './locales';

export type ThemeMode = 'system' | 'light' | 'dark';

export interface PreferencesState {
  lang: Lang;
  themeMode: ThemeMode;
  systemDark: boolean;
}

export type PreferencesAction =
  | { type: 'languageChanged'; lang: Lang }
  | { type: 'themeChanged'; themeMode: ThemeMode }
  | { type: 'systemThemeChanged'; systemDark: boolean };

/** Pure reducer for client preferences (language + theme). */
export function preferencesReducer(
  state: PreferencesState,
  action: PreferencesAction,
): PreferencesState {
  switch (action.type) {
    case 'languageChanged':
      return action.lang === state.lang ? state : { ...state, lang: action.lang };
    case 'themeChanged':
      return action.themeMode === state.themeMode
        ? state
        : { ...state, themeMode: action.themeMode };
    case 'systemThemeChanged':
      return action.systemDark === state.systemDark
        ? state
        : { ...state, systemDark: action.systemDark };
  }
}

export const isDarkTheme = (state: PreferencesState): boolean =>
  state.themeMode === 'dark' || (state.themeMode === 'system' && state.systemDark);
