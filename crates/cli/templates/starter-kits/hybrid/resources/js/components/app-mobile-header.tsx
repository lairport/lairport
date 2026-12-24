import { Link } from '@inertiajs/react';
import { ChevronLeft } from 'lucide-react';
import { useCurrentUrl } from '@/hooks/use-current-url';
import type { BreadcrumbItem } from '@/types';

const dashboard: BreadcrumbItem = { title: 'Dashboard', href: '/dashboard' };

/**
 * The page's header in the phone app, where the app draws no native one: the page's title, and a
 * link back to the breadcrumb above it. A page without one goes back to the dashboard.
 */
export function AppMobileHeader({ breadcrumbs = [] }: { breadcrumbs?: BreadcrumbItem[] }) {
    const { isCurrentUrl } = useCurrentUrl();
    const current = breadcrumbs.at(-1);
    const parent =
        breadcrumbs.at(-2) ??
        (isCurrentUrl(dashboard.href) ? undefined : dashboard);

    return (
        <header className="sticky top-0 z-10 grid min-h-12 shrink-0 grid-cols-[1fr_auto_1fr] items-center border-b border-sidebar-border/50 bg-background/95 px-2 backdrop-blur">
            <div>
                {parent && (
                    <Link
                        href={parent.href}
                        className="inline-flex min-h-11 items-center gap-1 px-2 text-sm font-medium text-primary"
                    >
                        <ChevronLeft className="size-5" />
                        {parent.title}
                    </Link>
                )}
            </div>
            <h1 className="text-center text-base font-semibold wrap-anywhere">{current?.title}</h1>
            <div />
        </header>
    );
}
