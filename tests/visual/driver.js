// Runs inside the app's WebView, added to every page by the check's proxy. It takes one command at
// a time from the check (visit a page, fill and submit a form) and tells the check when the page
// has settled, so the screenshot shows the finished page.
(() => {
    if (window.__lairportCheck) return;
    window.__lairportCheck = true;

    const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
    const frame = () => new Promise((done) => requestAnimationFrame(() => done()));

    // No caret, transitions, or animations: they would make two screenshots of one page differ.
    const style = document.createElement('style');
    style.textContent = '*, *::before, *::after { caret-color: transparent !important; transition: none !important; animation: none !important; }';
    document.documentElement.appendChild(style);

    async function settle() {
        if (document.readyState !== 'complete') await new Promise((done) => addEventListener('load', done, { once: true }));
        await document.fonts?.ready;
        // Let React and Inertia finish rendering, and the native header read the new title.
        let path = location.pathname;
        for (let quiet = 0; quiet < 3; ) {
            await sleep(400);
            quiet = location.pathname === path ? quiet + 1 : 0;
            path = location.pathname;
        }
        document.activeElement?.blur?.();
        await frame();
        await frame();
    }

    // Each page load gets its own token, so a command never goes to a page that is going away.
    const page = Math.random().toString(36).slice(2);

    async function report(body) {
        await fetch('/__lairport/report', { method: 'POST', body: JSON.stringify({ ...body, page }) }).catch(() => {});
    }

    async function ready(id) {
        await settle();
        await report({ type: 'ready', id, path: location.pathname, title: document.title, dark: document.documentElement.classList.contains('dark') });
    }

    function setValue(input, value) {
        const setter = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(input), 'value')?.set;
        setter ? setter.call(input, value) : (input.value = value);
        input.dispatchEvent(new Event('input', { bubbles: true }));
        input.dispatchEvent(new Event('change', { bubbles: true }));
    }

    async function run(command) {
        if (command.type === 'visit') {
            // A full load, so every screenshot starts from the same state.
            location.assign(command.path);
            return 'leaving';
        }
        if (command.type === 'fill') {
            for (const [name, value] of Object.entries(command.fields)) {
                const input = document.querySelector(`[name="${name}"]`);
                if (!input) return report({ type: 'error', id: command.id, message: `No field named ${name} on ${location.pathname}.` });
                setValue(input, value);
            }
            const before = location.pathname;
            document.querySelector('form button[type="submit"], form [type="submit"]')?.click();
            for (let waited = 0; waited < 20000 && location.pathname === before; waited += 250) await sleep(250);
            return ready(command.id);
        }
        report({ type: 'error', id: command.id, message: `Unknown command ${command.type}.` });
    }

    // The check holds each request open until it has a command, or answers 204 after a while.
    async function poll() {
        for (;;) {
            try {
                const response = await fetch(`/__lairport/next?page=${page}`, { cache: 'no-store' });
                if (response.status === 200) {
                    const command = await response.json();
                    const outcome = await run(command).catch((error) => report({ type: 'error', id: command.id, message: String(error) }));
                    if (outcome === 'leaving') return;
                }
            } catch {
                await sleep(500);
            }
        }
    }

    ready().then(poll);
})();
