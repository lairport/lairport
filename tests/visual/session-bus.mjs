// Ends the private D-Bus session of `dbus-run-session -- node ...` with the check. dbus-run-session
// ends its bus only when it ends in order, so a run that is cut off would leave the bus, and the
// xdg-desktop-portal that the bus started, behind.
import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';

export function endSessionBusWithCheck() {
    if (process.platform !== 'linux') return;
    const parent = process.ppid;
    // Linux keeps 15 characters of a program's name.
    if (readFileSync(`/proc/${parent}/comm`, 'utf8').trim() !== 'dbus-run-session'.slice(0, 15)) return;
    const listed = spawnSync('ps', ['-o', 'pid=,comm=', '--ppid', String(parent)], { encoding: 'utf8' }).stdout ?? '';
    const bus = Number(/^\s*(\d+) dbus-daemon$/m.exec(listed)?.[1]);
    if (!bus) return;
    process.on('exit', () => {
        try { process.kill(bus, 'SIGTERM'); } catch {}
    });
    // Another process takes this one over once dbus-run-session is gone.
    setInterval(() => process.ppid !== parent && process.exit(1), 1000).unref();
}
