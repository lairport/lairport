// Decides what a failed Inertia visit does, once the visit's own callbacks and the page's listeners
// have run, so any of them can stop it.
(() => {
    const texts = {
        offline: "Couldn't reach the server. Your changes are still here, so try again.",
        failed: 'Something went wrong on the server. Your changes are still here, so try again.',
        slow: 'Still sending. Keep this page open.',
    };
    // The same texts in the phone's language, by the English text.
    const translations = TRANSLATIONS;

    // Goes to the offline page, which returns to `url` once the server answers.
    const leave = (url, reason) => {
        const to = encodeURIComponent(new URL(url, location.href).href);
        location.href = `OFFLINE_PAGE?to=${to}&reason=${reason}`;
    };

    // The desktop has no native toast, so `@lairport/core` shows the message in the page there.
    const toast = (text) => {
        const message = translations[text] ?? text;
        const inPage = () => window.__lairportToast?.(message);
        const app = window.__TAURI_INTERNALS__;
        if (app) app.invoke('plugin:lairport|toast', { message, duration: 'long' }).catch(inPage);
        else inPage();
    };

    // A form stays on screen with what was typed into it. `status` is 0 without a connection.
    const formFailed = (visit, status) => {
        const detail = { url: new URL(visit.url, location.href).href, method: visit.method, status };
        const failed = new CustomEvent('lairport:form-failed', { cancelable: true, detail });
        if (window.dispatchEvent(failed)) toast(status === 0 ? texts.offline : texts.failed);
    };

    // Inertia hands the callbacks of a visit on to the visit it redirects to, so each keeps the
    // app's own callback, never one of these.
    const own = new WeakMap();
    const wrap = (visit, name, around) => {
        const callback = own.get(visit[name]) ?? visit[name];
        const wrapped = (...args) => around(() => callback?.(...args), ...args);
        own.set(wrapped, callback);
        visit[name] = wrapped;
    };

    // Listens once, after every listener the page has for this event.
    const last = (type, act) => document.addEventListener(type, (event) => {
        if (!event.defaultPrevented) act(event);
    }, { once: true });

    // Inertia sends the document event right after the callback.
    const after = (visit, name, type, act) => wrap(visit, name, (callback, detail) => {
        const answer = callback();
        if (answer !== false) last(type, (event) => act(event, detail));
        return answer;
    });

    // Without Inertia's header the answer comes from a proxy, such as during a deploy.
    const fromProxy = ({ status, headers }) => [502, 503, 504].includes(status) && headers['x-inertia'] === undefined;

    // A link can wait for a prefetch of its page. Inertia then never starts the link's own visit.
    let waiting = null;
    document.addEventListener('inertia:before', (event) => {
        const { visit } = event.detail;
        if (!visit.async && !visit.prefetch) waiting = event;
    });
    document.addEventListener('inertia:navigate', () => { waiting = null; });
    const waitingPage = () => {
        const visit = waiting?.defaultPrevented === false ? waiting.detail.visit : null;
        return visit?.method.toLowerCase() === 'get' ? visit.url.href : null;
    };
    // That visit has no callbacks to wrap. The window hears the event before the document does.
    window.addEventListener('inertia:httpException', ({ detail }) => {
        const url = waitingPage();
        if (url === null || !fromProxy(detail.response)) return;
        last('inertia:httpException', (event) => {
            event.preventDefault();
            leave(url, 'busy');
        });
    }, true);

    document.addEventListener('inertia:start', (event) => {
        const { visit } = event.detail;
        const { prefetch } = visit;
        const method = visit.method.toLowerCase();
        const background = ['get', 'query'].includes(method) && (visit.async || prefetch);
        const page = method === 'get' && !background;
        if (visit.id === waiting?.detail.visit.id) waiting = null;

        if (prefetch) {
            after(visit, 'onNetworkError', 'inertia:networkError', (event) => {
                if (waitingPage() !== visit.url.href) return;
                event.preventDefault();
                leave(visit.url, 'offline');
            });
            return;
        }

        after(visit, 'onNetworkError', 'inertia:networkError', (event, error) => {
            // Inertia also ends here when the code of the next page fails to load. A full load of
            // that page helps, but a form has been sent by then.
            if (!page && error.code !== 'ERR_NETWORK') return;
            event.preventDefault();
            if (page) leave(visit.url, 'offline');
            else if (!background) formFailed(visit, 0);
        });

        after(visit, 'onHttpException', 'inertia:httpException', (event, response) => {
            const { status } = response;
            if (status < 500 || (page && !fromProxy(response))) return;
            event.preventDefault();
            if (page) leave(visit.url, 'busy');
            else if (background) console.error(`A background refresh of ${visit.url} failed with status ${status}.`);
            else formFailed(visit, status);
        });

        if (!page && !background) {
            // The server may have run the form already, so nothing is cancelled.
            const slow = setTimeout(() => toast(texts.slow), 10000);
            wrap(visit, 'onFinish', (callback) => {
                clearTimeout(slow);
                return callback();
            });
        }
    });
})();
