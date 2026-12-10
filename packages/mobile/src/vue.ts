import { router, usePage } from '@inertiajs/vue3';
import { computed, defineComponent, type ComputedRef } from 'vue';

import { connectRouter, native, nativeChrome, type Native, type NativeChrome, type NativeProp } from './index.js';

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
 * The chrome the app draws natively, so a layout hides its own header or sidebar only when the
 * app replaces it. In a browser, both are false. It follows the page as Inertia visits.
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

/** The `native` prop the server shares. */
function nativeProp(props: unknown): NativeProp | undefined {
    return (props as { native?: NativeProp }).native;
}
