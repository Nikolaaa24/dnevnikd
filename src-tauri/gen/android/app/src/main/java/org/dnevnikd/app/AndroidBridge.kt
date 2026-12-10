package org.dnevnikd.app

// JS -> Android bridge (window.DnevnikdAndroid). Only saves a PNG into Pictures/dnevnikd via
// MediaStore, so it shows up in Gallery and Files immediately. Input is checked to be a real PNG.

import android.content.ContentValues
import android.content.Context
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import android.util.Base64
import android.webkit.JavascriptInterface

class AndroidBridge(private val ctx: Context) {
    @JavascriptInterface
    fun savePng(dataUrl: String, name: String): String {
        return try {
            val bytes = Base64.decode(dataUrl.substringAfter(","), Base64.DEFAULT)
            val png = bytes.size > 8 && bytes[0] == 0x89.toByte() && bytes[1] == 'P'.code.toByte() &&
                bytes[2] == 'N'.code.toByte() && bytes[3] == 'G'.code.toByte()
            if (!png || bytes.size > 20_000_000) return "ERR:Neispravna slika"
            val safe = name.filter { it.isLetterOrDigit() || it == '-' || it == '_' }.ifEmpty { "dnevnikd" }
            val resolver = ctx.contentResolver
            val values = ContentValues().apply {
                put(MediaStore.Images.Media.DISPLAY_NAME, "$safe.png")
                put(MediaStore.Images.Media.MIME_TYPE, "image/png")
                if (Build.VERSION.SDK_INT >= 29) {
                    put(MediaStore.Images.Media.RELATIVE_PATH, Environment.DIRECTORY_PICTURES + "/dnevnikd")
                    put(MediaStore.Images.Media.IS_PENDING, 1)
                }
            }
            val uri = resolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values)
                ?: return "ERR:Galerija nije dostupna"
            resolver.openOutputStream(uri)?.use { it.write(bytes) } ?: return "ERR:Ne mogu pisati"
            if (Build.VERSION.SDK_INT >= 29) {
                resolver.update(uri, ContentValues().apply { put(MediaStore.Images.Media.IS_PENDING, 0) }, null, null)
            }
            "OK:Galerija › Pictures/dnevnikd/$safe.png"
        } catch (e: Exception) {
            "ERR:" + (e.message ?: "greška")
        }
    }
}
