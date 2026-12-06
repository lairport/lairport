// Runs inside the app's WebView, added to every page by the proxy of `lairport verify` and of the
// screenshot check in tests/visual. It takes one command at a time (visit a page, fill and submit a
// form, inspect it) and reports when the page has settled, so the screenshot shows the finished page.
(() => {
    if (window.__lairportCheck) return;
    window.__lairportCheck = true;

    // The page's JavaScript errors, for `inspect`.
    const errors = [];
    addEventListener('error', (event) => errors.push(String(event.error?.stack ?? event.message)));
    addEventListener('unhandledrejection', (event) => errors.push(`Unhandled rejection: ${event.reason?.stack ?? event.reason}`));
    const consoleError = console.error;
    console.error = (...args) => {
        errors.push(args.map((arg) => (arg instanceof Error ? arg.stack : String(arg))).join(' '));
        consoleError.apply(console, args);
    };

    const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
    // A covered window gets no frames on macOS, so a frame waits at most 100 ms.
    const frame = () => Promise.race([new Promise((done) => requestAnimationFrame(() => done())), sleep(100)]);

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
        await report({
            type: 'ready',
            id,
            path: location.pathname,
            search: location.search,
            origin: location.origin,
            title: document.title,
            dark: document.documentElement.classList.contains('dark'),
        });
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
        if (command.type === 'click') {
            const target = [...document.querySelectorAll('button, a, [role="button"]')].find((el) => el.textContent.trim() === command.text);
            if (!target) return report({ type: 'error', id: command.id, message: `No button named ${command.text} on ${location.pathname}.` });
            target.click();
            return ready(command.id);
        }
        if (command.type === 'fill') {
            let form = null;
            for (const [name, value] of Object.entries(command.fields)) {
                // The last match, so a field in an open dialog wins over one in the page behind it.
                const input = [...document.querySelectorAll(`[name="${name}"]`)].at(-1);
                if (!input) return report({ type: 'error', id: command.id, message: `No field named ${name} on ${location.pathname}.` });
                setValue(input, value);
                form ??= input.closest('form');
            }
            const before = location.pathname;
            // Inside a form, a <button> without a type submits it too, after any marked as submit.
            const scope = form ?? document;
            const buttons = [...scope.querySelectorAll('[type="submit"]'), ...(form ? form.querySelectorAll('button:not([type])') : [])];
            const button = command.submit ? buttons.find((el) => el.textContent.trim() === command.submit) : buttons[0];
            if (button) button.click();
            else form?.requestSubmit();
            // A form that stays on its page, such as a profile save, gets a few seconds to save.
            const wait = command.stay ? 3000 : 20000;
            for (let waited = 0; waited < wait && location.pathname === before; waited += 250) await sleep(250);
            return ready(command.id);
        }
        if (command.type === 'invoke') {
            // Calls a native command the way a page's own script would.
            const ipc = window.__TAURI_INTERNALS__;
            if (!ipc) return report({ type: 'invoked', id: command.id, ok: false, message: 'no native bridge on this page' });
            return ipc.invoke(command.command).then(
                (value) => report({ type: 'invoked', id: command.id, ok: true, message: JSON.stringify(value) }),
                (error) => report({ type: 'invoked', id: command.id, ok: false, message: String(error) }),
            );
        }
        if (command.type === 'measure') {
            // The safe areas and viewport, in CSS pixels, as a page laid out with them sees them.
            const probe = document.createElement('div');
            probe.style.cssText = 'position:fixed;top:0;left:0;width:0;height:100vh;visibility:hidden;' +
                'padding:env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) env(safe-area-inset-left)';
            document.body.appendChild(probe);
            const style = getComputedStyle(probe);
            const field = document.activeElement?.getBoundingClientRect();
            const measured = {
                vh: parseFloat(style.height),
                innerHeight,
                visualHeight: Math.round(visualViewport?.height ?? innerHeight),
                top: parseFloat(style.paddingTop),
                bottom: parseFloat(style.paddingBottom),
                focused: document.activeElement?.tagName ?? null,
                focusedBottom: field ? Math.round(field.bottom) : null,
            };
            probe.remove();
            return report({ type: 'measured', id: command.id, message: JSON.stringify(measured) });
        }
        if (command.type === 'inspect') {
            // What `lairport verify` checks on each page.
            const element = document.querySelector('[data-page]');
            let props = null;
            try {
                props = JSON.parse(element?.tagName === 'SCRIPT' ? element.textContent : element?.dataset.page ?? 'null')?.props ?? null;
            } catch {}
            const inspected = {
                errors: errors.slice(0, 20),
                title: document.title,
                overflowX: document.documentElement.scrollWidth > innerWidth + 1,
                inertia: Boolean(element),
                nativeProp: props?.native ?? props?.mobile ?? undefined,
                nativeBridge: Boolean(window.__TAURI_INTERNALS__),
            };
            return report({ type: 'inspected', id: command.id, message: JSON.stringify(inspected) });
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
