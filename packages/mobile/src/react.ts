import { mobile, type Mobile } from './index';

export * from './index';

/**
 * The native device APIs in a React component.
 *
 * ```tsx
 * const mobile = useMobile();
 *
 * return <button onClick={() => mobile.haptics.success()}>Save</button>;
 * ```
 */
export function useMobile(): Mobile {
    return mobile;
}
