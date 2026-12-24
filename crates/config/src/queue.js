// Keeps the form of a saved native screen on the phone, until `@lairport/core` sends it from the next
// page of the server that opens. The app calls it with the ID of the user the saved page was for, and
// hears whether it worked in `form_queued`.
window.__lairportQueue = (url, { _method, ...data }, user) => {
    const app = window.__TAURI_INTERNALS__;
    const server = new URLSearchParams(location.search).get('to');
    const address = new URL(url, server);
    if (!app || address.origin !== new URL(server).origin) return false;

    // `@lairport/core` sends a request only for its owner, whom it reads from the ID.
    const hex = (bytes) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0')).join('');
    const owner = new TextEncoder().encode(['number', 'string'].includes(typeof user) ? String(user) : '');
    if (owner.length > 100) return false;
    // `crypto.randomUUID` is missing on older phones.
    const random = crypto.getRandomValues(new Uint8Array(16));
    random[6] = (random[6] & 0x0f) | 0x40;
    random[8] = (random[8] & 0x3f) | 0x80;
    const uuid = hex(random).replace(/^(.{8})(.{4})(.{4})(.{4})/, '$1-$2-$3-$4-');

    const entry = {
        id: owner.length > 0 ? `${uuid}_${hex(owner)}` : uuid,
        // A screen's form picks its method as a Laravel form does.
        method: typeof _method === 'string' ? _method.toUpperCase() : 'POST',
        url: address.href,
        data,
    };
    const tell = (saved) => app.invoke('plugin:lairport|form_queued', { saved });
    app.invoke('plugin:lairport-offline|queue', { entry }).then(
        () => tell(true),
        (error) => {
            console.error(`The form for ${url} couldn't be saved on the phone: ${error}`);
            return tell(false);
        },
    );
    return true;
};
