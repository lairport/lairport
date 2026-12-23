import { afterEach, describe, expect, it, vi } from 'vitest';

import { native, UnsupportedError } from '../src/index';
import { globals, inApp } from './helpers';

const android = 'Mozilla/5.0 (Linux; Android 16; Pixel 9) AppleWebKit/537.36';
const iphone = undefined;

const SCAN = 'plugin:barcode-scanner|scan';
const CANCEL = 'plugin:barcode-scanner|cancel';
const BUTTON = 'plugin:lairport|scanner_cancel_button';
const code = { content: 'ACME-42', format: 'QR_CODE' };
const never = () => new Promise<never>(() => {});

/** An app that may use the camera, and answers `replies` by command. */
function withCamera(userAgent: string | undefined, replies: Record<string, () => unknown> = {}) {
    return inApp(userAgent, (command) =>
        command.endsWith('|check_permissions') ? { camera: 'granted' } : replies[command]?.(),
    );
}

/** The calls to `command`, by their arguments. */
const sent = (invoke: ReturnType<typeof inApp>, command: string) =>
    invoke.mock.calls.filter(([name]) => name === command).map(([, args]) => args);

/** Waits until the page has asked the plugin for `count` scans. */
const scanning = (invoke: ReturnType<typeof inApp>, count = 1) =>
    vi.waitFor(() => expect(sent(invoke, SCAN)).toHaveLength(count));

afterEach(() => {
    delete globals.window;
});

describe('the camera', () => {
    it('is asked for once, and nothing opens without it', async () => {
        const invoke = inApp(iphone, () => ({ camera: 'denied' }));

        expect(await native.scanner.scan()).toBeNull();
        expect(invoke.mock.calls.map(([command]) => command)).toEqual([
            'plugin:barcode-scanner|check_permissions',
            'plugin:barcode-scanner|request_permissions',
        ]);
    });

    it('shows behind the page on Android, without a native button', async () => {
        const invoke = withCamera(android, { [SCAN]: () => code });

        expect(await native.scanner.scan()).toBe('ACME-42');
        expect(sent(invoke, SCAN)).toEqual([{ windowed: true, cameraDirection: 'back' }]);

        await native.scanner.scan({ windowed: false, camera: 'front' });
        expect(sent(invoke, SCAN)[1]).toEqual({ windowed: false, cameraDirection: 'front' });
        expect(sent(invoke, BUTTON)).toEqual([]);
    });

    it('fills the screen on iOS, under a Cancel button that goes when the scan ends', async () => {
        const invoke = withCamera(iphone, { [SCAN]: () => code });

        expect(await native.scanner.scan()).toBe('ACME-42');
        expect(invoke.mock.calls.slice(1)).toEqual([
            [BUTTON, { visible: true }],
            [SCAN, { windowed: false, cameraDirection: 'back' }],
            [BUTTON, { visible: false }],
        ]);
    });

    it('shows behind the page on iOS when the page asks for it', async () => {
        const invoke = withCamera(iphone, { [SCAN]: () => code });

        await native.scanner.scan({ windowed: true });
        expect(sent(invoke, SCAN)).toEqual([{ windowed: true, cameraDirection: 'back' }]);
        expect(sent(invoke, BUTTON)).toEqual([]);
    });

    it('shows behind the page in an iOS app without the button, unless the page says otherwise', async () => {
        const invoke = withCamera(iphone, {
            [SCAN]: () => code,
            [BUTTON]: () => {
                throw 'lairport.scanner_cancel_button not allowed. Command not found';
            },
        });

        expect(await native.scanner.scan()).toBe('ACME-42');
        expect(await native.scanner.scan({ windowed: false })).toBe('ACME-42');
        expect(sent(invoke, SCAN).map((args) => args?.windowed)).toEqual([true, false]);
        expect(sent(invoke, BUTTON)).toEqual([{ visible: true }, { visible: true }]);
    });

    it('takes the button away after an error', async () => {
        const invoke = withCamera(iphone, {
            [SCAN]: () => {
                throw 'No camera available on this device (e.g., iOS Simulator)';
            },
        });

        expect(await native.scanner.scan()).toBeNull();
        expect(sent(invoke, BUTTON)).toEqual([{ visible: true }, { visible: false }]);

        const without = withCamera(iphone, {
            [SCAN]: () => {
                throw 'plugin barcode-scanner not found';
            },
        });

        await expect(native.scanner.scan()).rejects.toBeInstanceOf(UnsupportedError);
        expect(sent(without, BUTTON)).toEqual([{ visible: true }, { visible: false }]);
    });
});

describe('a scan the plugin never answers', () => {
    it('ends with cancel(), even when that gets no answer either', async () => {
        const invoke = withCamera(iphone, { [SCAN]: never, [CANCEL]: never });
        const scan = native.scanner.scan();
        await scanning(invoke);

        void native.scanner.cancel();
        expect(await scan).toBeNull();
        expect(sent(invoke, CANCEL)).toHaveLength(1);
        expect(sent(invoke, BUTTON)).toEqual([{ visible: true }, { visible: false }]);
    });

    it("ends with the app's own Cancel button", async () => {
        const invoke = withCamera(iphone, { [SCAN]: never });
        const scan = native.scanner.scan();
        await scanning(invoke);

        (globals.window as { __lairportScannerCancel(): void }).__lairportScannerCancel();
        expect(await scan).toBeNull();
        expect(sent(invoke, CANCEL)).toHaveLength(1);
    });

    it.each([iphone, android])('ends after the timeout', async (userAgent) => {
        const invoke = withCamera(userAgent, { [SCAN]: never, [CANCEL]: never });

        expect(await native.scanner.scan({ timeout: 50 })).toBeNull();
        expect(sent(invoke, CANCEL)).toHaveLength(1);
    });

    it('ends when the next one starts, and its late answer is ignored', async () => {
        const answers: Array<(code: unknown) => void> = [];
        const invoke = withCamera(iphone, { [SCAN]: () => new Promise((resolve) => answers.push(resolve)) });
        const first = native.scanner.scan({ timeout: 50 });
        await scanning(invoke);
        const second = native.scanner.scan();
        expect(await first).toBeNull();
        await scanning(invoke, 2);

        // The first scan's timeout is gone with it.
        await new Promise((resolve) => setTimeout(resolve, 80));
        answers[0]({ content: 'OLD' });
        answers[1](code);
        expect(await second).toBe('ACME-42');
        expect(sent(invoke, CANCEL)).toEqual([]);
        expect(sent(invoke, BUTTON).map((args) => args?.visible)).toEqual([true, false, true, false]);
    });
});

it('does not cancel after a code was read before the timeout', async () => {
    const invoke = withCamera(android, { [SCAN]: () => code });

    expect(await native.scanner.scan({ timeout: 10 })).toBe('ACME-42');
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(sent(invoke, CANCEL)).toEqual([]);
});

it('gives the user time to allow the camera, and opens nothing once cancelled', async () => {
    let allow: (answer: unknown) => void = () => {};
    const invoke = inApp(iphone, (command) => {
        if (command.endsWith('|request_permissions')) {
            return new Promise((resolve) => (allow = resolve));
        }

        return command === SCAN ? code : { camera: 'prompt' };
    });
    const asked = (count: number) =>
        vi.waitFor(() => expect(sent(invoke, 'plugin:barcode-scanner|request_permissions')).toHaveLength(count));

    const patient = native.scanner.scan({ timeout: 10 });
    await asked(1);
    await new Promise((resolve) => setTimeout(resolve, 30));
    allow({ camera: 'granted' });
    expect(await patient).toBe('ACME-42');

    const cancelled = native.scanner.scan();
    await asked(2);
    await native.scanner.cancel();
    expect(await cancelled).toBeNull();
    allow({ camera: 'granted' });
    await new Promise((resolve) => setTimeout(resolve));
    expect(sent(invoke, SCAN)).toHaveLength(1);
});
