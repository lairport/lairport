// The NSIS -setup.exe, which installs for one person, and the .msi, which installs for everyone. Both
// run without a window, and are removed as Settings does it.
import { existsSync } from 'node:fs';
import { join } from 'node:path';

const UNINSTALL = 'Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall';

export function installers({ name, scheme, run, until }) {
    const program = `${name.toLowerCase().replace(' ', '-')}.exe`;
    const chip = process.arch === 'arm64' ? 'arm64' : 'x64';
    const powershell = (script) => run('powershell', ['-NoProfile', '-Command', `$ErrorActionPreference = 'Stop'; ${script}`]).trim();

    // The app's entries among Settings' installed apps.
    const installed = () => {
        const keys = [`HKCU:\\${UNINSTALL}\\*`, `HKLM:\\${UNINSTALL}\\*`, `HKLM:\\${UNINSTALL.replace('Software', 'Software\\WOW6432Node')}\\*`];
        const found = powershell(`$found = @(Get-ItemProperty ${keys.map((key) => `'${key}'`).join(', ')} -ErrorAction SilentlyContinue | Where-Object { $_.PSObject.Properties['DisplayName'] -and $_.DisplayName -eq '${name}' } | Select-Object DisplayVersion, UninstallString, PSChildName); ConvertTo-Json -Compress -InputObject $found`);
        return JSON.parse(found || '[]');
    };
    const msiexec = (...list) => {
        // 3010 is a success that wants a restart.
        run('msiexec', [...list, '/qn', '/norestart'], { codes: [0, 3010] });
    };
    const running = () => run('tasklist', ['/FI', `IMAGENAME eq ${program}`, '/NH']).toLowerCase().includes(program);

    const common = {
        entries: () => installed().map((entry) => entry.DisplayVersion),
        open: (link) => powershell(`Start-Process '${link}'`),
        stop: async () => {
            // 128 says that it isn't running.
            run('taskkill', ['/F', '/T', '/IM', program], { codes: [0, 128] });
            await until(`${name} to end`, 20, () => !running());
        },
        left: () => {
            const { APPDATA, LOCALAPPDATA, ProgramData, ProgramFiles, USERPROFILE, PUBLIC } = process.env;
            const menu = 'Microsoft\\Windows\\Start Menu\\Programs';
            const files = [
                join(LOCALAPPDATA, name, program), join(ProgramFiles, name, program),
                join(APPDATA, menu, `${name}.lnk`), join(ProgramData, menu, `${name}.lnk`), join(ProgramData, menu, name, `${name}.lnk`),
                join(USERPROFILE, 'Desktop', `${name}.lnk`), join(PUBLIC, 'Desktop', `${name}.lnk`),
            ];
            const links = ['HKCU', 'HKLM'].map((hive) => `${hive}:\\Software\\Classes\\${scheme}`);
            return [
                ...installed().map((entry) => `the entry of ${entry.DisplayVersion}`),
                ...files.filter(existsSync),
                ...links.filter((key) => powershell(`Test-Path '${key}'`) === 'True'),
            ];
        },
    };

    return [
        {
            ...common,
            name: '-setup.exe',
            bundle: 'nsis',
            file: (app, version) => `${app}_${version}_${chip}-setup.exe`,
            install: (file) => run(file, ['/S']),
            // It goes on in a copy of itself, so `left` waits for its end.
            remove: () => installed().forEach((entry) => run(entry.UninstallString.replaceAll('"', ''), ['/S'])),
        },
        {
            ...common,
            name: '.msi',
            bundle: 'msi',
            file: (app, version) => `${app}_${version}_${chip}_en-US.msi`,
            install: (file) => msiexec('/i', file),
            remove: () => installed().forEach((entry) => msiexec('/x', entry.PSChildName)),
        },
    ];
}
