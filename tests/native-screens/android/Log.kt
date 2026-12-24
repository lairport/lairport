package android.util

/** Android's log, whose class in a unit test throws. It keeps the lines, for the tests to read. */
object Log {
    val lines = mutableListOf<String>()

    @JvmStatic
    fun e(tag: String, message: String): Int {
        lines += message
        return 0
    }
}
