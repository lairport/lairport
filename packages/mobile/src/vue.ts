import { mobile, type Mobile } from './index';

export * from './index';

/**
 * The native device APIs in a Vue component.
 *
 * ```vue
 * <script setup lang="ts">
 * const mobile = useMobile();
 * </script>
 *
 * <template>
 *     <button @click="mobile.haptics.success()">Save</button>
 * </template>
 * ```
 */
export function useMobile(): Mobile {
    return mobile;
}
