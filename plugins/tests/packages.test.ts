import { beforeEach, describe, expect, it, vi } from 'vitest';

const core = vi.hoisted(() => ({ invoke: vi.fn(), addPluginListener: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => core);

import * as browser from '../browser/guest-js';
import * as camera from '../camera/guest-js';
import * as keyboard from '../keyboard/guest-js';
import * as share from '../share/guest-js';

beforeEach(() => {
    core.invoke.mockReset();
    core.addPluginListener.mockReset();
});

describe('the plugin packages send the commands the native code takes', () => {
    it('opens a page in the browser', async () => {
        await browser.open('https://acme.com/terms');
        expect(core.invoke).toHaveBeenCalledWith('plugin:browser|open', { url: 'https://acme.com/terms' });
    });

    it('reads each photo the camera saved as a File, once', async () => {
        core.invoke.mockImplementation(async (command: string) =>
            command === 'plugin:camera|pick'
                ? [
                      { id: '1', name: 'a.jpg', type: 'image/jpeg' },
                      { id: '2', name: 'b.png', type: 'image/png' },
                  ]
                : [104, 105],
        );

        const files = await camera.pick({ limit: 2 });

        expect(core.invoke).toHaveBeenCalledWith('plugin:camera|pick', { options: { limit: 2, multiple: true } });
        expect(core.invoke).toHaveBeenCalledWith('plugin:camera|read', { id: '2' });
        expect(files.map((file) => [file.name, file.type, file.size])).toEqual([
            ['a.jpg', 'image/jpeg', 2],
            ['b.png', 'image/png', 2],
        ]);
    });

    it('saves a photo to the library as base64, or a file by its path', async () => {
        core.invoke.mockResolvedValue({ id: 'content://media/external/images/media/7', name: 'a.png' });

        await camera.save(new File(['hi'], 'a.png', { type: 'image/png' }));
        expect(core.invoke).toHaveBeenCalledWith('plugin:camera|save', { file: { name: 'a.png', type: 'image/png', data: 'aGk=' } });

        await camera.save('/data/files/tour.mp4');
        expect(core.invoke).toHaveBeenLastCalledWith('plugin:camera|save', { file: { path: '/data/files/tour.mp4' } });
    });

    it('resolves null when the user cancels the camera', async () => {
        core.invoke.mockResolvedValue([]);

        expect(await camera.takePhoto({ camera: 'front' })).toBeNull();
        expect(core.invoke).toHaveBeenCalledWith('plugin:camera|take_photo', { options: { camera: 'front' } });
    });

    it('hides the keyboard, sets its accessory bar, and listens for changes', async () => {
        const listener = { unregister: vi.fn() };
        core.addPluginListener.mockResolvedValue(listener);
        const callback = vi.fn();

        await keyboard.hide();
        await keyboard.accessoryBar(false);
        expect(await keyboard.onChange(callback)).toBe(listener);
        expect(core.invoke).toHaveBeenCalledWith('plugin:keyboard|hide');
        expect(core.invoke).toHaveBeenCalledWith('plugin:keyboard|accessory_bar', { visible: false });
        expect(core.addPluginListener).toHaveBeenCalledWith('keyboard', 'change', callback);
    });

    it('shares files as base64 under their own names', async () => {
        core.invoke.mockResolvedValue({ shared: true });

        const shared = await share.share({ title: 'Receipt', files: [new File(['hi'], 'receipt.pdf', { type: 'application/pdf' })] });

        expect(shared).toBe(true);
        expect(core.invoke).toHaveBeenCalledWith('plugin:share|share', {
            share: { title: 'Receipt', text: undefined, url: undefined, files: [{ name: 'receipt.pdf', type: 'application/pdf', data: 'aGk=' }] },
        });
    });
});
