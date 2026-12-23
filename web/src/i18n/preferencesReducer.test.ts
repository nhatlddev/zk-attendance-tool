import { describe, expect, it } from 'vitest';
import { isDarkTheme, preferencesReducer, type PreferencesState } from './preferencesReducer';

const base: PreferencesState = { lang: 'vi', themeMode: 'system', systemDark: false };

describe('preferencesReducer', () => {
  it('changes language and theme independently', () => {
    const lang = preferencesReducer(base, { type: 'languageChanged', lang: 'en' });
    expect(lang).toEqual({ ...base, lang: 'en' });
    const theme = preferencesReducer(lang, { type: 'themeChanged', themeMode: 'dark' });
    expect(theme).toEqual({ lang: 'en', themeMode: 'dark', systemDark: false });
  });

  it('returns the same state object for no-op actions', () => {
    expect(preferencesReducer(base, { type: 'languageChanged', lang: 'vi' })).toBe(base);
    expect(preferencesReducer(base, { type: 'themeChanged', themeMode: 'system' })).toBe(base);
    expect(preferencesReducer(base, { type: 'systemThemeChanged', systemDark: false })).toBe(base);
  });

  it('tracks OS color scheme changes', () => {
    expect(preferencesReducer(base, { type: 'systemThemeChanged', systemDark: true })).toEqual({
      ...base,
      systemDark: true,
    });
  });

  it('resolves dark theme from mode and OS preference', () => {
    expect(isDarkTheme(base)).toBe(false);
    expect(isDarkTheme({ ...base, systemDark: true })).toBe(true);
    expect(isDarkTheme({ ...base, themeMode: 'dark' })).toBe(true);
    expect(isDarkTheme({ ...base, themeMode: 'light', systemDark: true })).toBe(false);
  });
});
