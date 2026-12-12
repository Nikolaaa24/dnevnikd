package org.dnevnikd.app

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.webkit.WebView
import android.widget.Toast
import androidx.activity.OnBackPressedCallback
import androidx.activity.enableEdgeToEdge
import org.dnevnikd.app.widget.BaseWidget

class MainActivity : TauriActivity() {
  private var lastBack = 0L

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    if (Build.VERSION.SDK_INT >= 33 && AlertSettings.load(this).alerts &&
        checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
      requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 1)
    }
    GradeWorker.sync(this)
  }

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    webView.addJavascriptInterface(AndroidBridge(applicationContext), "DnevnikdAndroid")
    // Registered after wry's own callback, so it runs first. The page closes whatever is open
    // (subject panel, modal, non-home tab); at the root, back must be pressed twice to leave.
    // (The app's own WebView history is skipped: it still holds the Microsoft sign-in pages.)
    onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
      override fun handleOnBackPressed() {
        webView.evaluateJavascript(
          "(function(){try{return !!(window.__dnevnikdBack&&window.__dnevnikdBack())}catch(e){return false}})()"
        ) { handled -> if (handled != "true") backAtRoot(webView) }
      }
    })
  }

  private fun backAtRoot(webView: WebView) {
    // on the sign-in pages (https; the app itself is served over http) back walks their history
    if (webView.url?.startsWith("https://") == true && webView.canGoBack()) {
      webView.goBack()
      return
    }
    val now = SystemClock.elapsedRealtime()
    if (now - lastBack < 2000) {
      lastBack = 0L
      moveTaskToBack(true)
    } else {
      lastBack = now
      Toast.makeText(this, "Pritisni ponovo za izlaz", Toast.LENGTH_SHORT).show()
    }
  }

  // the app has just synced (or settings changed): redraw widgets, (re)schedule checks
  override fun onPause() {
    super.onPause()
    BaseWidget.refreshAll(this)
    GradeWorker.sync(this)
  }
}
