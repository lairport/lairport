package android.os

/** Compose marks its work for Android's profiler, whose class in a unit test throws. */
object Trace {
    @JvmStatic
    fun beginSection(name: String) {}

    @JvmStatic
    fun endSection() {}
}
