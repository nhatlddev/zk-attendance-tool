import { readFileSync } from 'node:fs';
const langs = ['vi', 'en', 'zh-CN', 'zh-TW'];
function keys(lang) {
  const src = readFileSync(new URL(`../src/i18n/${lang}.ts`, import.meta.url), 'utf8');
  const json = src.replace(/^export default /, '').replace(/ as const;\s*$/, '');
  const data = JSON.parse(json); const out = [];
  for (const [ns, obj] of Object.entries(data)) for (const k of Object.keys(obj)) { out.push(`${ns}.${k}`); if (!String(obj[k]).trim()) throw new Error(`empty ${lang} ${ns}.${k}`); }
  return out.sort();
}
const base = keys('en');
for (const lang of langs) {
  const k = keys(lang);
  if (JSON.stringify(k) !== JSON.stringify(base)) { console.error(`i18n parity failed: ${lang}`); process.exit(1); }
  console.log(`${lang}: ${k.length} keys OK`);
}
