/// <reference types="vite/client" />
import { afterEach, describe, expect, it, vi } from 'vitest';

import readme from '../README.md?raw';
import source from '../src/index.ts?raw';
import { native } from '../src/index';
import { methodsOf } from './compat/app';

/** The JavaScript Adapter guide. A copy of the package alone doesn't have it. */
const guide = Object.values(
    import.meta.glob<string>('../../../docs-site/src/content/docs/js-adapter.mdx', { query: '?raw', import: 'default', eager: true }),
)[0];

/** The text under a heading of the second level, up to the next one. */
function section(page: string, heading: string): string {
    const text = page.split(`\n## ${heading}\n`)[1];
    expect(text, `The heading \`## ${heading}\` is gone, so this test must read the names elsewhere.`).toBeDefined();

    return text.split('\n## ')[0];
}

/** The methods in the first column of the README's API table, where `.stop()` belongs to the group named before it. */
function methodsInReadme(): string[] {
    const calls = Array.from(section(readme, 'API').matchAll(/^\| (`native\..+?`) \|/gm), ([, call]) => call);

    return calls.flatMap((call) => {
        let group = '';

        return Array.from(call.matchAll(/`(?:native\.(?:(\w+)\.)?|\.)(\w+)\(/g), ([name, named, method]) => {
            group = name.startsWith('`native.') ? (named ?? '') : group;

            return group ? `${group}.${method}` : method;
        });
    });
}

/** The names of the table behind `native.supports()`. It is not exported, but the package lists its rows once as it loads. */
async function methodsInTable(): Promise<string[]> {
    const values = vi.spyOn(Object, 'values');
    vi.resetModules();
    await import('../src/index');

    return Object.keys(values.mock.calls.map(([table]) => table as object).find((table) => 'gallery.save' in table)!);
}

afterEach(() => {
    vi.restoreAllMocks();
});

describe('README.md', () => {
    it('has every method of native in its API table', async () => {
        const methods = [...new Set([...methodsOf(native), ...(await methodsInTable())])];
        const missing = methods.filter((method) => !methodsInReadme().includes(method));

        expect(missing, 'Add a row for each to the API table of README.md.').toEqual([]);
    });

    it('names no method that native lacks', () => {
        const known = methodsOf(native);

        expect(methodsInReadme().filter((method) => !known.includes(method))).toEqual([]);
    });
});

// The guide gets its missing rows and types together with `UnsupportedError`.
describe.skipIf(!guide || !section(guide, 'Exported Types').includes('`UnsupportedError`'))('the JavaScript Adapter guide', () => {
    it('has every key of native', () => {
        const missing = Object.keys(native).filter((key) => !new RegExp(`\\bnative\\.${key}\\b`).test(guide));

        expect(missing, 'Add a row for each to js-adapter.mdx in docs-site.').toEqual([]);
    });

    it('has every exported type and class under Exported Types', () => {
        const exported = Array.from(source.matchAll(/^export (?:abstract )?(?:type|interface|class) (\w+)/gm), ([, name]) => name);
        const named = section(guide, 'Exported Types');

        expect(exported).toContain('Native');
        expect(
            exported.filter((name) => !named.includes(`\`${name}\``)),
            'Add each to the Exported Types section of js-adapter.mdx in docs-site.',
        ).toEqual([]);
    });
});
