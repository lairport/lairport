// Runs matrix.mjs, report.mjs, problems and the gallery's push the way the Starter kits workflow does.
//
//   node --test tests/visual/report.test.mjs
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';

const run = (program, ...args) =>
    spawnSync(program, args, { encoding: 'utf8', env: { ...process.env, GITHUB_REPOSITORY: 'lairport/lairport' } });
const script = (name) => join(import.meta.dirname, name);
const matrix = (...args) => JSON.parse(run(process.execPath, script('matrix.mjs'), ...args).stdout);
const pairs = (list) => list.map(({ kit, platform }) => `${kit}/${platform}`);

const workflow = readFileSync(join(import.meta.dirname, '../../.github/workflows/starter-kits.yml'), 'utf8');

const linux = { kit: 'hybrid', platform: 'desktop-linux' };
const macos = { kit: 'hybrid', platform: 'desktop-macos' };
const screen = (status) => ({ name: 'home', label: 'Home', status });

function report(t, jobs, expected) {
    const dir = mkdtempSync(join(tmpdir(), 'report-'));
    t.after(() => rmSync(dir, { recursive: true }));
    for (const job of jobs) {
        const target = join(dir, 'results', job.kit, job.platform);
        mkdirSync(target, { recursive: true });
        writeFileSync(join(target, 'results.json'), JSON.stringify({ checks: [], ...job }));
    }
    writeFileSync(join(dir, 'expected.json'), JSON.stringify(expected));
    const { status, stderr } = run(
        process.execPath, script('report.mjs'), '--results', join(dir, 'results'), '--site', join(dir, 'site'), '--run', '1', '--expected', join(dir, 'expected.json'),
    );
    assert.equal(status, 0, stderr);
    const file = join(dir, 'site/runs/1/results.json');
    return {
        badge: JSON.parse(readFileSync(join(dir, 'site/badge.json'), 'utf8')),
        summary: readFileSync(join(dir, 'site/runs/1/summary.md'), 'utf8'),
        page: readFileSync(join(dir, 'site/runs/1/index.html'), 'utf8'),
        totals: JSON.parse(readFileSync(file, 'utf8')).totals,
        problems: (...kinds) => run(script('problems'), file, ...kinds),
    };
}

test('a job with no result is named and counts as failed', (t) => {
    const { badge, summary, page, totals, problems } = report(t, [{ ...linux, screens: [screen('pass')] }], [linux, macos]);
    assert.equal(badge.message, 'hybrid macOS desktop did not run');
    assert.equal(badge.color, 'ff6b4a');
    assert.equal(totals.missing, 1);
    assert.match(summary, /Screenshots: 1 job did not run\n/);
    assert.match(summary, /\| Hybrid starter kit \| ⛔ \| ✅ \|/);
    assert.match(page, /<span class="chip missing">Did not run<\/span>/);
    assert.equal(problems('missing').status, 1);
    assert.equal(problems('missing').stdout, '::error::Hybrid starter kit · macOS desktop did not run.\n');
    assert.equal(problems('checks').status, 0);
    assert.equal(problems('screens', 'new').status, 0);
});

test('a run where no job left a result is red', (t) => {
    const { badge, totals } = report(t, [], [linux, macos]);
    assert.equal(badge.message, '2 jobs did not run');
    assert.equal(totals.missing, 2);
});

test('a new screen is not a match', (t) => {
    const { badge, summary, problems } = report(t, [{ ...linux, screens: [screen('new')] }], [linux]);
    assert.equal(badge.message, '0 of 1 match, 1 new');
    assert.notEqual(badge.color, '5fd3a0');
    assert.match(summary, /0 of 1 screens match, 1 new/);
    assert.equal(problems('screens').status, 0);
    assert.equal(problems('screens', 'new').status, 1);
});

test('a failed server check and a different screen are told apart', (t) => {
    const checks = [{ label: 'The task is saved', status: 'fail', expected: '1', got: '0' }];
    const { badge, problems } = report(t, [{ ...linux, screens: [screen('fail')], checks }, { ...macos, screens: [screen('pass')] }], [linux, macos]);
    assert.equal(badge.message, '2 differ');
    assert.equal(problems('missing').status, 0);
    assert.equal(problems('checks').stdout, '::error::Hybrid starter kit · Linux desktop · The task is saved: Failed.\n');
    assert.equal(problems('screens').stdout, '::error::Hybrid starter kit · Linux desktop · Home: Differs.\n');
});

test('a check that stopped part way is an error, though its screens match', (t) => {
    const { totals, problems } = report(t, [{ ...linux, screens: [screen('pass')], error: 'The app closed.' }], [linux]);
    assert.equal(totals.error, 1);
    assert.equal(problems('screens').status, 1);
});

test('a run where everything matches is green', (t) => {
    const { badge, problems } = report(t, [{ ...linux, screens: [screen('pass')] }], [linux]);
    assert.equal(badge.message, '1 of 1 match');
    assert.equal(badge.color, '5fd3a0');
    assert.equal(problems('missing', 'checks', 'screens', 'new').status, 0);
});

test('the nightly runs both iOS jobs, and no macOS or Windows desktop', () => {
    const nightly = ['schedule', 'refs/heads/main', '0 7 * * *'];
    const listed = pairs(matrix(...nightly));
    assert.ok(listed.includes('hybrid/ios') && listed.includes('native/ios'));
    assert.ok(!listed.includes('hybrid/desktop-macos') && !listed.includes('hybrid/desktop-windows'));
    assert.deepEqual(pairs(matrix(...nightly, '--expected')), listed);
});

const upgrade = ['hybrid/android-previous', 'hybrid/android-upgrade'];

test('dev, the weekly run and a run by hand expect the cloud build and the deployed server', () => {
    for (const args of [['push', 'refs/heads/dev'], ['schedule', 'refs/heads/main', '0 5 * * 1'], ['workflow_dispatch', 'refs/heads/main']]) {
        const screens = pairs(matrix(...args));
        assert.ok(screens.includes('hybrid/desktop-macos') && !screens.includes('hybrid/android-cloud'));
        assert.deepEqual(pairs(matrix(...args, '--expected')), [...screens, ...upgrade, 'hybrid/android-cloud', 'hybrid/android-server']);
    }
    for (const ref of ['refs/heads/main', 'refs/heads/native-screens']) {
        assert.deepEqual(pairs(matrix('push', ref, '--expected')), [...pairs(matrix('push', ref)), ...upgrade]);
    }
});

test('dev also runs the hybrid kit on an iPad, with results of its own', (t) => {
    const ipad = matrix('push', 'refs/heads/dev').find((job) => job.kit === 'hybrid' && job.platform === 'ios-ipad');
    assert.deepEqual(ipad, { kit: 'hybrid', platform: 'ios-ipad', name: 'iOS simulator, iPad', os: 'macos-26' });
    const { summary, problems } = report(t, [{ ...ipad, screens: [screen('pass')] }], [{ kit: 'hybrid', platform: 'ios' }, ipad]);
    assert.match(summary, /\| Kit \| iOS simulator \| iOS simulator, iPad \|/);
    assert.equal(problems('missing').stdout, '::error::Hybrid starter kit · iOS simulator did not run.\n');
});

test('the chrome app runs on Android each night, and on iPhone, iPad and Linux too on dev', () => {
    const platforms = (...args) => matrix(...args).filter(({ kit }) => kit === 'chrome').map(({ platform }) => platform).sort();
    assert.deepEqual(platforms('schedule', 'refs/heads/main', '0 7 * * *'), ['android']);
    assert.deepEqual(platforms('push', 'refs/heads/dev'), ['android', 'desktop-linux', 'ios', 'ios-ipad']);
});

test('the workflow makes each kit that the matrix lists', () => {
    const made = /^        kit: \[(.*)\]$/m.exec(workflow)[1].split(', ');
    for (const { kit } of matrix('push', 'refs/heads/dev', '--expected')) assert.ok(made.includes(kit), kit);
});

test('a job without screenshots shows whether its checks passed', (t) => {
    const job = { kit: 'chrome', platform: 'desktop-linux', screens: [] };
    const check = (status) => ({ label: 'Back stays in the tab', status, expected: '/notes', got: '/home' });
    assert.match(report(t, [{ ...job, checks: [check('pass')] }], [job]).summary, /\| Tabs, sheets, Back and a lost server \| ✅ \|/);
    assert.match(report(t, [{ ...job, checks: [check('pass'), check('fail')] }], [job]).summary, /\| Tabs, sheets, Back and a lost server \| ❌ \|/);
});

test('the upgraded app has two results, from one job', (t) => {
    const expected = matrix('push', 'refs/heads/dev', '--expected').filter((job) => upgrade.includes(`${job.kit}/${job.platform}`));
    const { summary, problems } = report(t, [{ ...expected[0], screens: [screen('pass')] }], expected);
    assert.match(summary, /\| Kit \| Android · new pages, last release's app \| Android · app upgraded from the last release \|\n/);
    assert.equal(problems('missing').stdout, '::error::Hybrid starter kit · Android · app upgraded from the last release did not run.\n');
    const job = workflow.slice(workflow.indexOf('\n  upgrade:\n'), workflow.indexOf('\n  cloud:\n'));
    for (const { platform } of expected) assert.ok(job.includes(`--platform ${platform} `), platform);
});

test('a run by hand on an older iOS runs the hybrid and native kits on it, and nothing else', (t) => {
    const byHand = ['workflow_dispatch', 'refs/heads/dev', '', '--ios-runtime'];
    const jobs = matrix(...byHand, '16.4', '--expected');
    assert.deepEqual(pairs(jobs), ['hybrid/ios-16.4', 'native/ios-16.4']);
    assert.deepEqual(matrix(...byHand, ''), matrix('push', 'refs/heads/dev'));
    assert.equal(run(process.execPath, script('matrix.mjs'), ...byHand, 'latest').status, 2);
    const { summary, problems } = report(t, [{ ...jobs[0], screens: [screen('new')] }], jobs);
    assert.match(summary, /\| Kit \| iOS 16\.4 simulator \|\n/);
    assert.equal(problems('missing').stdout, '::error::Native starter kit · iOS 16.4 simulator did not run.\n');
});

test('the gallery is made when an app could not be made', () => {
    const job = workflow.slice(workflow.indexOf('\n  report:\n'));
    // A failed `make` job skips `screens` and `cloud`, so the condition can't depend on them.
    assert.equal(job.match(/^    if: (.*)$/m)[1], "${{ !cancelled() && needs.plan.result == 'success' }}");
});

// Pushes a gallery to a remote that refuses the first pushes.
function push(t, refusals) {
    const dir = mkdtempSync(join(tmpdir(), 'gallery-'));
    t.after(() => rmSync(dir, { recursive: true }));
    const step = workflow.split('- name: Publish the gallery\n')[1].split('run: |\n')[1].split('\n\n')[0].replace(/^ {10}/gm, '');
    const shell = (cwd, code) =>
        spawnSync('bash', ['-e', '-c', code], {
            cwd,
            encoding: 'utf8',
            env: {
                ...process.env, GIT_CONFIG_GLOBAL: '/dev/null', GIT_CONFIG_NOSYSTEM: '1', GIT_AUTHOR_NAME: 'Taylor', GIT_AUTHOR_EMAIL: 'taylor@example.com',
                GIT_COMMITTER_NAME: 'Taylor', GIT_COMMITTER_EMAIL: 'taylor@example.com', GITHUB_REF: 'refs/heads/main', GITHUB_RUN_ID: '2',
            },
        });
    const made = shell(dir, `git init -q --bare remote.git; git init -q -b visual-checks site; cd site; git remote add origin ../remote.git
        mkdir -p runs/1; echo 1 | tee runs/1/index.html badge.json; git add -A; git commit -qm 1; git push -q origin visual-checks
        mkdir runs/2; echo 2 | tee runs/2/index.html badge.json`);
    assert.equal(made.status, 0, made.stderr);
    const hook = join(dir, 'remote.git/hooks/pre-receive');
    mkdirSync(join(dir, 'remote.git/hooks'), { recursive: true });
    writeFileSync(hook, `#!/bin/sh\necho >> pushes\n[ "$(wc -l < pushes)" -gt ${refusals} ]\n`);
    chmodSync(hook, 0o755);
    return { ...shell(join(dir, 'site'), step), badge: shell(dir, 'git -C remote.git show visual-checks:badge.json').stdout };
}

test('a gallery that loses the race is pushed again', (t) => {
    const { status, stderr, badge } = push(t, 3);
    assert.equal(status, 0, stderr);
    assert.equal(badge, '2\n');
});

test('a gallery that is never pushed fails the step', (t) => {
    const { status, stdout } = push(t, 100);
    assert.equal(status, 1);
    assert.match(stdout, /::error::The gallery couldn't be pushed/);
});
