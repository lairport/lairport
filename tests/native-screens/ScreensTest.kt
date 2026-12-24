package screens

import android.view.View
import android.widget.FrameLayout
import androidx.activity.ComponentActivity
import androidx.activity.ComponentDialog
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.SemanticsPropertyKey
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsFocused
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasProgressBarRangeInfo
import androidx.compose.ui.test.hasScrollToIndexAction
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performScrollToIndex
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.text.TextLayoutResult
import com.example.mobile.LairportScreens
import com.example.mobile.ScreenActions
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.shadows.ShadowDialog

private data class Visit(val url: String, val replace: Boolean = false, val keepState: Boolean = false)

private data class Form(val url: String, val data: JsonObject, val replace: Boolean = false)

private fun form(url: String, vararg data: Pair<String, Any>, replace: Boolean = false) =
    Form(url, JsonObject(data.toMap().mapValues { (_, value) -> if (value is Boolean) JsonPrimitive(value) else JsonPrimitive("$value") }), replace)

/** The object with the value at `path` changed, or taken out with null. */
private fun JsonObject.with(vararg path: String, value: JsonElement?): JsonObject {
    val key = path.first()
    val changed = if (path.size == 1) value else getValue(key).jsonObject.with(*path.drop(1).toTypedArray(), value = value)
    return JsonObject(if (changed == null) this - key else this + (key to changed))
}

/**
 * The native starter kit's screens on a small phone, drawn by the app's own Compose host from pages
 * that save-pages saved from the app's server. The test answers each visit and form in the page's place.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], qualifiers = "w320dp-h480dp-mdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class ScreensTest {
    @get:Rule
    val compose = createEmptyComposeRule()

    private val visits = mutableListOf<Visit>()
    private val forms = mutableListOf<Form>()
    private var loads = 0
    private var forgets = 0
    private var webPages = 0
    private var night = false

    private val activity by lazy { Robolectric.buildActivity(ComponentActivity::class.java).setup().get() }
    private val frame by lazy { FrameLayout(activity).also(activity::setContentView) }
    private val host by lazy { LairportScreens(activity) }
    private val actions = ScreenActions(
        visit = { url, replace, keepState -> visits += Visit(url, replace, keepState) },
        post = { url, data, _, replace -> forms += Form(url, Json.parseToJsonElement(data).jsonObject, replace) },
        back = {}, reload = {},
        loadMore = { loads++ },
        showWebPage = { webPages++ },
        forgetPages = { forgets++ },
        fail = {}, theme = { "system" }, setTheme = {}, title = { "" },
    )

    private fun page(name: String) =
        Json.parseToJsonElement(checkNotNull(javaClass.getResource("/pages/$name.json")) { "no page $name" }.readText()).jsonObject

    private fun show(page: JsonObject): Boolean = compose.runOnUiThread { host.show(frame, page.toString(), false, true, night, actions) }

    /** The user comes to a page, with a visit or with Back. */
    private fun open(page: JsonObject, back: Boolean = false, keepState: Boolean = false) {
        compose.runOnUiThread {
            host.arrive(back, keepState)
            host.endVisit()
        }
        assertTrue("the screen reads its props", show(page))
        compose.waitForIdle()
    }

    private fun open(name: String, back: Boolean = false) = open(page(name), back)

    /** The page answers a form, or the rows that a list asked for. */
    private fun answer(page: JsonObject) {
        assertTrue("the screen reads its props", show(page))
        compose.runOnUiThread { host.endVisit() }
        compose.waitForIdle()
    }

    private fun field(tag: String) = compose.onNodeWithTag(tag)
    private fun button(text: String) = compose.onNode(hasText(text) and hasClickAction())
    private fun submit() = compose.onNodeWithTag("submit")

    private fun type(tag: String, text: String) {
        field(tag).performTextInput(text)
        compose.waitForIdle()
    }

    private fun tap(node: SemanticsNodeInteraction) {
        node.performClick()
        compose.waitForIdle()
    }

    /** Scrolls to a control and taps it. */
    private fun tap(text: String) = tap(button(text).performScrollTo())

    /** Runs an action twice before the screen draws again, as two fast fingers do. */
    private fun twice(node: SemanticsNodeInteraction, action: (SemanticsNode) -> Unit) {
        val found = node.fetchSemanticsNode()
        compose.runOnUiThread { repeat(2) { action(found) } }
        compose.waitForIdle()
    }

    private fun click(node: SemanticsNode) = node.config[SemanticsActions.OnClick].action!!.invoke()
    private fun done(node: SemanticsNode) = node.config[SemanticsActions.OnImeAction].action!!.invoke()

    private val spins = hasProgressBarRangeInfo(ProgressBarRangeInfo.Indeterminate)
    private fun hasError(text: String) = SemanticsMatcher.expectValue(SemanticsProperties.Error, text)

    /** Sends the form with two taps, and checks that it went once and that the button waits. */
    private fun sends(expected: Form) {
        submit().assertIsEnabled()
        twice(submit(), ::click)
        assertEquals(listOf(expected), forms)
        submit().assertIsNotEnabled()
        compose.onNode(spins, useUnmergedTree = true).assertExists()
        compose.runOnUiThread { host.endVisit() }
        compose.waitForIdle()
        submit().assertIsEnabled()
        compose.onNode(spins, useUnmergedTree = true).assertDoesNotExist()
    }

    /** The form is not sent as it is, with the button or with the keyboard's Done on `last`. */
    private fun sendsNothing(last: String? = null) {
        submit().assertIsNotEnabled()
        last?.let { twice(field(it), ::done) }
        assertEquals(emptyList<Form>(), forms)
    }

    // The forms.

    @Test
    fun loginSendsOnceForTwoTaps() {
        open("login")
        type("email", "ada@example.com")
        sendsNothing("password")
        type("password", "secret")
        sends(form("/login", "email" to "ada@example.com", "password" to "secret", "remember" to true))
    }

    @Test
    fun loginSendsOnceForTwoDoneKeys() {
        open("login")
        type("email", "ada@example.com")
        type("password", "secret")
        tap(field("remember").performScrollTo())
        twice(field("password"), ::done)
        assertEquals(listOf(form("/login", "email" to "ada@example.com", "password" to "secret", "remember" to false)), forms)
    }

    @Test
    fun aWrongPasswordShowsOnItsField() {
        open("login")
        answer(page("login-wrong-password"))
        val message = "These credentials do not match our records."
        field("email").assert(hasError(message)).assertTextContains(message)
        compose.onNodeWithText("Continue on the web page").assertDoesNotExist()
    }

    @Test
    fun anErrorWithoutAFieldOffersTheWebPage() {
        open("login")
        answer(page("login").with("props", "errors", "phone", value = JsonPrimitive("The phone field is required.")))
        compose.onNodeWithText("The phone field is required.").performScrollTo().assertIsDisplayed()
        tap("Continue on the web page")
        assertEquals(1, webPages)
    }

    @Test
    fun registerSendsItsFields() {
        open("register")
        type("name", "Ada")
        type("email", "ada@example.com")
        sendsNothing("password_confirmation")
        type("password", "secret")
        type("password_confirmation", "secret too")
        sends(form("/register", "name" to "Ada", "email" to "ada@example.com", "password" to "secret", "password_confirmation" to "secret too"))
    }

    @Test
    fun forgotPasswordSendsItsField() {
        open("forgot-password")
        sendsNothing("email")
        type("email", "ada@example.com")
        sends(form("/forgot-password", "email" to "ada@example.com"))
        answer(page("forgot-password-sent"))
        compose.onNodeWithText("If that email has an account, we've sent it a reset link.").assertExists()
    }

    @Test
    fun resetPasswordSendsTheLinksToken() {
        open("reset-password")
        type("password", "secret")
        sendsNothing("password_confirmation")
        type("password_confirmation", "secret too")
        sends(form("/reset-password", "token" to "made-up-token", "email" to "ada@example.com", "password" to "secret", "password_confirmation" to "secret too"))
        answer(page("reset-password-old-link"))
        field("email").assert(hasError("This password reset token is invalid."))
    }

    @Test
    fun verifyEmailSendsTheLinkAgain() {
        open("verify-email")
        sends(form("/verify-email"))
        forms.clear()
        tap("Log out")
        assertEquals(listOf(form("/logout")), forms)
        assertEquals(1, forgets)
    }

    @Test
    fun profileSendsItsFields() {
        open("profile")
        type("name", "Countess ")
        sends(form("/settings/profile", "_method" to "patch", "name" to "Countess Ada Lovelace", "email" to "ada@example.com"))
    }

    @Test
    fun passwordSendsItsFieldsAndClearsThemEachTime() {
        open("password")
        val fields = listOf("current_password", "password", "password_confirmation")
        // The server says the same after each change. Only the time of the change differs.
        fun JsonObject.changed(round: Int) = with("props", "auth", "user", "updated_at", value = JsonPrimitive("2026-01-01T00:00:0${round}Z"))
        for (round in 1..2) {
            forms.clear()
            type("current_password", "old")
            sendsNothing("password_confirmation")
            type("password", "secret")
            type("password_confirmation", "secret too")
            sends(form("/settings/password", "_method" to "put", "current_password" to "old", "password" to "secret", "password_confirmation" to "secret too"))

            answer(page("password-changed").changed(round))
            compose.onNodeWithText("Password updated.").assertExists()
            fields.forEach { assertEquals("$it after change $round", "", field(it).text()) }
        }
        type("current_password", "wrong")
        answer(page("password-wrong").changed(2))
        field("current_password").assert(hasError(error("password-wrong", "current_password")))
        assertEquals("a refused change keeps what was typed", 5, field("current_password").text().length)
    }

    @Test
    fun aRenamedPropIsRefused() {
        for (name in listOf("dashboard", "profile", "password")) {
            val page = page(name)
            assertTrue(name, show(page))
            val user = page.getValue("props").jsonObject.getValue("auth").jsonObject.getValue("user").jsonObject
            val renamed = page.with("props", "auth", "user", value = JsonObject(user - "name" + ("full_name" to user.getValue("name"))))
            assertFalse("$name without auth.user.name", show(renamed))
            assertFalse("$name without auth.user", show(page.with("props", "auth", "user", value = JsonNull)))
        }
    }

    @Test
    fun logOutIsInSettingsAndForgetsThePages() {
        open("dashboard")
        compose.onNodeWithText("Log out").assertDoesNotExist()
        // The Settings tab opens this page.
        open("profile")
        tap("Log out")
        assertEquals(listOf(form("/logout")), forms)
        assertEquals(1, forgets)
        button("Log out").assertIsNotEnabled()
    }

    // The dialogs.

    private fun pressBackInDialog() {
        compose.runOnUiThread { (ShadowDialog.getLatestDialog() as ComponentDialog).onBackPressedDispatcher.onBackPressed() }
        compose.waitForIdle()
    }

    /** While its form is on its way, the dialog stays, whatever the user does. */
    private fun waits(title: String) {
        button("Cancel").assertIsNotEnabled()
        pressBackInDialog()
        compose.onNodeWithText(title).assertExists()
    }

    @Test
    fun deleteAccountAsksForThePassword() {
        val title = "Are you sure you want to delete your account?"
        val wrong = error("profile-wrong-password", "password")
        open("profile")
        field("password").assertDoesNotExist()
        tap("Delete account")
        compose.onNodeWithText(title).assertExists()
        // The page under the dialog has a `submit` of its own.
        val delete = compose.onNode(hasText("Delete account") and SemanticsMatcher.expectValue(SemanticsProperties.TestTag, "submit"))
        delete.assertIsNotEnabled()
        twice(field("password"), ::done)
        assertEquals(emptyList<Form>(), forms)

        type("password", "wrong")
        delete.assertIsEnabled()
        twice(delete, ::click)
        assertEquals(listOf(form("/settings/profile", "_method" to "delete", "password" to "wrong")), forms)
        delete.assertIsNotEnabled()
        waits(title)

        answer(page("profile-wrong-password"))
        field("password").assert(hasError(wrong)).assertTextContains(wrong)
        tap(button("Cancel"))
        compose.onNodeWithText(title).assertDoesNotExist()

        tap("Delete account")
        field("password").assert(SemanticsMatcher.keyNotDefined(SemanticsProperties.Error))
        compose.onNodeWithText(wrong).assertDoesNotExist()
        pressBackInDialog()
        compose.onNodeWithText(title).assertDoesNotExist()
        assertEquals(1, forms.size)
    }

    @Test
    fun deleteNoteAsksFirst() {
        val title = "Delete this note?"
        val failure = "Couldn't reach the server."
        open("note")
        tap("Delete")
        compose.onNodeWithText(title).assertExists()
        tap(button("Cancel"))
        compose.onNodeWithText(title).assertDoesNotExist()
        assertEquals(emptyList<Form>(), forms)

        tap("Delete")
        twice(submit(), ::click)
        assertEquals(listOf(form("/notes/45", "_method" to "delete", replace = true)), forms)
        submit().assertIsNotEnabled()
        waits(title)

        compose.runOnUiThread {
            host.endVisit()
            host.fail(failure)
        }
        compose.onNodeWithText(failure).assertExists()
        tap(button("Cancel"))
        tap("Delete")
        compose.onNodeWithText(title).assertExists()
        compose.onNodeWithText(failure).assertDoesNotExist()
    }

    // The notes.

    private fun rows(page: JsonObject): JsonArray = page.getValue("props").jsonObject.getValue("notes").jsonObject.getValue("data").jsonArray

    /** Page 1 with the rows of page 2 under its own, as Inertia merges them. */
    private fun twoPages(): JsonObject {
        val second = page("notes-page-2")
        return page("notes")
            .with("props", "notes", "data", value = JsonArray(rows(page("notes")) + rows(second)))
            .with("scrollProps", value = second.getValue("scrollProps"))
    }

    private fun list() = compose.onNode(hasScrollToIndexAction())
    private fun topOf(text: String) = compose.onNodeWithText(text).fetchSemanticsNode().positionInRoot.y

    private fun progress(kind: String, running: Boolean) {
        compose.runOnUiThread { host.progress(kind, running, null) }
        compose.waitForIdle()
    }

    /** Lets the time pass that a search waits for the next key. */
    private fun pause(milliseconds: Long) {
        compose.mainClock.advanceTimeBy(milliseconds)
        compose.waitForIdle()
    }

    @Test
    fun moreNotesLoadOnceAndTheRowsStay() {
        open("notes")
        assertEquals("at the top", 0, loads)
        list().performScrollToIndex(18)
        compose.waitForIdle()
        assertEquals(1, loads)
        progress("more", true)

        val before = topOf("Note 28")
        answer(twoPages())
        assertEquals("the row stays in place", before, topOf("Note 28"))
        assertEquals("page 3 waits", 1, loads)
        list().performScrollToIndex(38)
        compose.waitForIdle()
        assertEquals(2, loads)
    }

    @Test
    fun aFailedLoadWaitsForATap() {
        open("notes")
        list().performScrollToIndex(20)
        compose.waitForIdle()
        progress("more", true)
        progress("more", false)
        pause(5_000)
        assertEquals(1, loads)
        tap("Load more")
        assertEquals(2, loads)
    }

    @Test
    fun aNoteThatComesTwiceShowsOnce() {
        val page = page("notes")
        open(page.with("props", "notes", "data", value = JsonArray(rows(page).take(2) + rows(page).take(2))))
        compose.onAllNodesWithText("Note 45").assertCountEquals(1)
        compose.onAllNodesWithText("Note 44").assertCountEquals(1)
    }

    @Test
    fun typingMakesOneSearchAndKeepsTheField() {
        open("notes")
        type("search", "mi")
        pause(100)
        type("search", "lk")
        pause(100)
        assertEquals(emptyList<Visit>(), visits)
        pause(400)
        assertEquals(listOf(Visit("/notes?search=milk", replace = true, keepState = true)), visits)

        open(page("notes-no-match"), keepState = visits.single().keepState)
        compose.onNodeWithText("No notes match “milk”.").assertExists()
        field("search").assertIsFocused()
        assertEquals("milk", field("search").text())
        pause(1_000)
        assertEquals("the answer starts no search", 1, visits.size)
    }

    @Test
    fun backRestoresTheRowAndTheSearch() {
        open("notes")
        type("search", "Note")
        pause(400)
        val found = twoPages().with("url", value = JsonPrimitive("/notes?search=Note")).with("props", "search", value = JsonPrimitive("Note"))
        open(found, keepState = visits.single().keepState)
        list().performScrollToIndex(15)
        compose.waitForIdle()
        val before = topOf("Note 30")
        visits.clear()
        tap(button("Note 30"))
        assertEquals(listOf(Visit("/notes/30")), visits)

        open("note")
        open(found, back = true)
        pause(1_000)
        assertEquals("the row stays in place", before, topOf("Note 30"))
        assertEquals("Back starts no search", 1, visits.size)
        list().performScrollToIndex(0)
        assertEquals("Note", field("search").text())
    }

    @Test
    fun backRestoresAHalfFilledForm() {
        open("note-new")
        type("title", "Buy milk")
        open("dashboard")
        open("note-new", back = true)
        assertEquals("Buy milk", field("title").text())
        sendsNothing()
        type("body", "Two bottles")
        sends(form("/notes", "title" to "Buy milk", "body" to "Two bottles", replace = true))
        open("note-new")
        assertEquals("a new visit starts afresh", "", field("title").text())
    }

    @Test
    fun editNoteSendsItsFields() {
        open("note-edit")
        type("title", "My ")
        sends(form("/notes/45", "title" to "My Note 45", "body" to "What to remember about number 45.", "_method" to "put"))
    }

    @Test
    fun aTapRightAfterTypingOpensItsPage() {
        for ((tapped, url) in listOf("Note 45" to "/notes/45", "New note" to "/notes/create")) {
            visits.clear()
            open("notes")
            type("search", "milk")
            tap(tapped)
            pause(1_000)
            assertEquals("the search doesn't take the page's place", listOf(Visit(url)), visits)
        }
    }

    // The layout.

    private fun SemanticsNodeInteraction.text() = fetchSemanticsNode().config[SemanticsProperties.EditableText].text

    private fun error(page: String, field: String) =
        (page(page).getValue("props").jsonObject.getValue("errors").jsonObject.getValue(field) as JsonPrimitive).content

    private fun nodes(matcher: SemanticsMatcher, unmerged: Boolean = false) =
        compose.onAllNodes(matcher, useUnmergedTree = unmerged).fetchSemanticsNodes()

    /** Whether the node is in one that has the action. */
    private fun inside(node: SemanticsNode, action: SemanticsPropertyKey<*>) = generateSequence(node.parent) { it.parent }.any { action in it.config }

    /** Scrolls each node into view and checks it. A list draws more of them as it scrolls. */
    private fun each(name: String, matcher: SemanticsMatcher, unmerged: Boolean, check: (SemanticsNode) -> Unit) {
        val seen = mutableSetOf<Int>()
        while (true) {
            val next = nodes(matcher, unmerged).firstOrNull { it.id !in seen } ?: break
            seen += next.id
            val node = compose.onNode(SemanticsMatcher("is ${nameOf(next)} of $name") { it.id == next.id }, unmerged)
            if (inside(node.fetchSemanticsNode(), SemanticsActions.ScrollBy)) node.performScrollTo()
            compose.waitForIdle()
            node.assertIsDisplayed()
            check(node.fetchSemanticsNode())
        }
        assertTrue("$name has nothing that ${matcher.description}", seen.isNotEmpty())
    }

    // `hasVisualOverflow` is also true for a short text, whose paragraph is as wide as it could be.
    private fun cuts(text: TextLayoutResult) = text.didOverflowHeight || (0 until text.lineCount).any {
        text.isLineEllipsized(it) || text.getLineRight(it) - text.getLineLeft(it) > text.size.width + 1
    }

    private fun nameOf(node: SemanticsNode) =
        listOf(SemanticsProperties.TestTag, SemanticsProperties.Text, SemanticsProperties.ContentDescription).mapNotNull { node.config.getOrNull(it) }

    private fun checkLayout(name: String) {
        assertTrue("$name has a heading", nodes(SemanticsMatcher.keyIsDefined(SemanticsProperties.Heading)).isNotEmpty())
        each(name, hasClickAction() or hasSetTextAction(), unmerged = false) { node ->
            // The space it takes, with what `minimumInteractiveComponentSize` adds around it.
            assertTrue("$name: ${nameOf(node)} is ${node.layoutInfo.height} dp high", node.layoutInfo.height >= 48)
        }
        each(name, SemanticsMatcher.keyIsDefined(SemanticsProperties.Text), unmerged = true) { node ->
            val text = node.config[SemanticsProperties.Text].joinToString()
            val layouts = mutableListOf<TextLayoutResult>()
            node.config.getOrNull(SemanticsActions.GetTextLayoutResult)?.action?.invoke(layouts)
            // A row of the list shows one line of its note, and an ellipsis.
            if (!inside(node, SemanticsActions.ScrollToIndex)) assertFalse("$name cuts \"$text\"", cuts(layouts.single()))
            assertEquals("$name shows the whole width of \"$text\"", node.size.width.toFloat(), node.boundsInRoot.width, 1f)
        }
    }

    private fun checkLayouts(rightToLeft: Boolean = false) {
        val pages = listOf(
            "login", "login-wrong-password", "register", "forgot-password", "forgot-password-sent", "reset-password", "reset-password-old-link",
            "verify-email", "dashboard", "notes", "notes-no-match", "note", "note-new", "note-edit", "profile", "password", "password-wrong", "appearance",
        )
        for (name in pages) {
            open(name)
            checkLayout(name)
        }
        for ((name, delete) in listOf("profile" to "Delete account", "note" to "Delete")) {
            open(name)
            tap(delete)
            checkLayout("the dialog of $name")
            tap(button("Cancel"))
        }
        assertEquals(if (rightToLeft) View.LAYOUT_DIRECTION_RTL else View.LAYOUT_DIRECTION_LTR, frame.getChildAt(0).layoutDirection)
    }

    @Test
    fun everyScreenFitsInLight() = checkLayouts()

    @Test
    fun everyScreenFitsInDark() {
        night = true
        checkLayouts()
    }

    @Test
    fun everyScreenFitsRightToLeftWithLargeText() {
        RuntimeEnvironment.setQualifiers("+ldrtl")
        RuntimeEnvironment.setFontScale(2f)
        checkLayouts(rightToLeft = true)
    }
}
