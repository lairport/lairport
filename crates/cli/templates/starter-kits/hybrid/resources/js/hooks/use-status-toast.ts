import { usePage } from '@inertiajs/react';
import { useEffect, useRef } from 'react';
import { toast } from '@ui-sdk/react/toast';

/**
 * Shows the message a handler flashed with `.with("status", ...)`, such as "Profile saved.", as a
 * toast. The app layout calls it; the auth pages and native screens show their status inline.
 * Each visit is a new page, so the same message saved twice shows twice.
 */
export function useStatusToast(): void {
    const page = usePage();
    const shown = useRef<typeof page | null>(null);

    useEffect(() => {
        if (shown.current === page) {
            return;
        }

        shown.current = page;

        // In the app, a native screen that draws this page shows the message itself.
        if (page.props.status && document.documentElement.dataset.lairportScreen !== page.url) {
            toast.success(page.props.status);
        }
    }, [page]);
}
