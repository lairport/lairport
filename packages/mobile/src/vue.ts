import { router, usePage } from '@inertiajs/vue3';
import { computed, defineComponent, onUnmounted, watchPostEffect, type ComputedRef, type PropType } from 'vue';

import {
    connectRouter,
    headerButtons,
    native,
    nativeChrome,
    type HeaderItem,
    type Native,
    type NativeChrome,
    type NativeProp,
} from './index.js';

connectRouter(router);

export * from './index.js';

/**
 * The native device APIs in a Vue component.
 *
 * ```vue
 * <script setup lang="ts">
 * const native = useNative();
 * </script>
 *
 * <template>
 *     <button @click="native.haptics.success()">Save</button>
 * </template>
 * ```
 */
export function useNative(): Native {
    return native;
}

/**
 * The chrome the app draws natively on the current page, so a layout hides its own header or
 * sidebar only where the app replaces it. In a browser, all are false. It follows the page as Inertia visits.
 *
 * ```vue
 * <script setup lang="ts">
 * const chrome = useNativeChrome();
 * </script>
 *
 * <template>
 *     <main v-if="chrome.tabs"><slot /></main>
 *     <SidebarLayout v-else><slot /></SidebarLayout>
 * </template>
 * ```
 */
export function useNativeChrome(): ComputedRef<NativeChrome> {
    const page = usePage();

    return computed(() => nativeChrome(nativeProp(page.props)));
}

/** Shows its slot only in the native app. Read from the `native` prop, so nothing flashes. */
export const AppOnly = defineComponent({
    name: 'AppOnly',
    setup(_, { slots }) {
        const page = usePage();

        return () => (nativeProp(page.props)?.is_app ? slots.default?.() : null);
    },
});

/** Shows its slot only in a browser. Read from the `native` prop, so nothing flashes. */
export const WebOnly = defineComponent({
    name: 'WebOnly',
    setup(_, { slots }) {
        const page = usePage();

        return () => (nativeProp(page.props)?.is_app ? null : slots.default?.());
    },
});

/**
 * Puts the page's buttons in the app's native header. Its slot shows where the app doesn't draw the
 * buttons: in a browser, on the desktop, in an older app, and on a page without a native header.
 * Use one on a page.
 *
 * ```vue
 * <NativeHeader
 *     :actions="[{ label: 'Save', icon: 'check', onClick: save, disabled: processing }]"
 *     :menu="[{ label: 'Edit', href: `/notes/${note.id}/edit` }]"
 * >
 *     <button @click="save">Save</button>
 * </NativeHeader>
 * ```
 */
export const NativeHeader = defineComponent({
    name: 'NativeHeader',
    props: {
        /** The buttons. The header has room for two, and the others go first in its menu. */
        actions: Array as PropType<HeaderItem[]>,
        /** The items of the header's menu, above those of [[menu]] in lairport.toml. */
        menu: Array as PropType<HeaderItem[]>,
    },
    setup(props, { slots }) {
        const chrome = useNativeChrome();
        const header = headerButtons();

        watchPostEffect(() => {
            if (chrome.value.actions) {
                header.show(props);
            } else {
                header.remove();
            }
        });
        onUnmounted(header.remove);

        return () => (chrome.value.actions ? null : slots.default?.());
    },
});

/** The `native` prop the server shares. */
function nativeProp(props: unknown): NativeProp | undefined {
    return (props as { native?: NativeProp }).native;
}
