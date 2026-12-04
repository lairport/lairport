/**
 * Native device APIs for Inertia pages running in a laravel-rust-mobile app.
 *
 * Every method is safe to call anywhere: in the native app it uses the device, in a browser or
 * during server-side rendering it does nothing (or uses the matching web API), so one Inertia
 * frontend serves the web, iOS, and Android.
 *
 * ```ts
 * import { mobile } from '@laravel-rust-mobile/core';
 *
 * await mobile.haptics.success();
 *
 * if (await mobile.biometrics.authenticate('Unlock your wallet')) {
 *     router.visit('/wallet');
 * }
 * ```
 */

export type Platform = 'ios' | 'android' | 'web';

export type ImpactStyle = 'light' | 'medium' | 'heavy' | 'soft' | 'rigid';

export interface ShareData {
    title?: string;
    text?: string;
    url?: string;
}

export interface NotificationOptions {
    body?: string;
}

export interface AuthenticateOptions {
    /** The prompt's title on Android. Defaults to "Verify it's you". */
    title?: string;
    /** Let the user fall back to the device passcode or PIN. */
    allowDeviceCredential?: boolean;
    /** The label of the cancel button. */
    cancelTitle?: string;
}

interface TauriInternals {
    invoke<T>(command: string, args?: Record<string, unknown>): Promise<T>;
}

function internals(): TauriInternals | undefined {
    if (typeof window === 'undefined') {
        return undefined;
    }

    return (window as unknown as { __TAURI_INTERNALS__?: TauriInternals }).__TAURI_INTERNALS__;
}

/** Calls a native plugin command, or does nothing outside the app. */
async function call<T>(command: string, args?: Record<string, unknown>): Promise<T | undefined> {
    try {
        return await internals()?.invoke<T>(command, args);
    } catch (error) {
        const message = error instanceof Error ? error.message : String(error);

        if (/not allowed/i.test(message)) {
            const plugin = command.slice('plugin:'.length).split('|')[0];

            throw new Error(
                `${message}. Enable it with \`${plugin} = true\` under [plugins] in mobile.toml, then run \`laravel-mobile sync\` and rebuild the app.`,
            );
        }

        throw error;
    }
}

const haptics = {
    /** A tap, as when a view lands or snaps into place. */
    async impact(style: ImpactStyle = 'medium'): Promise<void> {
        await call('plugin:haptics|impact_feedback', { style });
    },

    /** The haptic for a task that succeeded. */
    async success(): Promise<void> {
        await call('plugin:haptics|notification_feedback', { type: 'success' });
    },

    /** The haptic for a task that needs attention. */
    async warning(): Promise<void> {
        await call('plugin:haptics|notification_feedback', { type: 'warning' });
    },

    /** The haptic for a task that failed. */
    async error(): Promise<void> {
        await call('plugin:haptics|notification_feedback', { type: 'error' });
    },

    /** The light tick of a changing selection, such as a picker value. */
    async selection(): Promise<void> {
        await call('plugin:haptics|selection_feedback');
    },

    /** Vibrates for the given number of milliseconds. */
    async vibrate(milliseconds: number): Promise<void> {
        await call('plugin:haptics|vibrate', { duration: milliseconds });
    },
};

const biometrics = {
    /** Whether Face ID, Touch ID, or fingerprint unlock is set up and usable. */
    async available(): Promise<boolean> {
        const status = await call<{ isAvailable: boolean }>('plugin:biometric|status');

        return status?.isAvailable ?? false;
    },

    /**
     * Asks the user to confirm it's them. Resolves `true` once they do, and `false` when they
     * cancel, fail, or the device can't check, including in a browser.
     */
    async authenticate(reason: string, options: AuthenticateOptions = {}): Promise<boolean> {
        if (!internals()) {
            return false;
        }

        try {
            // Without a title, Android names the sensor, such as "Fingerprint", even for a PIN fallback.
            await call('plugin:biometric|authenticate', { reason, title: "Verify it's you", ...options });

            return true;
        } catch {
            return false;
        }
    },
};

const notifications = {
    /** Whether the user allows notifications. */
    granted(): boolean {
        return typeof Notification !== 'undefined' && Notification.permission === 'granted';
    },

    /** Asks the user to allow notifications, resolving whether they did. */
    async requestPermission(): Promise<boolean> {
        if (typeof Notification === 'undefined') {
            return false;
        }

        return (await Notification.requestPermission()) === 'granted';
    },

    /** Shows a notification now, if the user allows notifications. */
    send(title: string, options: NotificationOptions = {}): void {
        if (notifications.granted()) {
            new Notification(title, options);
        }
    },
};

export const mobile = {
    /** Whether this page is running inside the native app. */
    isNative(): boolean {
        return internals() !== undefined;
    },

    /** The platform this page is running on. */
    platform(): Platform {
        if (!mobile.isNative()) {
            return 'web';
        }

        return /android/i.test(navigator.userAgent) ? 'android' : 'ios';
    },

    haptics,
    biometrics,
    notifications,

    /**
     * Opens the system share sheet. Resolves `true` when the user shared, and `false` when they
     * cancelled or this device has no share sheet, so you can fall back to copying a link.
     */
    async share(data: ShareData): Promise<boolean> {
        if (typeof navigator === 'undefined' || typeof navigator.share !== 'function') {
            return false;
        }

        try {
            await navigator.share(data);

            return true;
        } catch {
            return false;
        }
    },

    /**
     * Calls one of your own Tauri commands from `apps/mobile/src/lib.rs`. Throws outside the
     * native app, because there is nothing to call.
     */
    async invoke<T = unknown>(command: string, args?: Record<string, unknown>): Promise<T> {
        const tauri = internals();

        if (!tauri) {
            throw new Error(
                `Cannot invoke "${command}" outside the native app. Check mobile.isNative() first.`,
            );
        }

        return tauri.invoke<T>(command, args);
    },
};

export type Mobile = typeof mobile;
