/// <reference types="vite/client" />
import { describe, expect, it } from 'vitest';

const scripts = import.meta.glob<string>('../*/tests/check-*', { query: '?raw', import: 'default', eager: true });

describe('the device checks read all that a phone answers', () => {
    // adb and axe fail when their reader stops at its first match, and pipefail passes that on.
    it.each(Object.entries(scripts))('%s', (_, script) => {
        const early = script.split('\n').filter((line) => /\b(adb|axe) .*\| *(grep -\w*[qm]|head\b)/.test(line));
        expect(early).toEqual([]);
    });

    it('finds the scripts', () => {
        expect(Object.keys(scripts)).toContain('../keyboard/tests/check-android');
    });

    it('reads the window manager to its end for the top of the keyboard', () => {
        const [, reader] = scripts['../keyboard/tests/check-android'].match(/\nkeyboard_top\(\) \{([^]*?)\n\}/) ?? [];
        expect(reader).toContain('for line in sys.stdin');
        expect(reader).not.toMatch(/\b(break|exit)\b/);
    });
});
