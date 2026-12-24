// Components
import { Form, Head, Link, router } from '@inertiajs/react';
import { useEffect } from 'react';
import TextLink from '@/components/text-link';
import { Button } from '@/components/ui/button';
import { Spinner } from '@/components/ui/spinner';

export default function VerifyEmail({ status, email }: { status?: string; email: string }) {
    // The link in the email often opens elsewhere, in the phone's browser or another tab. Coming back
    // here asks the server again, which sends a verified user on to the dashboard.
    useEffect(() => {
        const refresh = () => {
            if (document.visibilityState === 'visible') {
                router.reload();
            }
        };

        document.addEventListener('visibilitychange', refresh);

        return () => document.removeEventListener('visibilitychange', refresh);
    }, []);

    return (
        <>
            <Head title="Email verification" />

            {status && (
                <div className="mb-4 text-center text-sm font-medium text-green-600">
                    {status}
                </div>
            )}

            <p className="mb-6 text-center text-sm break-words text-muted-foreground">
                We've sent a verification link to {email}.
            </p>

            {/* For when the page didn't notice by itself. */}
            <Button className="mb-4 w-full" render={<Link href="/verify-email" />}>
                I've verified my email
            </Button>

            <Form action="/verify-email" method="post" className="space-y-6 text-center">
                {({ processing }) => (
                    <>
                        <Button
                            type="submit"
                            disabled={processing}
                            variant="secondary"
                        >
                            {processing && <Spinner />}
                            Resend verification email
                        </Button>

                        <TextLink
                            href="/logout"
                            method="post"
                            as="button"
                            className="mx-auto block text-sm"
                        >
                            Log out
                        </TextLink>
                    </>
                )}
            </Form>
        </>
    );
}

VerifyEmail.layout = {
    title: 'Email verification',
    description:
        'Please verify your email address by clicking on the link we just emailed to you.',
};
