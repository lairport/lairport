/// <reference types="vite/client" />
import { describe, expect, it } from 'vitest';

import page from './device/page/index.html?raw';
import script from './device/check-android?raw';

const steps = [...page.matchAll(/await step\('([^']+)'/g)].map(([, name]) => name);
const [, list = ''] = script.match(/\nfor passed in ([^]*?); do/) ?? [];
const required = [...list.matchAll(/'([^']+)'/g)].map(([, name]) => name);

// The device check itself runs only with a phone or an emulator.
describe('the device check', () => {
    it('fails without a pass of each step of the page', () => {
        expect(steps.length).toBeGreaterThan(20);
        // The page reports the link with its address.
        const missing = steps.filter((step) => !required.some((name) => name === step || (step === 'deep link' && name.startsWith('deep link '))));
        expect(missing).toEqual([]);
    });

    it('waits only for steps that the page has, in the order of the page', () => {
        const waited = [...script.matchAll(/^(?:dialog|wait_for_step) '([^']+)'/gm)].map(([, name]) => name);
        const places = waited.map((name) => steps.indexOf(name));

        expect(waited).toContain('header button');
        expect(places).not.toContain(-1);
        expect(places).toEqual([...places].sort((a, b) => a - b));
    });

    // adb fails when its reader stops at the first match, and pipefail passes that on.
    it('reads all that the phone answers', () => {
        const early = script.split('\n').filter((line) => /\badb .*\| *(grep -\w*[qm]|head\b)/.test(line));
        expect(early).toEqual([]);
    });
});
