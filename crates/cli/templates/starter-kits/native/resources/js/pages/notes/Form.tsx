import { Form, Head, Link } from '@inertiajs/react';
import { native } from '@lairport/core';
import InputError from '@/components/input-error';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Textarea } from '@/components/ui/textarea';
import type { Note } from '@/types/note';

type Props = {
    /** The note to change, or null for a new one. */
    note: Note | null;
};

export default function NoteForm({ note }: Props) {
    const title = note ? 'Edit note' : 'New note';

    return (
        <>
            <Head title={title} />

            <h1 className="sr-only">{title}</h1>

            <Form
                action={note ? `/notes/${note.id}` : '/notes'}
                method={note ? 'put' : 'post'}
                // A new note takes the form's place, so Back does not open an empty form.
                options={{ replace: !note }}
                // A tap on the phone confirms the save; in a browser these do nothing.
                onSuccess={() => native.haptics.success()}
                onError={() => native.haptics.error()}
                className="flex w-full max-w-3xl flex-col gap-6 p-4"
            >
                {({ processing, errors }) => (
                    <>
                        <div className="grid gap-2">
                            <Label htmlFor="title">Title</Label>
                            <Input
                                id="title"
                                name="title"
                                defaultValue={note?.title}
                                required
                                maxLength={255}
                                aria-invalid={!!errors.title}
                                aria-describedby="title-error"
                            />
                            <InputError id="title-error" message={errors.title} />
                        </div>

                        <div className="grid gap-2">
                            <Label htmlFor="body">Note</Label>
                            <Textarea
                                id="body"
                                name="body"
                                defaultValue={note?.body}
                                required
                                maxLength={10000}
                                rows={10}
                                aria-invalid={!!errors.body}
                                aria-describedby="body-error"
                            />
                            <InputError id="body-error" message={errors.body} />
                        </div>

                        <div className="flex flex-wrap gap-2">
                            <Button type="submit" disabled={processing}>
                                Save
                            </Button>
                            <Button variant="ghost" render={<Link href={note ? `/notes/${note.id}` : '/notes'} />}>
                                Cancel
                            </Button>
                        </div>
                    </>
                )}
            </Form>
        </>
    );
}

NoteForm.layout = ({ note }: Props) => ({
    breadcrumbs: [
        { title: 'Notes', href: '/notes' },
        ...(note
            ? [
                  { title: 'Note', href: `/notes/${note.id}` },
                  { title: 'Edit', href: `/notes/${note.id}/edit` },
              ]
            : [{ title: 'New note', href: '/notes/create' }]),
    ],
});
