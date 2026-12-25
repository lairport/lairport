import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { test } from 'node:test';

const missing = process.platform !== 'linux' || Boolean(spawnSync('dbus-run-session', ['--version']).error);
const runs = (pid) => {
    try {
        return process.kill(pid, 0);
    } catch {
        return false;
    }
};

test('a check that is cut off takes its session bus with it', { skip: missing && 'needs dbus-run-session', timeout: 20000 }, async (t) => {
    const script = `import { endSessionBusWithCheck } from ${JSON.stringify(new URL('./session-bus.mjs', import.meta.url).href)};
        import { spawnSync } from 'node:child_process';
        endSessionBusWithCheck();
        console.log(process.pid, spawnSync('ps', ['-o', 'pid=,comm=', '--ppid', String(process.ppid)], { encoding: 'utf8' }).stdout.match(/(\\d+) dbus-daemon/)[1]);
        setInterval(() => {}, 1000);`;
    const session = spawn('dbus-run-session', ['--', process.execPath, '--input-type=module', '-e', script], { stdio: ['ignore', 'pipe', 'ignore'] });
    const [check, bus] = (await new Promise((done) => session.stdout.once('data', (data) => done(String(data))))).trim().split(' ').map(Number);
    t.after(() => [check, bus].filter(runs).forEach((pid) => process.kill(pid, 'SIGKILL')));
    assert.ok(runs(bus));

    session.kill('SIGKILL');
    for (let waited = 0; waited < 10000 && (runs(check) || runs(bus)); waited += 100) await new Promise((done) => setTimeout(done, 100));
    assert.ok(!runs(check) && !runs(bus));
});
