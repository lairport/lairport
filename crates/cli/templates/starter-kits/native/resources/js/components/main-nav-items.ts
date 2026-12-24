import { LayoutGrid, StickyNote } from 'lucide-react';
import type { NavItem } from '@/types';

/** The links in the sidebar. Add your own pages here. */
export const mainNavItems: NavItem[] = [
    {
        title: 'Dashboard',
        href: '/dashboard',
        icon: LayoutGrid,
    },
    {
        title: 'Notes',
        href: '/notes',
        icon: StickyNote,
    },
];
