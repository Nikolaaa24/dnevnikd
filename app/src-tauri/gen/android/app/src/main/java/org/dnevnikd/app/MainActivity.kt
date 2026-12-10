package org.dnevnikd.app

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import org.dnevnikd.app.widget.BaseWidget

class MainActivity : TauriActivity() {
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
  }

  // the app has just synced (or settings changed): redraw widgets, (re)schedule checks
  override fun onPause() {
    super.onPause()
    BaseWidget.refreshAll(this)
    GradeWorker.sync(this)
  }
}
