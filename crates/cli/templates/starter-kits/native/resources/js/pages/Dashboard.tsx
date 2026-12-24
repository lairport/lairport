import { Head, Link } from '@inertiajs/react';
import { Button } from '@/components/ui/button';

type Props = {
    /** The user's last notes, by title. */
    notes: { id: number; title: string }[];
};

export default function Dashboard({ notes }: Props) {
    return (
        <>
            <Head title="Dashboard" />

            <h1 className="sr-only">Dashboard</h1>

            <section className="flex w-full max-w-3xl flex-col items-start gap-4 p-4">
                <h2 className="font-medium">Latest notes</h2>

                {notes.length === 0 ? (
                    <p className="text-sm text-muted-foreground">You have no notes yet.</p>
                ) : (
                    <ul className="w-full divide-y rounded-xl border">
                        {notes.map((note) => (
                            <li key={note.id}>
                                <Link href={`/notes/${note.id}`} className="block px-4 py-3 hover:bg-accent">
                                    <span className="line-clamp-2 break-words">{note.title}</span>
                                </Link>
                            </li>
                        ))}
                    </ul>
                )}

                <Button variant="outline" render={<Link href="/notes" />}>
                    All notes
                </Button>
            </section>
        </>
    );
}

Dashboard.layout = {
    breadcrumbs: [{ title: 'Dashboard', href: '/dashboard' }],
};
