package io.github.ziaeemehr.openintent

import android.app.Activity
import android.content.ContentResolver
import android.content.Intent
import android.net.Uri
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Channel
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@InvokeArg
class SetHandlerArgs {
    lateinit var handler: Channel
}

@TauriPlugin
class OpenIntentPlugin(private val activity: Activity) : Plugin(activity) {
    private var handler: Channel? = null

    @Command
    fun setHandler(invoke: Invoke) {
        handler = invoke.parseArgs(SetHandlerArgs::class.java).handler
        deliver(activity.intent)
        invoke.resolve()
    }

    override fun onNewIntent(intent: Intent) {
        deliver(intent)
    }

    private fun deliver(intent: Intent?) {
        // Only content URIs: another app could otherwise point a file:// URI at this app's
        // private files and have them opened here.
        val uris = urisOf(intent).filter { it.scheme == ContentResolver.SCHEME_CONTENT }
        if (uris.isEmpty()) return
        val array = JSArray()
        uris.forEach { array.put(it.toString()) }
        val payload = JSObject()
        payload.put("uris", array)
        handler?.send(payload)
    }

    @Suppress("DEPRECATION")
    private fun urisOf(intent: Intent?): List<Uri> = when (intent?.action) {
        Intent.ACTION_VIEW -> listOfNotNull(intent.data)
        Intent.ACTION_SEND -> listOfNotNull(intent.getParcelableExtra(Intent.EXTRA_STREAM))
        Intent.ACTION_SEND_MULTIPLE ->
            intent.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM).orEmpty()
        else -> emptyList()
    }
}
