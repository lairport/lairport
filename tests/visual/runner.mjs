// The parts of run.mjs that need no device or server, so a test can check them.

// The program and arguments that start an app's server. An app whose `dev:server` isn't Laravel's,
// such as the chrome app, starts with that script. On Windows npm is a script, which only a shell runs.
export function serverCommand(devServer, system = process.platform) {
    const windows = system === 'win32';
    if (/\bcargo\b/.test(devServer)) return [windows ? 'cargo.exe' : 'cargo', ['run', '-q']];
    return windows ? ['cmd.exe', ['/d', '/s', '/c', 'npm run -s dev:server']] : ['npm', ['run', '-s', 'dev:server']];
}

// An address as the plan writes it, without its percent encoding.
export function plain(url) {
    try {
        return decodeURIComponent(url);
    } catch {
        return url;
    }
}

// The path and query of the last link under `path` in the server's log, where a new app's emails go,
// or null. A request in the log has no host in front of its path.
export function linkTo(path, log) {
    const links = [...log.matchAll(/https?:\/\/[^\s"'<>()\\]+/g)].map(([link]) => link.replaceAll('&amp;', '&')).filter((link) => URL.canParse(link));
    const last = links.map((link) => new URL(link)).findLast(({ pathname }) => pathname.startsWith(`${path}/`));
    return last ? last.pathname + last.search : null;
}

// Whether two colors are the same but for the color profile of a screen.
export function sameColor(a, b) {
    const parts = (color) => color.match(/[\da-f]{2}/gi).map((part) => parseInt(part, 16));
    return parts(a).every((part, index) => Math.abs(part - parts(b)[index]) <= 40);
}

// Whether a page's text grew with the phone's text size, from how wide the same word was before and is
// now. The runner's larger size is 1.3 on Android. On iOS it is "extra extra large", which Dynamic Type
// makes 1.19 for body text.
export function textGrew(before, now) {
    return before > 0 && now >= before * 1.15;
}

// Turns the overlay that makes Android build the activity again on, then off. Each new activity's
// WebView loads a page. False when one of them loaded none, as on a device without the overlay.
export async function recreateActivity(device, proxy) {
    let loaded = true;
    for (const on of [true, false]) {
        const after = proxy.reports.length;
        device.recreate(on);
        if (!await proxy.nextReport(after, 60)) loaded = false;
    }
    return loaded;
}

// These start the app again, which clears its history.
const starts = (step) => step.restart || step.relaunch || step.installOver || step.cold || step.rtl !== undefined;

// The steps that bring a relaunched app, with its server up, back to where the step at `index` found
// it: the pages visited since the app last started, for their history, and then every step from the
// last visit on, such as the clicks and taps that led to a page below it. `skips` says which steps
// the platform leaves out. A form saves to the app's database, so it isn't sent twice, and then
// only the visits are left. The chrome app has no database: no step of its plan runs SQL.
export function stepsBefore(plan, index, skips = () => false) {
    const mode = (steps) => steps.findLast((step) => step.server)?.server ?? 'up';
    const taken = plan.slice(0, index).filter((step) => !skips(step));
    const start = Math.max(taken.findLastIndex(starts), 0);
    const visits = (steps) => steps.filter((step) => step.visit).map(({ visit }) => ({ visit }));
    // A step that visits a page or starts the app needs nothing from the page before it.
    if (plan[index].visit || starts(plan[index])) return [...visits(taken.slice(start)), { server: mode(taken) }];

    const from = Math.max(taken.findLastIndex((step) => step.visit || starts(step)), 0);
    const since = taken.slice(from);
    if (since.some((step) => step.fill || step.nativeFill) && plan.some((step) => step.sql !== undefined || step.query !== undefined)) {
        return [...visits(taken.slice(start)), { server: mode(taken) }];
    }
    // The screenshots are taken already.
    return [...visits(taken.slice(start, from)), { server: mode(taken.slice(0, from)) }, ...since.map(({ screen, ...step }) => step)];
}
