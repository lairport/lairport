package screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

/** A screen that only the check has. It sends a file of 2 MB, and one that is too large. */
@Composable
fun UploadScreen(props: StatusProps, navigator: NativeNavigator) {
    Column(Modifier.fillMaxSize().padding(16.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
        for (megabytes in listOf(2, 11)) {
            Button(onClick = { send(megabytes, navigator) }) { Text("Send $megabytes MB") }
        }
        props.status?.let { Text(it) }
    }
}

// tests/visual/plans.mjs makes the same bytes, to compare their hash with the server's.
private fun send(megabytes: Int, navigator: NativeNavigator) {
    val bytes = ByteArray(megabytes * 1024 * 1024) { (it % 251).toByte() }
    navigator.post(
        "/upload",
        mapOf("_method" to "patch", "title" to "Upload"),
        files = mapOf("file" to NativeFile("check.bin", "application/octet-stream", bytes)),
    )
}
