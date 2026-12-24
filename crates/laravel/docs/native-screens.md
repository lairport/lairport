# Native Screens

## Introduction

A native screen draws one page of your app with SwiftUI on iOS and Compose on Android. It gets the same props as the web page, so your handler doesn't change, and you write no API for it. Your sessions, redirects, validation errors, and Back keep working, because the app still makes each visit through Inertia, in the WebView under the screen.

The web page stays. Browsers and the desktop app show it, and so does the app on your user's phone whenever it has no screen that fits.

> **Caution**
>
> Native screens are alpha, and so is the native starter kit. We have not yet checked the screens in this guide on a physical Android phone or a physical iPhone, so test yours on both before you release them.

## When to Use One

Each native screen costs more than a web page. You write a Swift view, a Kotlin view, and the web page, and you test all three. A change to the web page reaches everyone when you deploy, but a change to a screen needs a new build and a store release.

In an app made of web pages, keep native screens for the few that gain a lot from them, such as a map, a scanner, a media player, or a page with heavy gestures. For a form, a list, or a settings page, a web page with a [native header and tab bar](/navigation/) is usually enough. If you would like most of a new app to be native, start from the [native starter kit](#the-native-starter-kit) instead.

## Creating Your First Screen

This example draws the page of one note, which a handler renders as `notes/Show`:

```rust title="src/http/handlers/notes.rs"
pub async fn show(Authenticated(user): Authenticated<User>, note: Note) -> laravel::Result<Page> {
    laravel::abort_unless(note.user_id == user.id, 403)?;

    Ok(inertia::render("notes/Show", props! { note }))
}
```

Native screens need Inertia 3 and version 0.14 or newer of `@lairport/core`, and your layout must import from `@lairport/core/react` or `@lairport/core/vue`.

### Adding the Files

First, run the `install` command. You need to do this only once:

```sh
lairport install native-screens
```

It creates two files that list your screens, `apps/native/ios/Screens/Screens.swift` and `apps/native/android/screens/Screens.kt`. They belong to you, along with every other file you add to those two folders, and `lairport sync` never changes them.

The code your screens call, such as `NativeNavigator` and `screen`, belongs to Lairport. `sync` writes it to `apps/native/ios/LairportScreens.swift` and to `NativeNavigator.kt` in `apps/native/gen/android`. Don't edit those files, because the next `sync` replaces them.

### Declaring the Props

Next, declare a type for the props that your screen reads. Each property has the prop's own name. In Swift, the type is a `Decodable` struct:

```swift title="apps/native/ios/Screens/Props.swift"
struct NoteProps: Decodable {
    let note: Note
    let status: String?
}

struct Note: Decodable, Identifiable {
    let id: Int
    let title: String
    let body: String
}
```

In Kotlin, it is a `@Serializable` class:

```kotlin title="apps/native/android/screens/Props.kt"
package screens

import kotlinx.serialization.Serializable

@Serializable
class NoteProps(val note: Note, val status: String?)

@Serializable
class Note(val id: Long, val title: String, val body: String)
```

### Drawing the Screen

A screen receives its props and a `navigator`, which opens pages and sends forms. In Swift, declare the navigator as an `@ObservedObject`, so the screen draws again when a form comes back with errors:

```swift title="apps/native/ios/Screens/NoteScreen.swift"
import SwiftUI

struct NoteScreen: View {
    let props: NoteProps
    @ObservedObject var navigator: NativeNavigator

    var body: some View {
        List {
            Section {
                Text(props.note.body)
            } header: {
                Text(props.note.title)
            }

            Section {
                Button("Edit") { navigator.visit("/notes/\(props.note.id)/edit") }
            }
        }
    }
}
```

The same screen in Compose is a function:

```kotlin title="apps/native/android/screens/NoteScreen.kt"
package screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

@Composable
fun NoteScreen(props: NoteProps, navigator: NativeNavigator) {
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(props.note.title, style = MaterialTheme.typography.titleLarge)
        Text(props.note.body)
        Button(onClick = { navigator.visit("/notes/${props.note.id}/edit") }) { Text("Edit") }
    }
}
```

The native header still takes its title from the web page's `<Head title>`, so your screen doesn't draw one.

Your Swift files compile for iOS 15, whatever your `minimum_version` under `[ios]` is, so put newer APIs in an `if #available` check. They may import Apple's own frameworks, such as MapKit, but not a Swift package. For Android, add a library in [`resources/native/android/build.gradle.kts`](/custom-plugins/#adding-native-settings).

### Registering the Screen

Then register the screen on both phones, under the name of the component that your handler renders. In Swift, add it to `Screens.all`:

```swift title="apps/native/ios/Screens/Screens.swift"
@MainActor
enum Screens {
    static let tint = Color.accentColor

    static let all: [String: NativeScreen] = [
        "notes/Show": screen(NoteProps.self) { props, navigator in NoteScreen(props: props, navigator: navigator) },
    ]
}
```

In Kotlin, add it to `screens`:

```kotlin title="apps/native/android/screens/Screens.kt"
val screens = mapOf<String, NativeScreen>(
    "notes/Show" to screen<NoteProps> { props, navigator -> NoteScreen(props, navigator) },
)
```

The name is the one your handler renders for the app. If a handler renders `Feed` in the browser and [`Mobile/Feed` in the app](/one-repository/#choosing-between-one-page-and-two), register `Mobile/Feed`.

### Opening the Page Natively

Finally, add a rule for the page's path to `lairport.toml`:

```toml title="lairport.toml"
[[rules]]
patterns = ["^/notes/[^/]+$"]
presentation = "native"
```

Run `lairport dev ios` or `lairport dev android` and open a note. Unlike an Inertia page, a screen is part of the app, so each change to it builds the app again. We haven't tried the previews of Xcode and Android Studio with these files.

This pattern also matches `/notes/create`. That page renders another component, and a component with no screen opens as its web page, so nothing breaks.

### Checking Your Screens

A missing screen never stops your app, so it is easy to overlook one. When a rule opens pages natively and a phone has no `Screens` file, `lairport config check`, `sync`, and `build` warn you:

```text
▲ The Android app has no native screens, so pages with `presentation = "native"` open there as web pages. Run `lairport install native-screens` to add them.
```

The `doctor` command looks closer. It also names a component with a screen on one phone only, and one whose web page is missing:

```text
▲ Native screens  notes/Show has a screen on iOS but not on Android, where it opens as a web page
```

Neither command can tell which component a path renders. So if a page still opens as a web page, compare the name in your handler with the one you registered.

## Reading Props

Give a prop that the server can leave out, or send as `null`, an optional type, as `status` has above. Every other prop is required. When a required prop is missing or has another type, the page opens as its web page, and your app's log says why:

```text
notes/Show opens as a web page, because its screen can't read …
```

`lairport dev` shows this log in your terminal. You may leave out the props your screen doesn't need.

Shared props are there too. If your middleware shares `auth.user`, declare it as you would any other prop. In Swift:

```swift title="apps/native/ios/Screens/Props.swift"
struct AccountProps: Decodable {
    let auth: Auth
    let status: String?
}

struct Auth: Decodable {
    let user: User
}

struct User: Decodable {
    let name: String
    let email: String
    let email_verified_at: String?
    let updated_at: String
}
```

And in Kotlin:

```kotlin title="apps/native/android/screens/Props.kt"
@Serializable
class AccountProps(val auth: Auth, val status: String?)

@Serializable
class Auth(val user: User)

@Serializable
class User(val name: String, val email: String, val email_verified_at: String?, val updated_at: String)
```

Keep the names as the server sends them, such as `email_verified_at`. Send a number as a number, not as text: Kotlin reads `"5"` as a number, but Swift doesn't, so the page would open natively on Android only.

## Moving Between Pages

Call `visit` to open a page. It may be another native screen or a web page, and Back returns to your screen either way:

```swift
navigator.visit("/notes")
```

If Back should skip the current page, pass `replace`. For a page that only changes what the current screen shows, such as a search, pass `keepState` too, so the screen keeps what the user typed. [Searching a List](#searching-a-list) shows both.

The navigator has a few more methods:

- `back()` goes back.
- `reload()` loads the page's props again. To load some of them, name the props: `reload(only: ["notes"])` in Swift, and `reload(only = listOf("notes"))` in Kotlin.
- `showWebPage()` shows the current page as its web page, until the user leaves it. Use it for something that your screen doesn't offer yet.

While another page is on its way, `navigator.visiting` is `true`. A visit with `keepState` doesn't count.

A pull on a screen that scrolls, such as a `List` or a column with `verticalScroll`, reloads the props, as it does on a web page. Set `pull_to_refresh = false` in the page's rule to turn that off.

## Forms

Send a form with `post`, to the same route as the web form. The app sends it as an Inertia form, so a redirect opens its page, and validation errors come back to your screen. This is the form for a note from the native starter kit, in Swift:

```swift title="apps/native/ios/Screens/NoteFormScreen.swift"
struct NoteFormScreen: View {
    let props: NoteFormProps
    @ObservedObject var navigator: NativeNavigator

    @State private var title: String
    @State private var text: String
    @FocusState private var focus: String?

    init(props: NoteFormProps, navigator: NativeNavigator) {
        self.props = props
        self.navigator = navigator
        _title = State(initialValue: props.note?.title ?? "")
        _text = State(initialValue: props.note?.body ?? "")
    }

    var body: some View {
        Form {
            Section {
                FormField(navigator, "title", "Title", $title, nil, $focus, next: "body")
                FormField(navigator, "body", "Note", $text, nil, $focus, multiline: true)
                SubmitButton(navigator, "Save", enabled: !isBlank(title) && !isBlank(text)) { save() }
                FormErrors(navigator, shown: ["title", "body"])
            } header: {
                Heading(props.note == nil ? "New note" : "Edit note")
            }
        }
    }

    private func isBlank(_ value: String) -> Bool {
        value.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    private func save() {
        if let note = props.note {
            navigator.post("/notes/\(note.id)", ["_method": "put", "title": title, "body": text])
        } else {
            // The new note takes the form's place, so Back does not open an empty form.
            navigator.post("/notes", ["title": title, "body": text], replace: true)
        }
    }
}
```

And in Kotlin:

```kotlin title="apps/native/android/screens/NoteFormScreen.kt"
@Composable
fun NoteFormScreen(props: NoteFormProps, navigator: NativeNavigator) {
    val note = props.note
    var title by rememberSaveable { mutableStateOf(note?.title.orEmpty()) }
    var body by rememberSaveable { mutableStateOf(note?.body.orEmpty()) }

    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(24.dp),
    ) {
        Heading(if (note == null) "New note" else "Edit note")

        FormField(navigator, "title", "Title", title, { title = it })
        FormField(navigator, "body", "Note", body, { body = it }, multiline = true)

        SubmitButton(navigator, "Save", enabled = title.isNotBlank() && body.isNotBlank()) {
            val form = mapOf("title" to title, "body" to body)
            if (note == null) {
                // The new note takes the form's place, so Back does not open an empty form.
                navigator.post("/notes", form, replace = true)
            } else {
                navigator.post("/notes/${note.id}", form + ("_method" to "put"))
            }
        }
        FormErrors(navigator, shown = listOf("title", "body"))
    }
}
```

`Heading`, `FormField`, and `SubmitButton` are part of the starter kit, in files of your app that you may change. Without the kit, use any SwiftUI or Compose control in their place.

When Back should skip the form after it is saved, pass `replace` to `post`, as the example does for a new note. Without it, Back opens the empty form again.

As in a Laravel form, `_method` picks the method for a route that takes PUT, PATCH, or DELETE. A form may hold text, numbers, booleans, lists, and maps. For anything else, such as a date, the app sends nothing and logs the name of the field, so turn a date into text first.

### Showing Validation Errors

After a form comes back, `navigator.error("title")` holds the error of one field, and `navigator.errors` holds them all. If you draw your own fields, show the error next to each one. In Swift:

```swift
TextField("Title", text: $title)
if let error = navigator.error("title") {
    Text(error).font(.footnote).foregroundColor(.red)
}
```

And in Kotlin:

```kotlin
OutlinedTextField(value = title, onValueChange = { title = it }, label = { Text("Title") })
navigator.error("title")?.let { Text(it, color = MaterialTheme.colorScheme.error) }
```

End each form with `FormErrors`, and name the fields that your screen draws. If your server later refuses a field that this version of the app doesn't know, `FormErrors` shows that error with a **Continue on the web page** button, so your user can still finish the form.

### Showing Progress

While a form is on its way, `navigator.processing` is `true`, and the app ignores a second tap. Disable your button and show a spinner, as the kit's `SubmitButton` does. For a form with files, `navigator.progress` holds the percentage sent so far.

### When a Form Fails

A form can fail for a reason that has nothing to do with what the user typed. The screen then stays as it is, with the text still in its fields, and the app shows one of these messages:

| What happened | What your user sees |
| --- | --- |
| No answer from the server | Couldn't reach the server. Your changes are still here, so try again. |
| The page's CSRF token had expired | This page had expired. Try again. |
| The same form is still being saved | This is still being sent. Wait a moment. |
| The files are too large | That file is too large to send. |
| Too many requests | Too many attempts. Wait a moment, then try again. |
| Any other error, such as a `500` | Something went wrong on the server. Try again. |

You don't write any code for this. When the token had expired, the app has already fetched a new one, so the next try works. If the user's session has ended too, the login screen opens instead, and what they typed is lost.

A failed `reload` or `loadMore` shows the same messages. When a visit to another page fails, your app's own Inertia error page opens if the server sent one. Without a connection, the [offline page](/one-repository/#the-offline-page) opens.

The message appears over the page, where a sheet or a dialog can cover it. So in a dialog with a form, show `navigator.failure` as well, which holds the same text. Call `navigator.clearErrors()` when you open the dialog, so it doesn't start with the errors of an earlier form:

```kotlin
AppButton(
    "Delete",
    onClick = {
        // The dialog shows why its form failed, and not a form before it.
        navigator.clearErrors()
        deleting = true
    },
    enabled = !navigator.processing,
    variant = Variant.Destructive,
)
```

### Saving a Form Once

When the connection drops, your server may have saved the form although the answer never arrived. If your user sends the same form again, it carries the same `Idempotency-Key` header, so add the `lairport::idempotent` middleware to the routes that save something:

```rust title="src/routes/web.rs"
// The app may send a form again when the answer was lost. `idempotent` saves it once.
resource!(notes).middleware_for([Action::Store, Action::Update, Action::Destroy], lairport::idempotent);
```

With the `cookie` session driver, a form that ends in a redirect still runs again. Set `SESSION_DRIVER` to `database`, `file`, or `redis` instead.

## Sending Files

To send files, give `post` a `NativeFile` for each field. A `NativeFile` has a name, a type, and the file's bytes. In Swift:

```swift
let photo = NativeFile(name: "photo.jpg", type: "image/jpeg", data: data)
navigator.post("/receipts", ["title": title], files: ["photo": photo])
```

And in Kotlin:

```kotlin
val photo = NativeFile("photo.jpg", "image/jpeg", bytes)
navigator.post("/receipts", mapOf("title" to title), files = mapOf("photo" to photo))
```

Your handler receives them as it does from a web form. Choose the file with a picker of your own.

The files of one form may have 10 MB together. The app refuses a larger form before it sends anything, and tells the user that the file is too large. For larger files, use a web page with [`native.files.upload`](/files/#uploading-files).

## Lists

A long list loads its rows a page at a time. In your handler, wrap the query in `inertia::scroll_with`:

```rust title="src/http/handlers/notes.rs"
notes => inertia::scroll_with(async move || {
    Note::query()
        .filter(Note::user_id.eq(user.id))
        .order_by(Note::id.desc())
        .simple_paginate(20)
        .await
})
// A new note moves the others down a page. A row the list already has isn't added again.
.match_on("data.id"),
```

The prop holds its rows under `data`, so declare a type for that. In Swift:

```swift title="apps/native/ios/Screens/Props.swift"
struct NotesProps: Decodable {
    let search: String?
    let notes: NotePage
    let status: String?
}

struct NotePage: Decodable {
    let data: [Note]
}
```

And in Kotlin:

```kotlin title="apps/native/android/screens/Props.kt"
@Serializable
class NotesProps(val search: String?, val notes: NotePage, val status: String?)

@Serializable
class NotePage(val data: List<Note>)
```

`navigator.hasMore("notes")` says whether there is another page, and `navigator.loadMore("notes")` adds its rows to the ones you have. Call it when the end of the list appears. In Swift, a last row can do that:

```swift title="apps/native/ios/Screens/NotesScreen.swift"
private var moreRow: some View {
    HStack {
        if navigator.loadingMore {
            ProgressView()
        } else {
            // For when the rows could not load by themselves, such as without a connection.
            Button("Load more") { navigator.loadMore("notes") }
        }
    }
    .frame(maxWidth: .infinity, minHeight: 44)
    .onAppear { loadMore() }
}

private func loadMore() {
    if navigator.hasMore("notes") && !navigator.loadingMore { navigator.loadMore("notes") }
}
```

In Compose, watch the state of the `LazyColumn`:

```kotlin title="apps/native/android/screens/NotesScreen.kt"
val list = rememberLazyListState()
val nearEnd by remember {
    derivedStateOf { list.layoutInfo.run { visibleItemsInfo.lastOrNull()?.let { it.index >= totalItemsCount - 5 } ?: false } }
}
LaunchedEffect(nearEnd, props) {
    if (nearEnd && navigator.hasMore("notes")) navigator.loadMore("notes")
}
```

`navigator.loadingMore` is `true` while the rows are on their way. A pull, or a `reload` of the prop, starts the list again from its first page.

### Searching a List

A search visits the same page with another query. Pass `replace`, so Back leaves the list instead of undoing each search, and `keepState`, so the text stays in the field. In Swift:

```swift title="apps/native/ios/Screens/NotesScreen.swift"
private func find() {
    searched = text
    let search = text.addingPercentEncoding(withAllowedCharacters: .alphanumerics) ?? ""
    navigator.visit(search.isEmpty ? "/notes" : "/notes?search=\(search)", replace: true, keepState: true)
}
```

And in Kotlin:

```kotlin title="apps/native/android/screens/NotesScreen.kt"
fun find() {
    searched = text
    navigator.visit(if (text.isEmpty()) "/notes" else "/notes?search=${Uri.encode(text)}", replace = true, keepState = true)
}
```

If you search while the user types, wait for a short pause, and skip the search while `navigator.visiting` is `true`. Otherwise it would cancel a page that the user just opened, such as with a tap on a tab.

## Images Behind a Login

A native image view, such as SwiftUI's `AsyncImage`, doesn't have the session cookie of your pages. For an image that needs a login, send a signed URL as a prop:

```rust
let photo_url = url::temporary_signed_route(photos::show, 30.minutes(), photo.id)?;
```

Then add the `ValidateSignature` middleware to that route, as for [a download](/files/#downloading-your-own-routes).

## Keeping State

When your user goes back to a screen, it looks the way they left it, at the same scroll position. A new visit to the same page starts afresh.

On Android, this covers scroll positions and the values you keep in `rememberSaveable`. A value in a plain `remember` starts again, which is what you want for a password. When Android closes the app to free memory, all of it is gone.

On iOS, the app keeps the last five screens in memory, with their `@State`. A kept screen doesn't get a second `onAppear` when the user returns to it, so don't rely on that to refresh it. A sheet or a dialog that was open is closed.

A form that comes back with errors, a `reload`, and a visit with `keepState` keep the state of the screen too.

## Opening Without a Connection

Without a connection, a native page shows the offline page, as a web page does. If a screen is useful with the data it last had, let the phone keep its props with `save_offline`:

```toml title="lairport.toml"
[[rules]]
patterns = ["^/dashboard$"]
presentation = "native"
save_offline = true
```

A page that your user has opened before then opens again, under the line "Offline. This is the page as you last saw it."

The phone keeps the newest 50 of these pages, for 7 days at most, in the app's own storage and outside backups. On iOS, nobody can read them while the phone is locked. Still, props can hold private data, so `save_offline` is `false` by default. Set it only for pages that need it, and send those pages only the props they show.

The pages must also go when your user logs out. If your pages share `auth.user` with its `id`, the app deletes them by itself once the user has logged out or another user has logged in. If they don't, call `forgetPages()` in the screen that logs out:

```swift
navigator.forgetPages()
navigator.post("/logout")
```

In a web page, call `native.forgetPages()` before the logout request:

```js
await native.forgetPages();
router.post('/logout');
```

A form on a saved page tells the user to connect first. With the paid `offline` plugin, the phone keeps the form and sends it later, as [Offline Requests](/native-plugins/#what-works-without-a-connection) describes.

## Choosing Colors

On iOS, screens use the system's own colors. Set the color of buttons and controls with `tint` in `Screens.swift`:

```swift title="apps/native/ios/Screens/Screens.swift"
static let tint = Color.accentColor
```

On Android, `Screens.kt` holds a Material color scheme for light mode and one for dark mode. The colors it comes with are the ones of our starter kits:

```kotlin title="apps/native/android/screens/Screens.kt"
val colors = ScreenColors(
    light = lightColorScheme(
        primary = Color(0xFF171717), onPrimary = Color(0xFFFAFAFA),
        // ...
    ),
    dark = darkColorScheme(
        primary = Color(0xFFFAFAFA), onPrimary = Color(0xFF171717),
        // ...
    ),
)
```

Screens follow the app's Appearance setting. `navigator.theme()` returns `light`, `dark`, or `system`, and `navigator.setTheme("dark")` changes it for the whole app: your screens, the header, the tab bar, and the web pages.

## Changing a Page with a Native Screen

People keep an old version of your app for weeks, and its screens read the props that you send today. So while old versions are in use, add props freely, but don't rename or remove one that a screen reads. If a required prop goes, the page opens as its web page. If an optional one goes, the screen shows a gap.

### Adding a Required Field

A new required field needs the same care, because old screens don't have it. Add it in this order:

1. Add the field to your server as optional, to the web page, and to both screens. Deploy.
2. Release both apps, and wait until the stores offer the new version to everyone.
3. Give your users time to update.
4. Require the field.

Anyone who still has an old version sees the error from `FormErrors`, with the button that opens the web page.

### Opening the Web Page in Older Apps

If you can't wait, set `minimum_version` in the rule to the first version of your app whose screen fits the page:

```toml title="lairport.toml"
[[rules]]
patterns = ["^/notes/[^/]+$"]
presentation = "native"
minimum_version = "1.4.0"
```

Your server leaves the rule out for older apps, so they open the web page. The version is `version` under `[app]`. An app reads your rules when it starts, so one that is already open keeps the old ones for a while.

You may also remove the rule. Once you deploy, the page is a web page for everyone, with no new build.

> **Caution**
>
> Version 0.13 of `lairport-laravel` refuses a `lairport.toml` file with a key it doesn't know. Deploy 0.14 before you add `minimum_version` or `save_offline` to a rule.

### Renaming a Component

To rename a page's component, register the screen under both names and release that first. Then deploy the new name. Older apps don't know it, so they open the web page. Remove the old name in a later release.

## The Native Starter Kit

The native starter kit gives a new application its login, registration, password reset, email verification, dashboard, and settings pages as native screens, along with their web pages:

```sh
lairport init --starter-kit=native
```

It also has notes, a small example of a whole feature: a list with a search, a page for one note, and a form. Its rules in `lairport.toml` open these pages natively, and keep the dashboard for when there is no connection. The welcome page and the error page are web pages only.

The parts that its screens share, such as `FormField` and `SubmitButton`, are in `Form.swift`, and in `Form.kt` and `Components.kt`. They are yours, so change them to fit your design.

### Removing the Notes Example

When you no longer need the notes, remove them from each part of your app:

1. In `src/routes/web.rs`, remove `resource!(notes)` and the imports it used.
2. Delete the migration that creates the `notes` table. If you have already run it, add a migration that drops the table instead. Delete `notes.rs` in `src/http/handlers`, `note.rs` in `src/models`, and their lines in each `mod.rs`. Delete `tests/notes.rs`.
3. Delete `resources/js/pages/notes` and `resources/js/types/note.ts`, and remove Notes from `resources/js/components/main-nav-items.ts`.
4. Take the latest notes off the dashboard: in `src/http/handlers/dashboard.rs`, `resources/js/pages/Dashboard.tsx`, and the `DashboardScreen` and `DashboardProps` of both phones.
5. On both phones, delete `NotesScreen`, `NoteScreen`, and `NoteFormScreen`, their three lines in the `Screens` file, and the types they used in the `Props` file.
6. In `lairport.toml`, remove the Notes tab and the patterns that start with `^/notes`.

Then run `lairport sync`, and `lairport doctor` to check that your screens, rules, and pages still agree.

## Next Steps

Read [Navigation and Native Chrome](/navigation/) for the header, the tab bar, and the other keys of a rule, and [Updating Installed Apps](/updating-installed-apps/) before you change a page that a released screen draws. If you need a native feature rather than a whole page, read [Writing Your Own Plugins](/custom-plugins/).
