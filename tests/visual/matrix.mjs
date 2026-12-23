// Which kits the Starter kits workflow runs, and where. The workflow's first job prints these
// lists: its screens job runs the first one, and the report names every pair of the second that
// has no result.
//
//   node tests/visual/matrix.mjs push refs/heads/dev              # the screens job's matrix
//   node tests/visual/matrix.mjs push refs/heads/dev --expected   # those, the cloud build and the deployed server
//   node tests/visual/matrix.mjs schedule refs/heads/main '0 7 * * *'
import { parseArgs } from 'node:util';

const NIGHTLY = '0 7 * * *';

// Pinned by version, so GitHub moving `latest` can't break a release. These are the images that the
// reference screenshots pass on; move one by hand, once a run passes.
const LINUX = 'ubuntu-26.04';
const MACOS = 'macos-26';
const WINDOWS = 'windows-2025';

const android = (kit) => ({ kit, platform: 'android', name: 'Android emulator', os: LINUX });
const ios = (kit) => ({ kit, platform: 'ios', name: 'iOS simulator', os: MACOS });

const nightly = [
    android('hybrid'),
    android('native'),
    android('huis'),
    android('dont-text-them'),
    ios('hybrid'),
    ios('native'),
    { kit: 'hybrid', platform: 'desktop-linux', name: 'Linux desktop', os: LINUX },
];
const everything = [
    ...nightly,
    { kit: 'hybrid', platform: 'desktop-macos', name: 'macOS desktop', os: MACOS },
    { kit: 'hybrid', platform: 'desktop-windows', name: 'Windows desktop', os: WINDOWS },
];

// The cloud build and the deployed server need this repository's cloud account: on each push to
// dev, in main's weekly run, and by hand on either branch.
function usesCloud(event, ref, schedule, repository) {
    if (repository !== 'lairport/lairport') return false;
    if (event === 'schedule') return schedule !== NIGHTLY;
    if (event === 'push') return ref === 'refs/heads/dev';
    return event === 'workflow_dispatch' && ['refs/heads/main', 'refs/heads/dev'].includes(ref);
}

const { values: args, positionals } = parseArgs({ allowPositionals: true, options: { expected: { type: 'boolean' } } });
const [event, ref, schedule] = positionals;
if (!event || !ref) {
    console.error('Usage: node tests/visual/matrix.mjs <event> <ref> [schedule] [--expected]');
    process.exit(2);
}

const screens = event === 'schedule' && schedule === NIGHTLY ? nightly : everything;
const cloud = usesCloud(event, ref, schedule, process.env.GITHUB_REPOSITORY ?? 'lairport/lairport')
    ? [
          { kit: 'hybrid', platform: 'android-cloud', name: 'Android cloud build', os: LINUX },
          { kit: 'hybrid', platform: 'android-server', name: 'Android, deployed server', os: LINUX },
      ]
    : [];
console.log(JSON.stringify(args.expected ? [...screens, ...cloud] : screens));
