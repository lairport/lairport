/// <reference types="vite/client" />
import { describe, expect, it } from 'vitest';

const scripts = import.meta.glob<string>('../*/tests/check-*', { query: '?raw', import: 'default', eager: true });
const pages = import.meta.glob<string>('../*/tests/page/index.html', { query: '?raw', import: 'default', eager: true });
const makers = import.meta.glob<string>('../*/tests/make-app', { query: '?raw', import: 'default', eager: true });

describe('the check apps', () => {
    // native falls back to the old name, so only a call of the command itself proves the new one.
    it.each(Object.entries(pages))('%s calls its plugin by its own name', (path, page) => {
        expect(page).toContain(`plugin:lairport-${path.split('/')[1]}|`);
    });

    it.each(Object.entries(makers))('%s leaves the generated Cargo.toml as Lairport writes it', (path, script) => {
        expect(script).toMatch(new RegExp(`^"\\$here/../../tests/use-plugins" "\\$PWD" .*\\b${path.split('/')[1]}\\b`, 'm'));
        expect(script).not.toContain('apps/native/Cargo.toml');
    });

    // `lairport build` makes a project without its stamp again, and the changed listener is lost.
    it('stamps the Android project of the covered keyboard app before it changes it', () => {
        const script = makers['../keyboard/tests/make-app'];
        const [made, stamped, changed] = [
            'tauri android init',
            '> apps/native/gen/android/.lairport-project.json',
            "perl -pi -e 's|^(\\s*)super",
        ].map((step) => script.indexOf(step));

        expect(made).toBeGreaterThan(-1);
        expect(stamped).toBeGreaterThan(made);
        expect(changed).toBeGreaterThan(stamped);
    });
});

describe('the device checks read all that a phone answers', () => {
    // adb and axe fail when their reader stops at its first match, and pipefail passes that on.
    it.each(Object.entries(scripts))('%s', (_, script) => {
        const early = script.split('\n').filter((line) => /\b(adb|axe) .*\| *(grep -\w*[qm]|head\b)/.test(line));
        expect(early).toEqual([]);
    });

    // The app keeps a photo under a random name, so only the whole `MediaFile` saves it under its own.
    it('saves the kept photo whole, under its own name', () => {
        const [, step] = pages['../camera/tests/page/index.html'].match(/'save a kept photo by its path', ([^]*?)\n    \}\);/) ?? [];

        expect(step).toContain('native.gallery.save(photo)');
        expect(step).toContain('saved?.name === photo.name');
    });

    it('looks for the copy of the shared MediaFile by the name the page gives it', () => {
        const [, step] = pages['../share/tests/page/index.html'].match(/'cancel a large file by its path', ([^]*?)\n    \}\);/) ?? [];
        const [, name] = step?.match(/\bname: '([^']+)'/) ?? [];
        const script = scripts['../share/tests/check-android'];

        expect(name).toBeTruthy();
        expect(name).not.toBe('Tour.mp4');
        for (const copy of ['Tour.mp4', name]) {
            expect(script).toContain(`$(copies ${copy})`);
            expect(script).toContain(`check_deleted ${copy} `);
        }
    });

    it('finds the scripts', () => {
        expect(Object.keys(scripts)).toContain('../keyboard/tests/check-android');
    });

    it('reads the window manager to its end for the top of the keyboard', () => {
        const [, reader] = scripts['../keyboard/tests/check-android'].match(/\nkeyboard_top\(\) \{([^]*?)\n\}/) ?? [];
        expect(reader).toContain('for line in sys.stdin');
        expect(reader).not.toMatch(/\b(break|exit)\b/);
    });

    it('says that the share check on iOS does not look at the link', () => {
        const script = scripts['../share/tests/check-ios'];
        const [, waited] = script.match(/\^PASS (open [^']+)'/) ?? [];

        expect(pages['../share/tests/page/index.html']).toContain(`await step('${waited}',`);
        expect(waited).not.toMatch(/link|space/);
        expect(script).toMatch(/^echo 'Not checked: the link/m);
    });
});
