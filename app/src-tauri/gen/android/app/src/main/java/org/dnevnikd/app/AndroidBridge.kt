package org.dnevnikd.app

// JS -> Android bridge (window.DnevnikdAndroid). Deliberately tiny, because every page in the
// webview can see it:
// - savePng: saves a checked PNG into Pictures/dnevnikd via MediaStore
// - installUpdate: opens the system installer for the update APK the Rust side has already
//   downloaded and signature-checked (fixed path, no arguments; Android asks the user and only
//   accepts an APK signed like the installed app)

import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.Settings
import androidx.core.content.FileProvider
import java.io.File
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

    @JavascriptInterface
    fun installUpdate(): String {
        return try {
            val apk = listOf(File(ctx.cacheDir, "update/dnevnikd-update.apk"), File(File(ctx.cacheDir, ctx.packageName), "update/dnevnikd-update.apk"))
                .firstOrNull { it.exists() } ?: return "ERR:Ažuriranje nije preuzeto"
            if (Build.VERSION.SDK_INT >= 26 && !ctx.packageManager.canRequestPackageInstalls()) {
                // one-time: let dnevnikd install updates ("install unknown apps")
                ctx.startActivity(
                    Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + ctx.packageName))
                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                )
                return "PERM"
            }
            val uri = FileProvider.getUriForFile(ctx, ctx.packageName + ".fileprovider", apk)
            ctx.startActivity(
                Intent(Intent.ACTION_VIEW)
                    .setDataAndType(uri, "application/vnd.android.package-archive")
                    .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
            )
            "OK"
        } catch (e: Exception) {
            "ERR:" + (e.message ?: "greška")
        }
    }
}
