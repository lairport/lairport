// The chrome app's pages. Their titles differ from the tabs' names, so that the check never takes
// the header's title for a tab.
import { createInertiaApp, Head, Link, router } from '@inertiajs/react';
import { native, NativeHeader } from '@lairport/core/react';
import { useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
// The hybrid kit's own, which make-app copies here.
import { ErrorBoundary } from './error-boundary';

function Page({ title, children }) {
    return (
        <main>
            <Head title={title} />
            {children}
        </main>
    );
}

// Changes the query of the page in place of its history entry, as a filter does.
const replaceQuery = (query) => router.visit(`${location.pathname}?${query}`, { replace: true, preserveState: true });
const createNote = (event) => {
    event?.preventDefault();
    router.post('/notes', Object.fromEntries(new FormData(document.querySelector('form'))));
};

const pages = {
    Home: () => (
        <Page title="Welcome">
            <Link href="/home/buttons">Header buttons</Link>
            <Link href="/home/unsaved">Unsaved changes</Link>
            <Link href="/home/draft">Write a draft</Link>
            <Link href="/home/broken">Broken page</Link>
        </Page>
    ),

    // Three actions, of which the header has room for two, and a menu. The address says which one
    // was pressed.
    Buttons: () => {
        const press = (name) => () => replaceQuery(`pressed=${name}`);
        return (
            <Page title="Header buttons">
                <NativeHeader
                    actions={[
                        { label: 'Star', onClick: press('star') },
                        { label: 'Share', icon: 'share', onClick: press('share') },
                        { label: 'Print', onClick: press('print') },
                    ]}
                    menu={[{ label: 'Archive', destructive: true, onClick: press('archive') }]}
                />
                <p>The buttons are in the header.</p>
            </Page>
        );
    },

    // Takes every Back itself, and counts them in the address.
    Unsaved: () => {
        useEffect(
            () =>
                native.app.onBack(() => {
                    const asked = Number(new URLSearchParams(location.search).get('asked') ?? 0);
                    replaceQuery(`asked=${asked + 1}`);
                    return true;
                }),
            [],
        );
        return (
            <Page title="Unsaved changes">
                <p>Back asks this page first.</p>
            </Page>
        );
    },

    // Throws while it renders.
    Broken: () => {
        throw new Error('This page always throws.');
    },

    // The system's action sheet. The address says which action was chosen.
    Choices: () => (
        <Page title="Choices">
            <button
                onClick={async () => {
                    const chosen = await native.dialog.actionSheet({ title: 'What next?', actions: ['Share', 'Duplicate'] });
                    replaceQuery(`chosen=${chosen}`);
                }}
            >
                Choose
            </button>
        </Page>
    ),

    // A field to keep while the server is away. It is outside a form, so that the check can type in
    // it without sending it. The page lists the status of each time it could not be sent.
    Draft: () => {
        const [failures, setFailures] = useState([]);
        useEffect(() => {
            const failed = (event) => setFailures((before) => [...before, event.detail.status]);
            window.addEventListener('lairport:form-failed', failed);
            return () => window.removeEventListener('lairport:form-failed', failed);
        }, []);
        return (
            <Page title="A draft">
                <input name="title" aria-label="Title" />
                <button onClick={() => router.reload()}>Refresh</button>
                <button onClick={() => router.post('/home/draft', { title: document.querySelector('[name=title]').value })}>Send</button>
                <p>{`Not sent: ${failures.join(', ')}.`}</p>
            </Page>
        );
    },

    Notes: ({ count }) => (
        <Page title="All notes">
            <Link href="/notes/create">New note</Link>
            <button onClick={() => window.scrollTo(0, document.body.scrollHeight)}>Go to the last note</button>
            {Array.from({ length: count }, (_, index) => (
                <Link key={index} href={`/notes/${index + 1}`}>{`Note ${index + 1}`}</Link>
            ))}
        </Page>
    ),

    Note: ({ id, title, show }) => (
        <Page title={title}>
            <NativeHeader actions={[{ label: 'Next filter', icon: 'filter', onClick: () => replaceQuery(show === 'open' ? 'show=done' : 'show=open') }]} />
            <p>Shows: {show}</p>
            {['open', 'done', 'all'].map((value) => (
                <button key={value} onClick={() => replaceQuery(`show=${value}`)}>{`Show ${value}`}</button>
            ))}
            <Link href={`/notes/${id + 1}`}>Next note</Link>
        </Page>
    ),

    CreateNote: () => (
        <Page title="New note">
            <NativeHeader actions={[{ label: 'Save', icon: 'check', onClick: createNote }]} />
            <form onSubmit={createNote}>
                <input name="title" aria-label="Title" />
            </form>
            <Link href="/notes/create/tags">Add tags</Link>
        </Page>
    ),

    CreateTags: () => (
        <Page title="Tags">
            <p>The second page of the sheet.</p>
        </Page>
    ),

    Account: ({ auth }) => (
        <Page title="Your account">
            <p>Signed in as {auth.user.name}</p>
            <Link href="/account/details">Details</Link>
        </Page>
    ),

    AccountDetails: () => (
        <Page title="Your details">
            <button onClick={() => router.post('/logout')}>Log out</button>
        </Page>
    ),

    About: () => (
        <Page title="About this app">
            <p>This page is under no tab.</p>
        </Page>
    ),

    Login: () => (
        <Page title="Log in">
            <form
                onSubmit={(event) => {
                    event.preventDefault();
                    router.post('/login', Object.fromEntries(new FormData(event.currentTarget)));
                }}
            >
                <input name="name" aria-label="Name" />
                <button type="submit">Log in</button>
            </form>
        </Page>
    ),
};

createInertiaApp({
    resolve: (name) => pages[name],
    setup: ({ el, App, props }) => createRoot(el).render(<ErrorBoundary><App {...props} /></ErrorBoundary>),
});
