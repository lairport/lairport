import { Form, Head, Link } from '@inertiajs/react';
import { Button } from '@/components/ui/button';
import {
    Dialog,
    DialogClose,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogTitle,
    DialogTrigger,
} from '@/components/ui/dialog';
import type { Note } from '@/types/note';

type Props = {
    note: Note;
};

export default function Show({ note }: Props) {
    return (
        <>
            <Head title={note.title} />

            <article className="flex w-full max-w-3xl flex-col gap-4 p-4">
                <h1 className="text-xl font-semibold tracking-tight break-words">{note.title}</h1>
                <p className="break-words whitespace-pre-wrap">{note.body}</p>

                <div className="flex flex-wrap gap-2">
                    <Button variant="outline" render={<Link href={`/notes/${note.id}/edit`} />}>
                        Edit
                    </Button>
                    <DeleteNote note={note} />
                </div>
            </article>
        </>
    );
}

function DeleteNote({ note }: Props) {
    return (
        <Dialog>
            <DialogTrigger render={<Button variant="destructive" />}>Delete</DialogTrigger>
            <DialogContent>
                <DialogTitle>Delete this note?</DialogTitle>
                <DialogDescription>You cannot get it back.</DialogDescription>

                {/* The list takes this page's place, so Back does not open a deleted note. */}
                <Form action={`/notes/${note.id}`} method="delete" options={{ replace: true }}>
                    {({ processing }) => (
                        <DialogFooter>
                            <DialogClose render={<Button variant="secondary" />}>Cancel</DialogClose>
                            <Button type="submit" variant="destructive" disabled={processing}>
                                Delete note
                            </Button>
                        </DialogFooter>
                    )}
                </Form>
            </DialogContent>
        </Dialog>
    );
}

Show.layout = ({ note }: Props) => ({
    breadcrumbs: [
        { title: 'Notes', href: '/notes' },
        { title: 'Note', href: `/notes/${note.id}` },
    ],
});
