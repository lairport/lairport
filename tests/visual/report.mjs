// Gathers every job's results.json into one report: the run's job summary in Markdown, a gallery
// page in Lairport's Night theme, and the README badge's JSON. Copies the images into the site
// folder, which the workflow pushes to the visual-checks branch that GitHub Pages serves.
//
//   node tests/visual/report.mjs --results artifacts --site site --run 123 --images https://.../runs/123 \
//       --gallery https://lairport.github.io/lairport/runs/123/ --summary "$GITHUB_STEP_SUMMARY" \
//       --expected expected.json
//
// --expected is a JSON list of the {kit, platform} pairs that should have a result, as matrix.mjs
// prints it. A pair without one is reported as "Did not run", and counts as failed.
import { appendFileSync, copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { parseArgs } from 'node:util';

const { values: args } = parseArgs({
    options: {
        results: { type: 'string' },
        expected: { type: 'string' },
        site: { type: 'string' },
        run: { type: 'string', default: 'local' },
        images: { type: 'string', default: '' },
        gallery: { type: 'string', default: '' },
        summary: { type: 'string' },
        'run-url': { type: 'string', default: '' },
        commit: { type: 'string', default: '' },
    },
});

const KITS = ['hybrid', 'native', 'existing', 'flux', 'shadcn', 'huis', 'dont-text-them', 'chrome'];
const KIT_NAMES = {
    hybrid: 'Hybrid starter kit',
    native: 'Native starter kit',
    existing: 'Existing app (`laravel new --rust`)',
    flux: 'Laravel Flux kit',
    shadcn: 'shadcn kit',
    huis: 'huis, an open source household app',
    'dont-text-them': 'dont-text-them, an open source game',
    chrome: 'Tabs, sheets, Back and a lost server',
};
const PLATFORMS = ['ios', 'ios-ipad', 'android', 'android-cloud', 'android-server', 'android-previous', 'android-upgrade', 'desktop-macos', 'desktop-windows', 'desktop-linux'];
const PLATFORM_NAMES = {
    ios: 'iOS simulator',
    'ios-ipad': 'iOS simulator, iPad',
    android: 'Android emulator',
    'android-cloud': 'Android · cloud build',
    'android-server': 'Android · deployed server',
    'android-previous': 'Android · new pages, last release\'s app',
    'android-upgrade': 'Android · app upgraded from the last release',
    'desktop-macos': 'macOS desktop',
    'desktop-windows': 'Windows desktop',
    'desktop-linux': 'Linux desktop',
};
const STATUS = {
    pass: { icon: '✅', word: 'Matches' },
    fail: { icon: '❌', word: 'Differs' },
    new: { icon: '🆕', word: 'New, no reference yet' },
    error: { icon: '⚠️', word: 'Error' },
    missing: { icon: '⛔', word: 'Did not run' },
};

// Every results.json under --results, one per kit and platform.
function findResults(dir) {
    const found = [];
    // No job uploaded anything.
    if (!existsSync(dir)) return found;
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
        const path = join(dir, entry.name);
        if (entry.isDirectory()) found.push(...findResults(path));
        else if (entry.name === 'results.json') found.push({ dir, ...JSON.parse(readFileSync(path, 'utf8')) });
    }
    return found;
}

const found = findResults(args.results);
const expected = args.expected ? JSON.parse(readFileSync(args.expected, 'utf8')) : [];
for (const { kit, platform } of expected) {
    if (!found.some((job) => job.kit === kit && job.platform === platform)) found.push({ kit, platform, missing: true, screens: [], checks: [] });
}
// Plugin checks and other suites name their own groups; list them after the kits.
for (const job of found) if (!KITS.includes(job.kit)) KITS.push(job.kit);
for (const job of found) KIT_NAMES[job.kit] ??= job.title ?? job.kit;
// A run by hand on an older iOS, such as `ios-16.4`.
for (const { platform } of found) {
    if (PLATFORMS.includes(platform)) continue;
    PLATFORMS.push(platform);
    PLATFORM_NAMES[platform] = platform.replace(/^ios-(.*)/, 'iOS $1 simulator');
}
const jobs = found.sort(
    (a, b) => KITS.indexOf(a.kit) - KITS.indexOf(b.kit) || PLATFORMS.indexOf(a.platform) - PLATFORMS.indexOf(b.platform),
);
const runDir = join(args.site, 'runs', args.run);
for (const job of jobs) {
    const target = join(runDir, job.kit, job.platform);
    mkdirSync(target, { recursive: true });
    for (const screen of job.screens) {
        for (const suffix of ['', '.reference', '.diff']) {
            const file = join(job.dir, `${screen.name}${suffix}.png`);
            if (existsSync(file)) {
                copyFileSync(file, join(target, `${screen.name}${suffix}.png`));
                (screen.images ??= {})[suffix ? suffix.slice(1) : 'actual'] = `${job.kit}/${job.platform}/${screen.name}${suffix}.png`;
            }
        }
    }
    if (job.missing) job.screens.push({ name: 'run', label: 'The check', status: 'missing' });
    // Screens from before the check stopped may all match, so the error gets its own entry.
    if (job.error) job.screens.push({ name: 'run', label: 'The check', status: 'error', message: job.error });
}

const screens = jobs.flatMap((job) => job.screens);
const count = (status) => screens.filter((screen) => screen.status === status).length;
const totals = { pass: count('pass'), fail: count('fail'), new: count('new'), error: count('error'), missing: count('missing') };
const checks = jobs.flatMap((job) => job.checks ?? []);
const failedChecks = checks.filter((check) => check.status !== 'pass').length;
const different = totals.fail + totals.error;
const failed = totals.missing + different + failedChecks;
const ran = screens.length - totals.missing;
const jobName = (job) => `${KIT_NAMES[job.kit].replace(/`/g, '')} · ${PLATFORM_NAMES[job.platform]}`;
const plural = (number, noun) => `${number} ${noun}${number === 1 ? '' : 's'}`;

const look = [different && `${different} of ${plural(ran, 'screen')}`, failedChecks && plural(failedChecks, 'server check')].filter(Boolean);
const headline = failed
    ? [totals.missing && `${plural(totals.missing, 'job')} did not run`, look.length && `${look.join(' and ')} need a look`].filter(Boolean).join(', ')
    : totals.new
      ? `${totals.pass} of ${ran} screens match, ${totals.new} new`
      : `All ${ran} screens match`;

// What the workflow's last steps print, one line for each problem.
const eachScreen = (statuses) =>
    jobs.flatMap((job) =>
        job.screens.filter((screen) => statuses.includes(screen.status)).map((screen) => `${jobName(job)} · ${screen.label}: ${STATUS[screen.status].word}.`),
    );
const problems = {
    missing: jobs.filter((job) => job.missing).map((job) => `${jobName(job)} did not run.`),
    checks: jobs.flatMap((job) => (job.checks ?? []).filter((check) => check.status !== 'pass').map((check) => `${jobName(job)} · ${check.label}: Failed.`)),
    screens: eachScreen(['fail', 'error']),
    new: eachScreen(['new']),
};

// The badge: shields.io draws it from this JSON, in the Night colours. It names a single missing
// job, and counts more than one.
const missingJobs = jobs.filter((job) => job.missing);
const badge = [
    missingJobs.length === 1 && `${missingJobs[0].kit} ${PLATFORM_NAMES[missingJobs[0].platform]} did not run`,
    missingJobs.length > 1 && `${missingJobs.length} jobs did not run`,
    different + failedChecks && `${different + failedChecks} differ`,
    !failed && `${totals.pass} of ${ran} match`,
    !failed && totals.new && `${totals.new} new`,
];
mkdirSync(args.site, { recursive: true });
writeFileSync(
    join(args.site, 'badge.json'),
    JSON.stringify({
        schemaVersion: 1,
        label: 'screenshots',
        message: badge.filter(Boolean).join(', '),
        color: failed ? 'ff6b4a' : totals.new ? 'ffb547' : '5fd3a0',
        labelColor: '0b1020',
        style: 'flat',
    }),
);

// The job summary. GitHub shows images in it only from public URLs, so they point at the branch.
const image = (path, alt) => (path && args.images ? `<img src="${args.images}/${path}" width="150" alt="${alt}">` : path ? '(in the artifact)' : '—');
// A job without screenshots shows whether its checks passed.
const icons = (job) =>
    (job.screens.length ? job.screens.map((screen) => STATUS[screen.status].icon) : [STATUS[(job.checks ?? []).every((check) => check.status === 'pass') ? 'pass' : 'fail'].icon]).join(' ');
let md = `## 🛫 Screenshots: ${headline}\n\n`;
md += `✅ ${totals.pass} match · ❌ ${totals.fail} differ · 🆕 ${totals.new} new · ⚠️ ${totals.error} errors · ⛔ ${totals.missing} did not run`;
if (checks.length) md += ` · 🗄️ ${checks.length - failedChecks} of ${checks.length} server checks pass`;
if (args.gallery) md += ` · **[Open the gallery](${args.gallery})**`;
md += '\n\n';
md += `| Kit | ${PLATFORMS.filter((p) => jobs.some((j) => j.platform === p)).map((p) => PLATFORM_NAMES[p]).join(' | ')} |\n`;
md += `| --- | ${PLATFORMS.filter((p) => jobs.some((j) => j.platform === p)).map(() => '---').join(' | ')} |\n`;
for (const kit of KITS.filter((k) => jobs.some((j) => j.kit === k))) {
    const cells = PLATFORMS.filter((p) => jobs.some((j) => j.platform === p)).map((platform) => {
        const job = jobs.find((j) => j.kit === kit && j.platform === platform);
        if (!job) return '—';
        return icons(job);
    });
    md += `| ${KIT_NAMES[kit]} | ${cells.join(' | ')} |\n`;
}
md += '\n';
for (const job of jobs) {
    const bad = job.screens.some((screen) => screen.status !== 'pass');
    md += `<details${bad ? ' open' : ''}><summary><b>${jobName(job)}</b> ${icons(job)}</summary>\n\n`;
    md += '<table><tr><th>Screen</th><th>Reference</th><th>This run</th><th>Difference</th></tr>\n';
    for (const screen of job.screens) {
        const note = screen.message ? `<br><sub>${screen.message}</sub>` : '';
        const share = screen.share !== undefined ? `<br><sub>${(screen.share * 100).toFixed(2)}% of pixels differ</sub>` : '';
        md += `<tr><td><b>${screen.label}</b><br>${STATUS[screen.status].icon} ${STATUS[screen.status].word}${share}${note}</td>`;
        md += `<td>${image(screen.images?.reference, 'Reference')}</td><td>${image(screen.images?.actual, 'This run')}</td><td>${image(screen.images?.diff, 'Difference')}</td></tr>\n`;
    }
    md += '</table>\n\n';
    for (const check of job.checks ?? []) {
        md += `- ${check.status === 'pass' ? '✅' : '❌'} ${check.label}${check.status === 'pass' ? '' : ` (expected \`${check.expected}\`, got \`${check.got}\`)`}\n`;
    }
    for (const retry of job.retries ?? []) {
        md += `- 🔁 The app left the screen during "${retry.step}" and was relaunched for a second try: \`${retry.reason}\`\n`;
    }
    md += '\n</details>\n\n';
}
if (totals.new || totals.fail) {
    md += `To make this run's screenshots the new references, run \`tests/visual/accept ${args.run}\` and commit the images.\n`;
}
if (args.summary) appendFileSync(args.summary, md);
writeFileSync(join(runDir, 'summary.md'), md);

// The gallery page.
const escape = (text) => String(text ?? '').replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);
const figure = (path, caption) =>
    path
        ? `<figure><a href="${path}"><img src="${path}" alt="${caption}" loading="lazy"></a><figcaption>${caption}</figcaption></figure>`
        : `<figure class="empty"><div>No screenshot</div><figcaption>${caption}</figcaption></figure>`;
let sections = '';
for (const kit of KITS.filter((k) => jobs.some((j) => j.kit === k))) {
    sections += `<section><h2>${escape(KIT_NAMES[kit].replace(/`/g, ''))}</h2>`;
    for (const job of jobs.filter((j) => j.kit === kit)) {
        sections += `<h3>${PLATFORM_NAMES[job.platform]}</h3><div class="screens">`;
        for (const screen of job.screens) {
            const share = screen.share !== undefined ? `<span class="share">${(screen.share * 100).toFixed(2)}% differs</span>` : '';
            sections += `<article class="screen ${screen.status}" data-status="${screen.status}">
<header><h4>${escape(screen.label)}</h4><span class="chip ${screen.status}">${STATUS[screen.status].word}</span>${share}</header>
${screen.message ? `<p class="message">${escape(screen.message)}</p>` : ''}
<div class="trio">${['fail', 'error'].includes(screen.status) && screen.images?.reference ? figure(screen.images.reference, 'Reference') : ''}${figure(screen.images?.actual, { pass: 'Matches the reference', new: 'Saved as the reference once accepted' }[screen.status] ?? 'This run')}${['fail', 'error'].includes(screen.status) && screen.images?.diff ? figure(screen.images.diff, 'Difference') : ''}</div>
</article>`;
        }
        sections += '</div>';
        if (job.checks?.length) {
            sections += `<ul class="checks">${job.checks.map((check) => `<li class="${check.status}">${check.status === 'pass' ? '✓' : '✗'} ${escape(check.label)}${check.status === 'pass' ? '' : ` <code>expected ${escape(check.expected)}, got ${escape(check.got)}</code>`}</li>`).join('')}</ul>`;
        }
        for (const retry of job.retries ?? []) {
            sections += `<p class="message">🔁 The app left the screen during "${escape(retry.step)}" and was relaunched for a second try: <code>${escape(retry.reason)}</code></p>`;
        }
    }
    sections += '</section>';
}
const commit = args.commit ? args.commit.slice(0, 7) : '';
writeFileSync(
    join(runDir, 'index.html'),
    `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Lairport screenshots · ${escape(headline)}</title>
<link rel="preconnect" href="https://fonts.googleapis.com">
<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600&family=JetBrains+Mono&family=Space+Grotesk:wght@700&display=swap">
<style>
:root { --midnight: #0b1020; --cabin: #121a30; --line: #232d4a; --paper: #eef1f8; --haze: #8f9ab3; --runway: #ffb547; --signal: #ff6b4a; --beta: #5fd3a0; }
* { box-sizing: border-box; }
body { margin: 0; background: var(--midnight); color: var(--paper); font: 15px/1.5 Inter, system-ui, sans-serif; }
a { color: var(--runway); }
.top { padding: 40px max(24px, calc(50% - 640px)) 28px; border-bottom: 1px solid var(--line); background: linear-gradient(180deg, #10172d, var(--midnight)); }
.brand { display: flex; align-items: center; gap: 12px; font: 700 22px/1 'Space Grotesk', sans-serif; letter-spacing: -0.025em; }
.brand .mark { display: grid; place-items: center; width: 36px; height: 36px; border-radius: 9px; background: var(--cabin); border: 1px solid var(--line); color: var(--runway); font: 700 16px 'JetBrains Mono', monospace; }
h1 { margin: 24px 0 6px; font: 700 40px/1.1 'Space Grotesk', sans-serif; letter-spacing: -0.025em; }
h1 em { font-style: normal; color: ${failed ? 'var(--signal)' : 'var(--runway)'}; }
.meta { color: var(--haze); font-family: 'JetBrains Mono', monospace; font-size: 13px; }
.totals { display: flex; flex-wrap: wrap; gap: 10px; margin-top: 20px; }
.filters button { cursor: pointer; }
.totals button { font: 500 14px Inter, sans-serif; color: var(--paper); background: var(--cabin); border: 1px solid var(--line); border-radius: 999px; padding: 6px 14px; }
.totals button[aria-pressed="true"] { border-color: var(--runway); color: var(--runway); }
main { padding: 8px max(24px, calc(50% - 640px)) 64px; }
h2 { margin: 40px 0 0; font: 700 26px 'Space Grotesk', sans-serif; letter-spacing: -0.02em; }
h3 { margin: 22px 0 12px; color: var(--haze); font: 500 13px 'JetBrains Mono', monospace; text-transform: uppercase; letter-spacing: 0.08em; }
.screens { display: grid; grid-template-columns: repeat(auto-fill, minmax(220px, 1fr)); gap: 16px; align-items: start; }
.screen { background: var(--cabin); border: 1px solid var(--line); border-radius: 14px; padding: 14px; }
.screen.fail, .screen.error { grid-column: span 3; border-color: rgba(255, 107, 74, 0.5); }
.screen header { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; margin-bottom: 10px; }
h4 { margin: 0; font-size: 15px; font-weight: 600; flex: 1 1 100%; }
.chip { font: 600 12px Inter, sans-serif; padding: 2px 10px; border-radius: 999px; color: var(--midnight); }
.chip.pass { background: var(--beta); } .chip.fail, .chip.error, .chip.missing { background: var(--signal); } .chip.new { background: var(--runway); }
.share { color: var(--haze); font: 12px 'JetBrains Mono', monospace; }
.message { color: var(--signal); font-size: 13px; margin: 0 0 10px; }
.trio { display: flex; gap: 12px; }
figure { margin: 0; flex: 1 1 0; min-width: 0; }
figure img { display: block; width: 100%; max-height: 460px; object-fit: contain; border-radius: 10px; border: 1px solid var(--line); background: #000; }
figure.empty div { display: grid; place-items: center; aspect-ratio: 9 / 19; border: 1px dashed var(--line); border-radius: 10px; color: var(--haze); font-size: 13px; }
figcaption { margin-top: 6px; color: var(--haze); font-size: 12px; text-align: center; }
.checks { list-style: none; padding: 0; margin: 14px 0 0; display: flex; flex-wrap: wrap; gap: 8px; }
.checks li { background: var(--cabin); border: 1px solid var(--line); border-radius: 999px; padding: 4px 12px; font-size: 13px; }
.checks li.pass { color: var(--beta); } .checks li.fail { color: var(--signal); border-color: rgba(255, 107, 74, 0.5); }
footer { margin-top: 48px; color: var(--haze); font-size: 13px; }
@media (max-width: 860px) { .screen.fail, .screen.error { grid-column: auto; } }
</style>
</head>
<body>
<div class="top">
<div class="brand"><span class="mark">&gt;_</span>Lairport</div>
<h1>Screenshots: <em>${escape(headline)}</em></h1>
<div class="meta">${args['run-url'] ? `<a href="${args['run-url']}">Run ${escape(args.run)}</a>` : `Run ${escape(args.run)}`}${commit ? ` · commit ${commit}` : ''} · ${new Date().toISOString().slice(0, 16).replace('T', ' ')} UTC</div>
<div class="totals filters">
<button data-filter="all" aria-pressed="true">All ${screens.length}</button>
<button data-filter="pass">✅ ${totals.pass} match</button>
<button data-filter="fail">❌ ${totals.fail} differ</button>
<button data-filter="new">🆕 ${totals.new} new</button>
<button data-filter="error">⚠️ ${totals.error} errors</button>
<button data-filter="missing">⛔ ${totals.missing} did not run</button>
</div>
</div>
<main>
${sections}
<footer>Each screen is the app made from a starter kit with the lairport CLI, run on GitHub's iOS simulator, Android emulator, and desktop runners, and compared with its reference in <code>tests/visual/references</code>. A screen fails when more than 0.5% of its pixels differ; the difference shows changed pixels in red and green over a faded copy.</footer>
</main>
<script>
for (const button of document.querySelectorAll('[data-filter]')) {
    button.addEventListener('click', () => {
        for (const other of document.querySelectorAll('[data-filter]')) other.setAttribute('aria-pressed', other === button);
        for (const screen of document.querySelectorAll('.screen')) {
            screen.hidden = button.dataset.filter !== 'all' && screen.dataset.status !== button.dataset.filter;
        }
    });
}
</script>
</body>
</html>
`,
);
writeFileSync(join(runDir, 'results.json'), JSON.stringify({ run: args.run, commit: args.commit, totals, problems, jobs: jobs.map(({ dir, ...job }) => job) }, null, 2));
console.log(`Screenshots: ${headline}.`);
