// Reads the scripts of the check apps' pages as a browser would, without running them. One that
// can't be read reports nothing, and the check waits for it in vain.
//
//   node --test tests/check-pages.test.mjs
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const pages = spawnSync('git', ['ls-files', '*page/index.html'], { cwd: root, encoding: 'utf8' }).stdout.split('\n').filter(Boolean);

test('there are pages to read', () => assert.ok(pages.length > 0));

for (const page of pages) {
    const scripts = [...readFileSync(join(root, page), 'utf8').matchAll(/<script type="module">([^]*?)<\/script>/g)];
    for (const [, script] of scripts) {
        test(`${page} has a script that a browser can read`, () => {
            const { status, stderr } = spawnSync(process.execPath, ['--check', '--input-type=module', '-'], { input: script, encoding: 'utf8' });
            assert.equal(status, 0, stderr);
        });
    }
}
