// Which kits the Starter kits workflow runs, and where. The workflow's first job prints these
// lists: its screens job runs the first one, and the report names every pair of the second that
// has no result.
//
//   node tests/visual/matrix.mjs push refs/heads/dev              # the screens job's matrix
//   node tests/visual/matrix.mjs push refs/heads/dev --expected   # those, the upgraded app, the cloud build and the deployed server
//   node tests/visual/matrix.mjs schedule refs/heads/main '0 7 * * *'
//   node tests/visual/matrix.mjs workflow_dispatch refs/heads/dev --ios-runtime 16.4   # only that iOS
import { parseArgs } from 'node:util';

const NIGHTLY = '0 7 * * *';

// Pinned by version, so GitHub moving `latest` can't break a release. These are the images that the
// reference screenshots pass on; move one by hand, once a run passes.
const LINUX = 'ubuntu-26.04';
const MACOS = 'macos-26';
const WINDOWS = 'windows-2025';

const android = (kit) => ({ kit, platform: 'android', name: 'Android emulator', os: LINUX });
const ios = (kit) => ({ kit, platform: 'ios', name: 'iOS simulator', os: MACOS });
const ipad = (kit) => ({ ...ios(kit), platform: 'ios-ipad', name: 'iOS simulator, iPad' });

// `chrome` is tests/visual/chrome, for what the app draws around a page and a server that goes away.
const nightly = [
    android('hybrid'),
    android('native'),
    android('chrome'),
    android('huis'),
    android('dont-text-them'),
    ios('hybrid'),
    ios('native'),
    { kit: 'hybrid', platform: 'desktop-linux', name: 'Linux desktop', os: LINUX },
];
const everything = [
    ...nightly,
    ios('chrome'),
    { kit: 'chrome', platform: 'desktop-linux', name: 'Linux desktop', os: LINUX },
    ipad('hybrid'),
    ipad('chrome'),
    { kit: 'hybrid', platform: 'desktop-macos', name: 'macOS desktop', os: MACOS },
    { kit: 'hybrid', platform: 'desktop-windows', name: 'Windows desktop', os: WINDOWS },
];

// The upgrade job's app, made with the last release. Each push and the weekly run have
// it, and the nightly doesn't.
const upgraded = [
    { kit: 'hybrid', platform: 'android-previous', name: "Android, the last release's app", os: LINUX },
    { kit: 'hybrid', platform: 'android-upgrade', name: 'Android, upgraded from the last release', os: LINUX },
];

// The cloud build and the deployed server need this repository's cloud account: on each push to
// dev, in main's weekly run, and by hand on either branch.
function usesCloud(event, ref, schedule, repository) {
    if (repository !== 'lairport/lairport') return false;
    if (event === 'schedule') return schedule !== NIGHTLY;
    if (event === 'push') return ref === 'refs/heads/dev';
    return event === 'workflow_dispatch' && ['refs/heads/main', 'refs/heads/dev'].includes(ref);
}

const { values: args, positionals } = parseArgs({ allowPositionals: true, options: { expected: { type: 'boolean' }, 'ios-runtime': { type: 'string' } } });
const [event, ref, schedule] = positionals;
if (!event || !ref) {
    console.error('Usage: node tests/visual/matrix.mjs <event> <ref> [schedule] [--expected] [--ios-runtime <version>]');
    process.exit(2);
}
// The workflow passes an empty one unless a run by hand asks for it.
const runtime = args['ios-runtime'];
if (runtime && !/^\d+(\.\d+)+$/.test(runtime)) {
    console.error(`${runtime} is not an iOS version. Use one such as 16.4.`);
    process.exit(2);
}

// An older iOS draws the pages differently, so its results have a name of their own.
const older = (kit) => ({ ...ios(kit), platform: `ios-${runtime}`, name: `iOS ${runtime} simulator` });
const isNightly = event === 'schedule' && schedule === NIGHTLY;
const screens = runtime ? [older('hybrid'), older('native')] : isNightly ? nightly : everything;
const upgrade = runtime || isNightly ? [] : upgraded;
const cloud = !runtime && usesCloud(event, ref, schedule, process.env.GITHUB_REPOSITORY ?? 'lairport/lairport')
    ? [
          { kit: 'hybrid', platform: 'android-cloud', name: 'Android cloud build', os: LINUX },
          { kit: 'hybrid', platform: 'android-server', name: 'Android, deployed server', os: LINUX },
      ]
    : [];
console.log(JSON.stringify(args.expected ? [...screens, ...upgrade, ...cloud] : screens));
