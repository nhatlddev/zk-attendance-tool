import { getApiKey, getToken } from '../api/http';

/** curl equivalent of a try-it request; masked hides credentials. */
export function curlPreview(
  method: string,
  path: string,
  body?: unknown,
): { masked: string; real: string } {
  const build = (mask: boolean): string => {
    const parts = [`curl -X ${method} "${location.origin}${path}"`];
    const token = getToken();
    if (token) parts.push(`-H "Authorization: Bearer ${mask ? '••••••' : token}"`);
    const key = getApiKey();
    if (key) parts.push(`-H "X-Api-Key: ${mask ? '••••••' : key}"`);
    if (body !== undefined) {
      parts.push('-H "Content-Type: application/json"', `-d '${JSON.stringify(body)}'`);
    }
    return parts.join(' \\\n  ');
  };
  return { masked: build(true), real: build(false) };
}
