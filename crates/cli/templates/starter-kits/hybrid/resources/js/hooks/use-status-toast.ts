import { usePage } from '@inertiajs/react';
import { useEffect, useRef } from 'react';
import { toast } from '@ui-sdk/react/toast';

/**
 * Shows the message a handler flashed with `.with("status", ...)`, such as "Profile saved.", as a
 * toast. The app layout calls it; the auth pages show their status inline. Each visit is a new
 * page, so the same message saved twice shows twice.
 */
export function useStatusToast(): void {
    const page = usePage();
    const shown = useRef<typeof page | null>(null);

    useEffect(() => {
        if (shown.current === page) {
            return;
        }

        shown.current = page;

        if (page.props.status) {
            toast.success(page.props.status);
        }
    }, [page]);
}
