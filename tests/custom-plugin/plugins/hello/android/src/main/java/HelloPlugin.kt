package com.acme.hello

import android.app.Activity
import android.content.Intent
import androidx.activity.result.ActivityResult
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@InvokeArg
class GreetArgs {
    lateinit var name: String
}

@TauriPlugin
class HelloPlugin(private val activity: Activity) : Plugin(activity) {
    @Command
    fun greet(invoke: Invoke) {
        val args = invoke.parseArgs(GreetArgs::class.java)
        val answer = JSObject()
        answer.put("greeting", "Hello, ${args.name}, from Kotlin!")
        invoke.resolve(answer)
    }

    @Command
    fun show(invoke: Invoke) {
        val args = invoke.parseArgs(GreetArgs::class.java)
        val screen = Intent(activity, GreetingActivity::class.java).putExtra("name", args.name)
        startActivityForResult(invoke, screen, "closed")
    }

    @ActivityCallback
    fun closed(invoke: Invoke, result: ActivityResult) {
        invoke.resolve()
    }
}
