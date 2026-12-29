package com.dashbeam.android

import android.os.Bundle
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import com.dashbeam.plugin.native_utils.LaunchScreen

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    LaunchScreen.start(this)
  }

  override fun onWebViewCreate(webView: WebView) {
    LaunchScreen.attach(webView)
  }

  override fun onDestroy() {
    LaunchScreen.stop(this)
    super.onDestroy()
  }
}
