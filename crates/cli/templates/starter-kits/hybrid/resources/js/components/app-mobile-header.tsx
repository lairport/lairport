import { Link } from '@inertiajs/react';
import { ChevronLeft } from 'lucide-react';
import type { BreadcrumbItem } from '@/types';

/**
 * The page's header in the app, until the app draws a native one: the page's title, and a back
 * button on pages below a tab's root, which are pages with more than one breadcrumb.
 */
export function AppMobileHeader({ breadcrumbs = [] }: { breadcrumbs?: BreadcrumbItem[] }) {
    const current = breadcrumbs.at(-1);
    const parent = breadcrumbs.at(-2);

    return (
        <header className="sticky top-0 z-10 grid h-12 shrink-0 grid-cols-[1fr_auto_1fr] items-center border-b border-sidebar-border/50 bg-background/95 px-2 backdrop-blur">
            <div>
                {parent && (
                    <Link
                        href={parent.href}
                        className="inline-flex h-11 items-center gap-1 px-2 text-sm font-medium text-primary"
                    >
                        <ChevronLeft className="size-5" />
                        {parent.title}
                    </Link>
                )}
            </div>
            <h1 className="truncate text-base font-semibold">{current?.title}</h1>
            <div />
        </header>
    );
}
