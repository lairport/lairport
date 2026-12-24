import '../css/app.css';
import { createInertiaApp, router } from '@inertiajs/react';
import { createRoot } from 'react-dom/client';
import { ErrorBoundary, ErrorScreen } from '@/components/error-boundary';
import { Toaster } from '@/components/ui/sonner';
import { initializeTheme } from '@/hooks/use-appearance';
import AppLayout from '@/layouts/app-layout';
import AuthLayout from '@/layouts/auth-layout';
import SettingsLayout from '@/layouts/settings/layout';

void createInertiaApp({
    serverHead: true,
    layout: (name) => {
        switch (true) {
            case name === 'Welcome' || name === 'Error':
                return null;
            case name.startsWith('auth/'):
                return AuthLayout;
            case name.startsWith('settings/'):
                return [AppLayout, SettingsLayout];
            default:
                return AppLayout;
        }
    },
    strictMode: true,
    withApp(app) {
        return (
            <ErrorBoundary>
                {app}
                <Toaster />
            </ErrorBoundary>
        );
    },
    progress: {
        color: '#4B5563',
    },
}).catch((error: unknown) => {
    // The first page didn't load, so there is no app yet for the error boundary to be in.
    if (!reloading) {
        console.error(error);
        createRoot(document.getElementById('app')!).render(<ErrorScreen />);
        // Inertia never started, so a tab tap loads its page in full.
        router.on('before', (event) => {
            event.preventDefault();
            location.assign(event.detail.visit.url);
        });
    }
});

// After a deploy, an open page can ask for a script that is gone. Load the page once for the new
// ones, and show the error screen when that didn't help.
let reloading = false;
// The page a visit opens. Inertia changes the address only once that page's script has loaded.
let opening: string | null = null;

router.on('before', (event) => {
    const { visit } = event.detail;

    if (!visit.async) {
        opening = visit.method === 'get' ? visit.url.href : null;
    }
});
router.on('finish', () => (opening = null));
// The page is loading already, so the app's own page script mustn't load it a second time.
router.on('networkError', (event) => {
    if (reloading) {
        event.preventDefault();
    }
});

function reloadOnce(): boolean {
    try {
        if (Date.now() - Number(sessionStorage.getItem('reloaded_at')) < 60_000) {
            return false;
        }

        sessionStorage.setItem('reloaded_at', String(Date.now()));
    } catch {
        return false;
    }

    if (opening) {
        location.assign(opening);
    } else {
        location.reload();
    }

    return true;
}

if (typeof window !== 'undefined') {
    window.addEventListener('vite:preloadError', (event) => {
        reloading ||= reloadOnce();

        if (reloading) {
            event.preventDefault();
        }
    });
}

// Back shows a page the way the user left it. After a form, such as one that deleted a note, that
// page can be out of date, so ask the server for it again. The native screens draw the new one too.
let lastForm = Date.now();

router.on('start', (event) => {
    if (event.detail.visit.method !== 'get') {
        lastForm = Date.now();
    }
});
router.on('success', () => router.remember(lastForm, 'last_form'));
router.on('navigate', (event) => {
    const { page, type } = event.detail;

    if (type !== 'history') {
        router.remember(lastForm, 'last_form');
    } else if (router.restore('last_form') !== lastForm) {
        // A list with more rows than its first page starts again at its top.
        router.reload({ reset: Object.keys(page.scrollProps ?? {}) });
    }
});

// This will set light / dark mode on load...
initializeTheme();

if (import.meta.env.DEV && typeof document !== 'undefined') {
    document.addEventListener('laravel:restarted', (event) => {
        event.preventDefault();
        router.reload();
    });
}
