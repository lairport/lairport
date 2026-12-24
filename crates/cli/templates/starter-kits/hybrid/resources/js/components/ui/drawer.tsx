import * as DrawerPrimitive from '@ui-sdk/react/drawer';
import * as React from 'react';

import { cn } from '@/lib/utils';

// A drawer that slides up from the bottom, as a phone's sheets do. On a phone it follows your
// finger, so its content takes no `fixed bottom-0` or transitions: the drawer places it itself.
// Put long content in DrawerBody, which scrolls.

const Drawer = (props: Omit<React.ComponentProps<typeof DrawerPrimitive.Drawer>, 'side'>) => (
    <DrawerPrimitive.Drawer side="bottom" {...props} />
);

const DrawerTrigger = DrawerPrimitive.DrawerTrigger;

const DrawerClose = DrawerPrimitive.DrawerClose;

function DrawerContent({
    className,
    children,
    ...props
}: Omit<React.ComponentProps<typeof DrawerPrimitive.DrawerContent>, 'className' | 'children'> & {
    className?: string;
    children?: React.ReactNode;
}) {
    return (
        <>
            <DrawerPrimitive.DrawerBackdrop className="fixed inset-0 z-50 m-0 bg-black/80 data-hidden:hidden" />
            <DrawerPrimitive.DrawerContent
                className={cn(
                    'bg-background flex max-h-[85dvh] w-full flex-col rounded-t-xl border-t pb-[env(safe-area-inset-bottom)] outline-none',
                    // Covers the gap a drag past the bottom edge would open.
                    'after:bg-background after:absolute after:inset-x-0 after:top-full after:h-24',
                    className,
                )}
                {...props}
            >
                <DrawerPrimitive.DrawerHandle
                    aria-label="Resize"
                    className="bg-muted mx-auto mt-3 h-1.5 w-12 shrink-0 rounded-full"
                />
                {children}
            </DrawerPrimitive.DrawerContent>
        </>
    );
}

function DrawerHeader({ className, ...props }: React.ComponentProps<'div'>) {
    return <div data-slot="drawer-header" className={cn('flex flex-col gap-1.5 p-4', className)} {...props} />;
}

function DrawerBody({ className, ...props }: React.ComponentProps<'div'>) {
    return (
        <div
            data-slot="drawer-body"
            className={cn('min-h-0 flex-1 overflow-y-auto overscroll-contain px-4', className)}
            {...props}
        />
    );
}

function DrawerFooter({ className, ...props }: React.ComponentProps<'div'>) {
    return <div data-slot="drawer-footer" className={cn('mt-auto flex flex-col gap-2 p-4', className)} {...props} />;
}

function DrawerTitle({
    className,
    ...props
}: Omit<React.ComponentProps<typeof DrawerPrimitive.DrawerTitle>, 'className'> & {
    className?: string;
}) {
    return <DrawerPrimitive.DrawerTitle className={cn('text-foreground font-semibold', className)} {...props} />;
}

function DrawerDescription({
    className,
    ...props
}: Omit<React.ComponentProps<typeof DrawerPrimitive.DrawerDescription>, 'className'> & {
    className?: string;
}) {
    return <DrawerPrimitive.DrawerDescription className={cn('text-muted-foreground text-sm', className)} {...props} />;
}

export {
    Drawer,
    DrawerTrigger,
    DrawerClose,
    DrawerContent,
    DrawerHeader,
    DrawerBody,
    DrawerFooter,
    DrawerTitle,
    DrawerDescription,
};
