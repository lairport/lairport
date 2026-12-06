import { router } from '@inertiajs/vue3';

import { native, visitWith, warnRenamed, type Native } from './index';

visitWith((url) => router.visit(url));

export * from './index';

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

/** @deprecated Renamed to `useNative()`. Lairport 0.6 removes this name. */
export function useMobile(): Native {
    warnRenamed('useMobile()', 'useNative()');

    return native;
}
