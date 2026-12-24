import { useNativeChrome } from '@lairport/core/react';
import { AppContent } from '@/components/app-content';
import { AppMobileHeader } from '@/components/app-mobile-header';
import { AppShell } from '@/components/app-shell';
import { AppSidebar } from '@/components/app-sidebar';
import { AppSidebarHeader } from '@/components/app-sidebar-header';
import { usePhoneApp } from '@/hooks/use-phone-app';
import type { AppLayoutProps } from '@/types';

export default function AppSidebarLayout({
    children,
    breadcrumbs = [],
}: AppLayoutProps) {
    const phone = usePhoneApp();
    const chrome = useNativeChrome();

    // On a phone, the app's own header and tab bar take the sidebar's place, on every page. Where
    // lairport.toml turns the header off, the page brings a small one with a way back.
    if (phone) {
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
