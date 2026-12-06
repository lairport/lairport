import type { NativeProp } from '@lairport/core';
import type { Auth } from '@/types/auth';

declare module 'react' {
    interface InputHTMLAttributes<T> {
        passwordrules?: string;
    }
}

declare module '@inertiajs/core' {
    export interface InertiaConfig {
        sharedPageProps: {
            name: string;
            auth: Auth;
            native?: NativeProp;
            /** The message a handler flashed with `.with("status", ...)`, shown once. */
            status?: string | null;
            [key: string]: unknown;
        };
    }
}
