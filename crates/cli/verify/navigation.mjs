// How the app matches a page's path with its tabs and rules, for verify.mjs. The tab order is that
// of `Config::page_chrome`, and tests/cli.rs checks both against crates/config/tests/tabs.json.
export const segments = (path) => path.split('/').filter(Boolean);

// The values a tab's path takes from a page under it, such as { household: 'sunny-house' } for
// /{household}/lists and /sunny-house/lists/7, or null when the page isn't under it.
export function parameters(pattern, path) {
    const [want, have] = [segments(pattern), segments(path)];
    if (want.length > have.length) return null;
    const values = {};
    for (const [index, part] of want.entries()) {
        const name = /^\{(\w+)\}$/.exec(part)?.[1];
        if (name) values[name] = have[index];
        else if (part !== have[index]) return null;
    }
    return values;
}

// The index of the tab a page is under, or null: of those that match, the one with the most
// segments, then the one with the most plain segments, then the first.
export function tabOf(tabs, path) {
    const plain = (tab) => segments(tab).filter((segment) => !segment.startsWith('{')).length;
    const matching = tabs.map((_, index) => index).filter((index) => parameters(tabs[index], path));
    matching.sort((a, b) => segments(tabs[b]).length - segments(tabs[a]).length || plain(tabs[b]) - plain(tabs[a]) || a - b);
    return matching[0] ?? null;
}

// The rules with their patterns compiled. `unreadable` gets each pattern JavaScript can't read.
export function readRules(rules, unreadable) {
    return rules.map(({ patterns, properties }) => ({
        properties,
        patterns: patterns.flatMap((pattern) => {
            try {
                return [new RegExp(pattern)];
            } catch {
                unreadable(pattern);
                return [];
            }
        }),
    }));
}

// What the rules say about a page: every one that matches adds its properties.
export const ruleFor = (rules, path) =>
    Object.assign({}, ...rules.filter(({ patterns }) => patterns.some((pattern) => pattern.test(path))).map(({ properties }) => properties));
