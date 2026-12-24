package screens

import android.net.Uri
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay

/** The list of notes, drawn natively, with a search. More rows load as the user nears the end. */
@Composable
fun NotesScreen(props: NotesProps, navigator: NativeNavigator) {
    val list = rememberLazyListState()
    val nearEnd by remember {
        derivedStateOf { list.layoutInfo.run { visibleItemsInfo.lastOrNull()?.let { it.index >= totalItemsCount - 5 } ?: false } }
    }
    LaunchedEffect(nearEnd, props) {
        if (nearEnd && navigator.hasMore("notes")) navigator.loadMore("notes")
    }

    // The results of another search start at the top. After Back they are the same, and stay put.
    var shown by rememberSaveable { mutableStateOf(props.search) }
    LaunchedEffect(props.search) {
        if (props.search != shown) {
            shown = props.search
            list.scrollToItem(0)
        }
    }

    // A list with the same key twice would crash, so each note shows once whatever the server sends.
    val notes = remember(props.notes) { props.notes.data.distinctBy { it.id } }

    // Set while a page the user opened is on its way, so a search doesn't take its place.
    var opening by remember { mutableStateOf(false) }
    fun open(url: String) {
        opening = true
        navigator.visit(url)
    }

    LazyColumn(Modifier.fillMaxSize(), list, contentPadding = PaddingValues(vertical = 16.dp)) {
        item(key = "top") {
            Column(
                Modifier.padding(start = 16.dp, end = 16.dp, bottom = 12.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Heading("Notes")
                StatusMessage(props.status)
                SearchField(props.search.orEmpty(), opening, onType = { opening = false }, navigator)
                AppButton("New note", onClick = { open("/notes/create") }, modifier = Modifier.fillMaxWidth())
            }
        }
        if (notes.isEmpty()) {
            item(key = "empty") { NoNotes(props.search) }
        }
        items(notes, key = { it.id }) { note ->
            NoteRow(note.title, note.body) { open("/notes/${note.id}") }
            HorizontalDivider(color = MaterialTheme.colorScheme.outline)
        }
        if (navigator.hasMore("notes")) {
            item(key = "more") {
                Box(Modifier.fillMaxWidth().padding(8.dp), contentAlignment = Alignment.Center) {
                    if (navigator.loadingMore) {
                        CircularProgressIndicator()
                    } else {
                        // For when the rows could not load by themselves, such as without a connection.
                        TextButton(onClick = { navigator.loadMore("notes") }) { Text("Load more") }
                    }
                }
            }
        }
    }
}

/** Searches once the typing pauses. Each search takes the last one's place, so Back leaves the list. */
@Composable
private fun SearchField(search: String, opening: Boolean, onType: () -> Unit, navigator: NativeNavigator) {
    val keyboard = LocalSoftwareKeyboardController.current
    var text by rememberSaveable { mutableStateOf(search) }
    var searched by rememberSaveable { mutableStateOf(search) }

    fun find() {
        searched = text
        navigator.visit(if (text.isEmpty()) "/notes" else "/notes?search=${Uri.encode(text)}", replace = true, keepState = true)
    }

    // `visiting` covers the pages opened outside this screen, such as with a tap on a tab.
    LaunchedEffect(text, opening, navigator.visiting) {
        delay(300)
        if (!opening && !navigator.visiting && text != searched) find()
    }

    OutlinedTextField(
        value = text,
        // The server takes a search of up to 255 characters.
        onValueChange = {
            text = it.take(255)
            onType()
        },
        label = { Text("Search notes") },
        singleLine = true,
        shape = MaterialTheme.shapes.small,
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
        keyboardActions = KeyboardActions(onSearch = {
            keyboard?.hide()
            find()
        }),
        modifier = Modifier.fillMaxWidth().testTag("search"),
    )
}

/** One note in a list. A tap anywhere on the row opens it. */
@Composable
fun NoteRow(title: String, body: String? = null, onClick: () -> Unit) {
    ListItem(
        headlineContent = { Text(title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        supportingContent = body?.let { { Text(it, maxLines = 1, overflow = TextOverflow.Ellipsis) } },
        modifier = Modifier.clickable(onClick = onClick),
    )
}

/** What the list says without rows. TalkBack reads it out as it appears, such as after a search. */
@Composable
private fun NoNotes(search: String?) {
    Column(
        Modifier.fillMaxWidth().padding(32.dp).semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite },
        verticalArrangement = Arrangement.spacedBy(4.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(if (search.isNullOrEmpty()) "You have no notes yet." else "No notes match “$search”.")
        Text(
            if (search.isNullOrEmpty()) "Write your first one, and it shows here." else "Try another word.",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}
