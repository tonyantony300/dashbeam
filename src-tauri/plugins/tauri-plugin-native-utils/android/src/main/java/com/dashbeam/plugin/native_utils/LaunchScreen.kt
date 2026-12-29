package com.dashbeam.plugin.native_utils

import android.app.Activity
import android.content.Context
import android.content.res.Resources
import android.graphics.Color
import android.graphics.drawable.ColorDrawable
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.util.TypedValue
import android.webkit.WebView

/**
 * Keeps the system launch screen up until the page is on screen.
 *
 * Android drops the launch screen at the activity's first drawn frame. The
 * WebView is attached long before its page has loaded, so that frame is a blank
 * one. From Android 12 the app may take the launch screen over and remove it
 * itself; it stays on top while the WebView loads and draws underneath. Before
 * Android 12 the launch screen is only the window background, which the blank
 * WebView matches, so there is nothing to keep.
 *
 * Main thread only.
 */
object LaunchScreen {
    /** Upper bound, so a page that fails to start doesn't look like a hang. */
    private const val MAX_WAIT_MS = 5_000L

    private const val PREFS = "launch_screen"
    private const val KEY_COLOR = "color"

    private val handler = Handler(Looper.getMainLooper())
    private val timeout = Runnable { finish() }

    /** These belong to the newest activity; a recreated one loads the page anew. */
    private var webView: WebView? = null
    private var removeSplash: (() -> Unit)? = null
    private var finished = false

    /** Call from `onCreate`. */
    fun start(activity: Activity) {
        finish()
        finished = false
        activity.window.setBackgroundDrawable(ColorDrawable(background(activity)))
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return
        activity.splashScreen.setOnExitAnimationListener { splash ->
            if (finished) {
                splash.remove()
            } else {
                removeSplash = splash::remove
                handler.postDelayed(timeout, MAX_WAIT_MS)
            }
        }
    }

    /** Call from `onWebViewCreate`: a WebView is white until told otherwise. */
    fun attach(webView: WebView) {
        this.webView = webView
        webView.setBackgroundColor(background(webView.context))
    }

    /** Call from `onDestroy`. */
    fun stop(activity: Activity) {
        if (webView?.context !== activity) return
        finish()
        webView = null
    }

    private fun finish() {
        finished = true
        handler.removeCallbacks(timeout)
        removeSplash?.invoke()
        removeSplash = null
    }

    /**
     * The page has rendered with [color] as its background. [dark] is null when
     * the theme follows the system. Also called on every later theme change.
     *
     * [activity] is the one the plugin was created with. A recreated activity
     * brings a new WebView but not a new plugin, so the two may not match.
     */
    fun ready(activity: Activity, color: Int, dark: Boolean?) {
        remember(activity, color, dark)
        val view = webView ?: return
        view.setBackgroundColor(color)
        (view.context as? Activity)?.window?.setBackgroundDrawable(ColorDrawable(color))
        if (finished) return
        // Rendered is not yet drawn: this waits for the frame to reach the view.
        view.postVisualStateCallback(0, object : WebView.VisualStateCallback() {
            override fun onComplete(requestId: Long) {
                if (webView === view) finish()
            }
        })
    }

    /**
     * Saves what the next cold start needs before the page can run. A theme that
     * follows the system saves nothing: the resources already do that.
     */
    private fun remember(activity: Activity, color: Int, dark: Boolean?) {
        val prefs = activity.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        prefs.edit().apply {
            if (dark == null) remove(KEY_COLOR) else putInt(KEY_COLOR, color)
        }.apply()

        // The system draws the launch screen itself, before the app has a
        // process, and lets the app pick only among its own styles.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            activity.splashScreen.setSplashScreenTheme(
                when (dark) {
                    null -> Resources.ID_NULL
                    true -> R.style.LaunchScreen_Dark
                    false -> R.style.LaunchScreen_Light
                }
            )
        }
    }

    private fun background(context: Context): Int {
        val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        if (prefs.contains(KEY_COLOR)) return prefs.getInt(KEY_COLOR, Color.WHITE)
        val value = TypedValue()
        context.theme.resolveAttribute(android.R.attr.colorBackground, value, true)
        return value.data
    }
}
