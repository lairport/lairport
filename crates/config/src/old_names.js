// Lets a page with `@lairport/core` 0.13 or older use this app's plugins. That script knows them by
// their key, such as `sqlite`, and the app by `lairport-sqlite`.
// Tauri appends this to a script of its own that ends without a semicolon.
;(() => {
    const plugins = OLD_NAMES;
    // These refused with only a text then, and their object now would read as `[object Object]`.
    const refusedWithText = ['browser', 'camera', 'microphone', 'share'];
    const internals = window.__TAURI_INTERNALS__;
    if (!internals || 'invoke' in internals) return;

    const answering = (invoke) => (command, ...rest) => {
        const [, key, name] = /^plugin:([^|]+)\|(.*)$/.exec(command) ?? [];
        if (!plugins.includes(key)) return invoke(command, ...rest);
        const answer = invoke(`plugin:lairport-${key}|${name}`, ...rest);
        if (!refusedWithText.includes(key)) return answer;
        return answer.catch((error) => { throw error?.message ?? error; });
    };

    // Tauri's next script defines `invoke` for good, so it is wrapped as it is defined.
    const define = Object.defineProperty;
    Object.defineProperty = (target, name, property) => {
        if (target !== internals || name !== 'invoke') return define(target, name, property);
        Object.defineProperty = define;
        return define(target, name, { ...property, value: answering(property.value) });
    };
})();
