/**
 * An employee code is anomalous when it is all digits but shorter
 * than 6: real codes are 8 digits (6-7 digit values are zero-padded
 * on ingest), so a much shorter numeric code (e.g. `734`) cannot be
 * a real employee. Such codes are deliberately kept visible instead
 * of being padded into fake employees; the UI only highlights them.
 */
export function isAnomalyCode(code: string): boolean {
  const trimmed = code.trim();
  return /^\d+$/.test(trimmed) && trimmed.length < 6;
}
