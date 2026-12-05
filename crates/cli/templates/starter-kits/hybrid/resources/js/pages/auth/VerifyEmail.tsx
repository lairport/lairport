// Components
import { Form, Head, Link } from '@inertiajs/react';
import TextLink from '@/components/text-link';
import { Button } from '@/components/ui/button';
import { Spinner } from '@/components/ui/spinner';

export default function VerifyEmail({ status, email }: { status?: string; email: string }) {
    return (
        <>
            <Head title="Email verification" />

            {status && (
                <div className="mb-4 text-center text-sm font-medium text-green-600">
                    {status}
                </div>
            )}

            <p className="mb-6 text-center text-sm text-muted-foreground">
                We've sent a verification link to {email}.
            </p>

            {/* In the app, the link opens in the phone's browser, so the app checks again when asked. */}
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
