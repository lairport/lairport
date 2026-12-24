package screens

import android.util.Log
import androidx.compose.runtime.AbstractApplier
import androidx.compose.runtime.Composition
import androidx.compose.runtime.Recomposer
import com.example.mobile.ScreenActions
import java.time.LocalDate
import java.time.format.DateTimeParseException
import kotlin.coroutines.EmptyCoroutineContext
import kotlinx.serialization.KSerializer
import kotlinx.serialization.Serializable
import kotlinx.serialization.descriptors.PrimitiveKind
import kotlinx.serialization.descriptors.PrimitiveSerialDescriptor
import kotlinx.serialization.encoding.Decoder
import kotlinx.serialization.encoding.Encoder
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

@Serializable
private class CheckProps(val title: String, val user: CheckUser, val count: Int, val note: String?)

@Serializable
private class CheckUser(val name: String)

@Serializable
private class DayProps(@Serializable(with = DaySerializer::class) val day: LocalDate)

/** A date as an app can read it. `LocalDate.parse` throws an error of its own for other text. */
private object DaySerializer : KSerializer<LocalDate> {
    override val descriptor = PrimitiveSerialDescriptor("Day", PrimitiveKind.STRING)
    override fun serialize(encoder: Encoder, value: LocalDate) = encoder.encodeString(value.toString())
    override fun deserialize(decoder: Decoder): LocalDate = LocalDate.parse(decoder.decodeString())
}

/** Composes a screen that draws nothing. */
private object NoViews : AbstractApplier<Unit>(Unit) {
    override fun insertTopDown(index: Int, instance: Unit) {}
    override fun insertBottomUp(index: Int, instance: Unit) {}
    override fun remove(index: Int, count: Int) {}
    override fun move(from: Int, to: Int, count: Int) {}
    override fun onClear() {}
}

/** The props a server can send, and the forms a screen can't, through the Kotlin API that `sync` writes. */
class PropsTest {
    private val sent = mutableListOf<String>()
    private val navigator = NativeNavigator(
        ScreenActions(
            visit = { _, _, _ -> }, post = { url, data, _, _ -> sent += "$url $data" }, back = {}, reload = {}, loadMore = {},
            showWebPage = {}, forgetPages = {}, fail = {}, theme = { "system" }, setTheme = {}, title = { "" },
        ),
    )

    @Before
    fun emptyTheLog() = Log.lines.clear()

    // What the screen gets, as `reads` in props.json lists it.
    private fun read(props: JsonObject): JsonArray? {
        var read: JsonArray? = null
        val screen = screen<CheckProps> { got, _ ->
            read = JsonArray(listOf(JsonPrimitive(got.title), JsonPrimitive(got.user.name), JsonPrimitive(got.count), JsonPrimitive(got.note)))
        }
        val composition = Composition(NoViews, Recomposer(EmptyCoroutineContext))
        composition.setContent { screen.content(props, navigator) }
        composition.dispose()
        return read
    }

    @Test
    fun aScreenGetsItsPropsOrTheLogNamesTheOneThatDoesNotFit() {
        val fixture = checkNotNull(javaClass.getResource("/props.json")).readText()
        val screen = screen<CheckProps> { _, _ -> }
        for (case in Json.parseToJsonElement(fixture).jsonObject.getValue("cases").jsonArray.map { it.jsonObject }) {
            val name = case.getValue("name").jsonPrimitive.content
            val props = case.getValue("props").jsonObject
            val problem = screen.problem(props)
            assertEquals(name, problem == null, screen.accepts(props))
            val refuses = case["refuses"]?.jsonPrimitive?.content
            if (refuses == null) {
                assertNull(name, problem)
                assertEquals(name, case.getValue("reads"), read(props))
            } else {
                assertTrue("$name: $problem", Regex("\\b$refuses\\b").containsMatchIn(problem.orEmpty()))
            }
        }
    }

    @Test
    fun anErrorOfTheAppsOwnSerializerIsNoCrash() {
        val screen = screen<DayProps> { _, _ -> }
        assertTrue(screen.accepts(JsonObject(mapOf("day" to JsonPrimitive("2026-12-24")))))

        val problem = screen.problem(JsonObject(mapOf("day" to JsonPrimitive("Christmas Eve"))))
        assertEquals("the log has no value of the page", DateTimeParseException::class.java.name, problem)
    }

    @Test
    fun aFormWithNaNIsNotSent() {
        navigator.post("/check", mapOf("title" to "Milk", "count" to Double.NaN))
        assertEquals(emptyList<String>(), sent)
        assertFalse(navigator.processing)
        assertEquals(listOf("The form for /check can't send count: use text, a number, a boolean, a list, or a map."), Log.lines)

        navigator.post("/check", mapOf("title" to "Milk", "count" to 1.5))
        assertEquals(listOf("""/check {"title":"Milk","count":1.5}"""), sent)
        assertTrue(navigator.processing)
    }
}
