// Writes the share check's results.json for the public screenshot runs, in the format
// tests/visual/run.mjs uses, comparing done.png with tests/visual/references/share/android/.
// Only done.png is compared: the share sheet's suggested apps and people change between images.
//
//   node plugins/share/tests/results.mjs plugins/share/tests/out/done.png screens/share/android
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { compare } from '../../../tests/visual/compare.mjs';

const [png, out] = process.argv.slice(2).map((path) => resolve(path));
if (!png || !out) {
    console.error('usage: results.mjs <done.png> <out dir>');
    process.exit(2);
}

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../../..');
mkdirSync(out, { recursive: true });
const reference = join(root, 'tests/visual/references/share/android/done.png');
const entry = { name: 'done', label: 'Every share sheet opened and closed', ...(await compare(png, reference, out, 'done')) };

writeFileSync(
    join(out, 'results.json'),
    JSON.stringify({ kit: 'share', title: 'Share plugin', platform: 'android', screens: [entry], checks: [] }, null, 2),
);
console.log(`done: ${entry.status}${entry.share === undefined ? '' : ` (${(entry.share * 100).toFixed(2)}% differs)`}`);
process.exit(['fail', 'error'].includes(entry.status) ? 1 : 0);
