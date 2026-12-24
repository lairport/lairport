import { router } from '@inertiajs/react';
import { Component, type ErrorInfo, type ReactNode } from 'react';
import { Button } from '@/components/ui/button';

interface ErrorScreenProps {
    title?: string;
    description?: string;
}

/** An error with a way out: an app has no reload button and no address bar. */
export function ErrorScreen({
    title = 'Something went wrong',
    description = 'Try again, or go back to the home page.',
}: ErrorScreenProps) {
    return (
        <main className="flex min-h-svh flex-col items-center justify-center gap-6 bg-background p-6 text-center">
            <div role="alert" className="space-y-2">
                <h1 className="text-xl font-medium">{title}</h1>
                <p className="text-sm text-muted-foreground">{description}</p>
            </div>
            <div className="flex flex-wrap justify-center gap-3">
                <Button onClick={tryAgain}>Try again</Button>
                <Button variant="outline" onClick={() => location.assign('/')}>
                    Home
                </Button>
            </div>
        </main>
    );
}

// WebKit remembers a script that failed to load and doesn't ask for it again, even on a reload, so
// the page's scripts are fetched anew first.
async function tryAgain() {
    const scripts = performance.getEntriesByType('resource').map((entry) => entry.name);
    const fresh = scripts
        .filter((url) => new URL(url).pathname.endsWith('.js'))
        .map((url) => fetch(url, { cache: 'reload' }));
    await Promise.allSettled(fresh);
    location.reload();
}

/** Shows the error screen when a page throws while it renders, or when its script doesn't load. */
export class ErrorBoundary extends Component<{ children: ReactNode }, { failed: boolean }> {
    state = { failed: false };

    private failedUrl = '';
    private leaving = false;
    private stopListening: (() => void)[] = [];

    static getDerivedStateFromError() {
        return { failed: true };
    }

    componentDidMount() {
        // A tab tap or the back button opened another page. Inertia would start again at the first
        // page it showed, so load the new one in full.
        this.stopListening = [
            router.on('navigate', () => {
                if (this.state.failed && location.href !== this.failedUrl) {
                    this.leaving = false;
                    location.reload();
                }
            }),
            // Inertia doesn't fire `navigate` for a visit to the current URL, which is still the
            // previous page's after a missing script. Reloads in the background don't count.
            router.on('before', (event) => {
                this.leaving ||= this.state.failed && !event.detail.visit.async;
            }),
            router.on('success', () => {
                if (this.leaving) {
                    location.reload();
                }
            }),
        ];
        window.addEventListener('vite:preloadError', this.showMissingScript);
    }

    componentDidCatch(error: Error, info: ErrorInfo) {
        this.failedUrl = location.href;
        // Report the error to your error tracker here.
        console.error(error, info.componentStack);
    }

    componentWillUnmount() {
        this.stopListening.forEach((stop) => stop());
        window.removeEventListener('vite:preloadError', this.showMissingScript);
    }

    // app.tsx reloads the page the first time, and prevents the event when it does.
    private showMissingScript = (event: VitePreloadErrorEvent) => {
        if (!event.defaultPrevented) {
            this.failedUrl = location.href;
            this.leaving = false;
            this.setState({ failed: true });
        }
    };

    render() {
        return this.state.failed ? <ErrorScreen /> : this.props.children;
    }
}
