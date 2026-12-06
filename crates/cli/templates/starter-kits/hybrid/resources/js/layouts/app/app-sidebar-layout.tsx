import { useNativeChrome } from '@lairport/core/react';
import { AppContent } from '@/components/app-content';
import { AppMobileHeader } from '@/components/app-mobile-header';
import { AppShell } from '@/components/app-shell';
import { AppSidebar } from '@/components/app-sidebar';
import { AppSidebarHeader } from '@/components/app-sidebar-header';
import type { AppLayoutProps } from '@/types';

export default function AppSidebarLayout({
    children,
    breadcrumbs = [],
}: AppLayoutProps) {
    const chrome = useNativeChrome();

    // In the app, the native tab bar from lairport.toml takes the sidebar's place.
    if (chrome.tabs) {
        return (
            <div className="flex min-h-svh flex-col bg-background">
                {!chrome.header && <AppMobileHeader breadcrumbs={breadcrumbs} />}
                <main className="flex flex-1 flex-col">{children}</main>
            </div>
        );
    }

    return (
        <AppShell variant="sidebar">
            <AppSidebar />
            <AppContent variant="sidebar" className="min-w-0 overflow-x-clip">
                <AppSidebarHeader breadcrumbs={breadcrumbs} />
                {children}
            </AppContent>
        </AppShell>
    );
}
