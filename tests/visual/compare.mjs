// Compares a screenshot with its reference image. Both are scaled to WIDTH pixels wide first, so
// references stay small and a difference of a pixel or two in the device's rendering doesn't count.
import { copyFileSync, existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import pixelmatch from 'pixelmatch';
import { PNG } from 'pngjs';
import sharp from 'sharp';

export const WIDTH = 400;
// A screen fails when more than this share of its pixels differ from the reference.
export const TOLERANCE = 0.005;

// Writes <name>.png (the scaled screenshot) to out, with <name>.reference.png and <name>.diff.png
// when a reference exists, and returns the screen's status and the share of pixels that differ.
// A screen with system UI that redraws a little differently each run, such as the keyboard, can
// pass its own tolerance.
export async function compare(raw, reference, out, name, tolerance = TOLERANCE) {
    const actual = await sharp(raw).resize({ width: WIDTH }).flatten({ background: '#000' }).png().toBuffer();
    writeFileSync(join(out, `${name}.png`), actual);
    if (!existsSync(reference)) return { status: 'new' };
    copyFileSync(reference, join(out, `${name}.reference.png`));

    const a = PNG.sync.read(actual);
    const b = PNG.sync.read(readFileSync(reference));
    if (a.width !== b.width || a.height !== b.height) {
        // A new screen shape, such as a different simulator: show both, and fail.
        return { status: 'fail', share: 1, message: `The screenshot is ${a.width}×${a.height}, and the reference ${b.width}×${b.height}.` };
    }
    const diff = new PNG({ width: a.width, height: a.height });
    const changed = pixelmatch(a.data, b.data, diff.data, a.width, a.height, {
        threshold: 0.1,
        alpha: 0.15,
        diffColor: [255, 107, 74],
        diffColorAlt: [95, 211, 160],
        aaColor: [255, 181, 71],
    });
    writeFileSync(join(out, `${name}.diff.png`), PNG.sync.write(diff));
    const share = changed / (a.width * a.height);
    return { status: share > tolerance ? 'fail' : 'pass', share };
}

// The color in the middle of a screenshot, such as `#2563eb`.
export async function middleColor(raw) {
    const { width, height } = await sharp(raw).metadata();
    const pixel = await sharp(raw).extract({ left: width >> 1, top: height >> 1, width: 1, height: 1 }).removeAlpha().raw().toBuffer();
    return `#${pixel.subarray(0, 3).toString('hex')}`;
}
