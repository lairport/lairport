// The .dmg: its app is copied to Applications, as a person drags it there, and thrown away.
import { spawnSync } from 'node:child_process';
import { existsSync, readdirSync, rmSync } from 'node:fs';
import { join } from 'node:path';

const APPLICATIONS = '/Applications';

export function installers({ name, id, scheme, run, until, temporaryFolder }) {
    const program = name.toLowerCase().replace(' ', '-');
    const app = join(APPLICATIONS, `${name}.app`);
    const info = (path, key) => spawnSync('plutil', ['-extract', key, 'raw', join(path, 'Contents/Info.plist')], { encoding: 'utf8' }).stdout.trim();
    const running = () => run('pgrep', ['-x', program], { codes: [0, 1] }).trim();

    return [
        {
            name: '.dmg',
            bundle: 'dmg',
            file: (app, version) => `${app}_${version}_${process.arch === 'arm64' ? 'aarch64' : 'x64'}.dmg`,
            install: (file) => {
                const disk = temporaryFolder();
                run('hdiutil', ['attach', file, '-nobrowse', '-readonly', '-mountpoint', disk]);
                try {
                    // Finder replaces the whole app.
                    rmSync(app, { recursive: true, force: true });
                    run('ditto', [join(disk, `${name}.app`), app]);
                } finally {
                    run('hdiutil', ['detach', disk, '-force']);
                }
            },
            entries: () => readdirSync(APPLICATIONS)
                .filter((file) => file.endsWith('.app') && info(join(APPLICATIONS, file), 'CFBundleIdentifier') === id)
                .map((file) => info(join(APPLICATIONS, file), 'CFBundleShortVersionString')),
            start: () => run('open', [app]),
            open: (link) => run('open', [link]),
            stop: async () => {
                run('pkill', ['-x', program], { codes: [0, 1] });
                await until(`${name} to end`, 20, () => !running());
            },
            remove: () => rmSync(app, { recursive: true, force: true }),
            // Once the app is gone, `open` finds nothing for its links and fails.
            left: () => [
                existsSync(app) && app,
                spawnSync('open', [`${scheme}://receipts/42?for=nobody`]).status === 0 && `an app for ${scheme} links`,
            ].filter(Boolean),
        },
    ];
}
