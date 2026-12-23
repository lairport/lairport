/// <reference types="vite/client" />
import { describe, expect, it } from 'vitest';

// The iOS APIs that need a declared reason and are not in the list every Lairport app declares.
// https://developer.apple.com/documentation/bundleresources/describing-use-of-required-reason-api
const REQUIRED_REASON_APIS = {
    DiskSpace: /\b(volumeAvailableCapacity\w*|volumeTotalCapacity\w*|systemFreeSize|systemSize|f?statv?fs(64)?)\b/,
    ActiveKeyboards: /\bactiveInputModes\b/,
};

const sources = import.meta.glob<string>(['../*/ios/**/*.swift', '../*/src/**/*.rs'], {
    query: '?raw',
    import: 'default',
    eager: true,
});

function undeclared(file: string, source: string): string[] {
    return Object.entries(REQUIRED_REASON_APIS).flatMap(([category, api]) => {
        const name = source.match(api)?.[0];

        return name
            ? [`${file} uses ${name}. Add ${category} to the plugin's required_reasons in crates/config/src/plugins.rs, then leave the plugin out of this check.`]
            : [];
    });
}

describe('the plugins need no iOS privacy reasons beyond the ones every app declares', () => {
    it('finds the Swift and the Rust of the plugins', () => {
        expect(Object.keys(sources)).toEqual(
            expect.arrayContaining(['../camera/ios/Sources/CameraPlugin.swift', '../camera/src/lib.rs']),
        );
    });

    it.each([
        ['DiskSpace', 'statfs(path, &stats)'],
        ['DiskSpace', 'unsafe { libc::fstatvfs(file, &mut stats) }'],
        ['DiskSpace', 'url.resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey])'],
        ['DiskSpace', 'attributesOfFileSystem(forPath: path)[.systemFreeSize]'],
        ['ActiveKeyboards', 'UITextInputMode.activeInputModes.count'],
    ])('knows %s in `%s`', (category, line) => {
        expect(undeclared('Plugin.swift', line)).toEqual([expect.stringContaining(`Add ${category} to`)]);
    });

    it('uses none of them', () => {
        expect(Object.entries(sources).flatMap(([file, source]) => undeclared(file, source))).toEqual([]);
    });
});
