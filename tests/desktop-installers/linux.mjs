// The .deb, installed with apt as a person would, and the .AppImage, which has no install step: it
// registers its link when it starts.
import { spawn } from 'node:child_process';
import { chmodSync, cpSync, existsSync, mkdirSync, openSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';

const MENU = '/usr/share/applications';

export function installers({ name, scheme, run, until, temporaryFolder }) {
    const program = name.toLowerCase().replace(' ', '-');
    const root = (command, ...list) => (process.getuid() === 0 ? run(command, list) : run('sudo', [command, ...list]));

    const running = () => run('pgrep', ['-x', program], { codes: [0, 1] }).trim();
    const stop = async () => {
        run('pkill', ['-x', program], { codes: [0, 1] });
        await until(`${name} to end`, 20, () => !running());
    };
    // xdg-open, as Chrome opens a link on desktops other than GNOME and KDE: the strictest way. It
    // ends only with the app that it starts, so nothing waits for it.
    const open = (link) => void spawn('xdg-open', [link], { stdio: 'ignore' });

    // What the system's package list and menu have.
    const handler = new RegExp(`^MimeType=(.*;)?x-scheme-handler/${scheme}(;|$)`, 'm');
    const inMenu = () => readdirSync(MENU).filter((file) => file.endsWith('.desktop') && handler.test(readFileSync(join(MENU, file), 'utf8')));
    const version = () => /^install ok installed (.*)$/.exec(run('dpkg-query', ['-W', '-f', '${Status} ${Version}', program], { codes: [0, 1] }))?.[1];

    // Runs the .AppImage where there is no FUSE, as in a container. The link's own start gets it too.
    process.env.APPIMAGE_EXTRACT_AND_RUN = '1';
    const appImages = temporaryFolder();
    // The .AppImage registers its link in the user's own settings, which must not outlive this run.
    for (const [variable, folder] of [['XDG_CONFIG_HOME', 'config'], ['XDG_DATA_HOME', 'data'], ['XDG_CACHE_HOME', 'cache']]) {
        process.env[variable] = join(appImages, folder);
        mkdirSync(process.env[variable]);
    }
    // Without the space of the app's name, since xdg-open can't run a path that needs quotes. GNOME
    // and KDE can.
    const appImage = join(appImages, `${program}.AppImage`);

    return [
        {
            name: '.deb',
            bundle: 'deb',
            file: (app, version) => `${app}_${version}_${process.arch === 'arm64' ? 'arm64' : 'amd64'}.deb`,
            install: (file) => root('apt-get', 'install', '-y', '-q', file),
            entries: () => (version() ? inMenu().map(version) : inMenu()),
            open,
            stop,
            remove: () => root('apt-get', 'remove', '-y', '-q', program),
            left: () => [
                version() && `the package ${version()}`,
                ...inMenu(),
                ...[`/usr/bin/${program}`, `/usr/lib/${name}`].filter(existsSync),
                run('xdg-mime', ['query', 'default', `x-scheme-handler/${scheme}`], { codes: [0, 1, 4] }).trim(),
            ].filter(Boolean),
        },
        {
            name: '.AppImage',
            bundle: 'appimage',
            file: (app, version) => `${app}_${version}_${process.arch === 'arm64' ? 'aarch64' : 'amd64'}.AppImage`,
            // A download of the next version takes the place of the last one.
            install: (file) => {
                cpSync(file, appImage);
                chmodSync(appImage, 0o755);
            },
            start: () => {
                const log = openSync(join(appImages, 'log'), 'w');
                spawn(appImage, [], { stdio: ['ignore', log, log], detached: true }).unref();
            },
            open,
            stop,
            remove: () => rmSync(appImage, { force: true }),
            left: () => [],
        },
    ];
}
