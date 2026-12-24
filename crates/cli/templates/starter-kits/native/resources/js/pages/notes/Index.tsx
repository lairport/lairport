import { Head, InfiniteScroll, Link, router } from '@inertiajs/react';
import { useEffect, useRef, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Spinner } from '@/components/ui/spinner';
import type { Note } from '@/types/note';

type Props = {
    search: string | null;
    notes: { data: Note[] };
};

export default function Index({ search, notes }: Props) {
    return (
        <>
            <Head title="Notes" />

            <h1 className="sr-only">Notes</h1>

            <div className="flex w-full max-w-3xl flex-col gap-4 p-4">
                <div className="flex flex-wrap gap-2">
                    <SearchField search={search ?? ''} />
                    <Button render={<Link href="/notes/create" />}>New note</Button>
                </div>

                {notes.data.length === 0 ? (
                    <div role="status" className="rounded-xl border border-dashed p-8 text-center">
                        <p className="font-medium break-words">
                            {search ? `No notes match “${search}”.` : 'You have no notes yet.'}
                        </p>
                        <p className="mt-1 text-sm text-muted-foreground">
                            {search ? 'Try another word.' : 'Write your first one, and it shows here.'}
                        </p>
                    </div>
                ) : (
                    <InfiniteScroll
                        // A new search starts a new list.
                        key={search}
                        data="notes"
                        preserveUrl
                        as="ul"
                        className="divide-y rounded-xl border"
                        loading={<Spinner className="mx-auto" />}
                    >
                        {notes.data.map((note) => (
                            <li key={note.id}>
                                <Link href={`/notes/${note.id}`} className="block px-4 py-3 hover:bg-accent">
                                    <span className="line-clamp-2 font-medium break-words">{note.title}</span>
                                    <span className="block truncate text-sm text-muted-foreground">{note.body}</span>
                                </Link>
                            </li>
                        ))}
                    </InfiniteScroll>
                )}
            </div>
        </>
    );
}

/** Searches once the typing pauses. Each search takes the last one's place, so Back leaves the list. */
function SearchField({ search }: { search: string }) {
    const [text, setText] = useState(search);
    const pause = useRef<ReturnType<typeof setTimeout>>(undefined);

    useEffect(() => {
        // A search would cancel the visit to a page the user just opened. Loading more rows and
        // prefetching are async, and don't stop it.
        const stopListening = router.on('before', ({ detail: { visit } }) => {
            if (!visit.async) {
                clearTimeout(pause.current);
            }
        });

        return () => {
            stopListening();
            clearTimeout(pause.current);
        };
    }, []);

    function find(text: string) {
        setText(text);
        clearTimeout(pause.current);
        pause.current = setTimeout(() => {
            router.get('/notes', text ? { search: text } : {}, { replace: true, preserveState: true });
        }, 300);
    }

    return (
        // Larger text on the phone needs a wider field, which then takes a row of its own.
        <div className="grow basis-[calc(11rem*var(--lairport-text-scale,1))]">
            <Label htmlFor="search" className="sr-only">
                Search notes
            </Label>
            <Input
                id="search"
                type="search"
                value={text}
                onChange={(event) => find(event.target.value)}
                maxLength={255}
                placeholder="Search notes"
            />
        </div>
    );
}

Index.layout = {
    breadcrumbs: [{ title: 'Notes', href: '/notes' }],
};
