import { useNativeChrome } from '@lairport/core/react';
import { AppContent } from '@/components/app-content';
import { AppHeader } from '@/components/app-header';
import { AppMobileHeader } from '@/components/app-mobile-header';
import { AppShell } from '@/components/app-shell';
import type { AppLayoutProps } from '@/types';

export default function AppHeaderLayout({
    children,
    breadcrumbs,
}: AppLayoutProps) {
    const chrome = useNativeChrome();

    // In the app, the native tab bar from lairport.toml takes the header's navigation's place.
    if (chrome.tabs) {
        return (
            <div className="flex min-h-svh flex-col bg-background">
                {!chrome.header && <AppMobileHeader breadcrumbs={breadcrumbs} />}
                <main className="flex flex-1 flex-col">{children}</main>
            </div>
        );
    }

    return (
        <AppShell variant="header">
            <AppHeader breadcrumbs={breadcrumbs} />
            <AppContent variant="header">{children}</AppContent>
        </AppShell>
    );
}
