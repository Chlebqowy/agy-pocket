package com.agypocket.app

import android.annotation.SuppressLint
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.util.Base64
import android.webkit.JavascriptInterface
import android.webkit.MimeTypeMap
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Toast
import androidx.activity.OnBackPressedCallback
import androidx.appcompat.app.AppCompatActivity
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import androidx.webkit.WebViewAssetLoader
import org.json.JSONObject
import java.io.File
import java.net.HttpURLConnection
import java.net.URL

class MainActivity : AppCompatActivity() {

    private lateinit var webView: WebView

    companion object {
        private const val PERMISSION_TERMUX_RUN = "com.termux.permission.RUN_COMMAND"
        private const val REQ_TERMUX_PERM = 1001
        private const val PREFS_NAME = "orbit_prefs"
        private const val KEY_LAST_SYNCED_BUILD = "last_synced_bridge_build"
        private const val TERMUX_BRIDGE_SCRIPT =
            "/data/data/com.termux/files/home/.agy-pocket/start-bridge.sh"
        private const val TERMUX_SETUP_SCRIPT =
            "/data/data/com.termux/files/home/.agy-pocket/bridge/termux-setup.sh"
    }

    private fun readBundledBuildTag(): String {
        return try {
            assets.open("bridge/bridge-version.txt").bufferedReader().use { it.readText().trim() }
        } catch (_: Exception) {
            try {
                val pInfo = packageManager.getPackageInfo(packageName, 0)
                pInfo.versionName ?: "0.3.0"
            } catch (_: Exception) {
                "0.3.0"
            }
        }
    }

    private fun maybeAutoSyncTermuxOnAppUpdate(bridge: AndroidBridgeImpl) {
        val currentTag = readBundledBuildTag()
        val prefs = getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        val lastTag = prefs.getString(KEY_LAST_SYNCED_BUILD, "") ?: ""
        if (currentTag.isNotBlank() && currentTag != lastTag) {
            prefs.edit().putString(KEY_LAST_SYNCED_BUILD, currentTag).apply()
            // Best-effort copy bundled bridge assets to /sdcard/agy-pocket-bridge when storage allows
            try {
                val stage = File("/sdcard/agy-pocket-bridge")
                if (stage.exists() && stage.canWrite()) {
                    val list = assets.list("bridge") ?: emptyArray()
                    for (name in list) {
                        assets.open("bridge/$name").use { inp ->
                            File(stage, name).outputStream().use { out -> inp.copyTo(out) }
                        }
                    }
                }
            } catch (_: Exception) {
                // Scoped storage may block direct /sdcard write; WebView WS bridge:update_files handles it automatically
            }
            // Automatically run Termux setup & restart bridge after APK update
            bridge.runTermuxSetup()
        }
    }

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        // Request Termux RUN_COMMAND permission on first launch if Termux is installed
        if (ContextCompat.checkSelfPermission(this, PERMISSION_TERMUX_RUN)
            != PackageManager.PERMISSION_GRANTED
        ) {
            ActivityCompat.requestPermissions(
                this,
                arrayOf(PERMISSION_TERMUX_RUN),
                REQ_TERMUX_PERM
            )
        }

        val androidBridge = AndroidBridgeImpl(this)
        maybeAutoSyncTermuxOnAppUpdate(androidBridge)

        val assetLoader = WebViewAssetLoader.Builder()
            .addPathHandler("/assets/", WebViewAssetLoader.AssetsPathHandler(this))
            .build()

        webView = WebView(this).apply {
            setBackgroundColor(0xFF0B0D1C.toInt())
            settings.javaScriptEnabled = true
            settings.domStorageEnabled = true
            settings.databaseEnabled = true
            settings.allowFileAccess = false
            settings.mixedContentMode = android.webkit.WebSettings.MIXED_CONTENT_ALWAYS_ALLOW
            addJavascriptInterface(androidBridge, "AndroidBridge")

            webChromeClient = WebChromeClient()
            webViewClient = object : WebViewClient() {
                override fun shouldInterceptRequest(
                    view: WebView,
                    request: WebResourceRequest
                ): WebResourceResponse? {
                    return assetLoader.shouldInterceptRequest(request.url)
                }

                override fun shouldOverrideUrlLoading(
                    view: WebView,
                    request: WebResourceRequest
                ): Boolean {
                    val url = request.url.toString()
                    if (url.startsWith("https://appassets.androidplatform.net/")) {
                        return false
                    }
                    startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
                    return true
                }
            }
        }

        setContentView(webView)
        webView.loadUrl("https://appassets.androidplatform.net/assets/web/index.html")

        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                if (webView.canGoBack()) {
                    webView.goBack()
                } else {
                    isEnabled = false
                    onBackPressedDispatcher.onBackPressed()
                }
            }
        })
    }

    private class AndroidBridgeImpl(private val ctx: Context) {

        @JavascriptInterface
        fun startTermuxBridge(): Boolean {
            return runTermuxScript(TERMUX_BRIDGE_SCRIPT, null)
        }

        @JavascriptInterface
        fun restartTermuxBridge(): Boolean {
            return runTermuxScript(TERMUX_BRIDGE_SCRIPT, arrayOf("--restart"))
        }

        @JavascriptInterface
        fun runTermuxSetup(): Boolean {
            // Try /sdcard/agy-pocket-bridge/termux-setup.sh first (if present), else ~/.agy-pocket/bridge/termux-setup.sh
            return runTermuxScript(
                "/data/data/com.termux/files/usr/bin/bash",
                arrayOf(
                    "-lc",
                    "if [ -f /sdcard/agy-pocket-bridge/termux-setup.sh ]; then bash /sdcard/agy-pocket-bridge/termux-setup.sh; elif [ -f $TERMUX_SETUP_SCRIPT ]; then bash $TERMUX_SETUP_SCRIPT; else $TERMUX_BRIDGE_SCRIPT --restart; fi"
                )
            )
        }

        @JavascriptInterface
        fun getAppBuildTag(): String {
            return try {
                ctx.assets.open("bridge/bridge-version.txt").bufferedReader().use { it.readText().trim() }
            } catch (_: Exception) {
                ""
            }
        }

        @JavascriptInterface
        fun getBundledBridgeJson(): String {
            return try {
                val obj = JSONObject()
                val names = ctx.assets.list("bridge") ?: emptyArray()
                for (name in names) {
                    val bytes = ctx.assets.open("bridge/$name").use { it.readBytes() }
                    obj.put(name, Base64.encodeToString(bytes, Base64.NO_WRAP))
                }
                obj.toString()
            } catch (_: Exception) {
                "{}"
            }
        }

        private fun runTermuxScript(path: String, args: Array<String>?): Boolean {
            return try {
                val intent = Intent().apply {
                    setClassName("com.termux", "com.termux.app.RunCommandService")
                    action = "com.termux.RUN_COMMAND"
                    putExtra("com.termux.RUN_COMMAND_PATH", path)
                    if (args != null) {
                        putExtra("com.termux.RUN_COMMAND_ARGUMENTS", args)
                    }
                    putExtra("com.termux.RUN_COMMAND_WORKDIR", "/data/data/com.termux/files/home")
                    putExtra("com.termux.RUN_COMMAND_BACKGROUND", true)
                    putExtra("com.termux.RUN_COMMAND_SESSION_ACTION", "0")
                }
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    ctx.startForegroundService(intent)
                } else {
                    ctx.startService(intent)
                }
                true
            } catch (_: Exception) {
                false
            }
        }

        @JavascriptInterface
        fun openTermux(): Boolean {
            return try {
                val launch = ctx.packageManager.getLaunchIntentForPackage("com.termux")
                if (launch != null) {
                    launch.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    ctx.startActivity(launch)
                    true
                } else {
                    false
                }
            } catch (_: Exception) {
                false
            }
        }

        @JavascriptInterface
        fun copyToClipboard(text: String) {
            val cm = ctx.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
            cm.setPrimaryClip(ClipData.newPlainText("agy-pocket", text))
        }

        @JavascriptInterface
        fun openRemoteFile(downloadUrl: String, fileName: String, mimeType: String, authToken: String): Boolean {
            Thread {
                try {
                    val conn = (URL(downloadUrl).openConnection() as HttpURLConnection).apply {
                        connectTimeout = 8000
                        readTimeout = 20000
                        if (authToken.isNotBlank()) {
                            setRequestProperty("Authorization", "Bearer $authToken")
                        }
                    }
                    val code = conn.responseCode
                    if (code !in 200..299) {
                        throw RuntimeException("HTTP $code")
                    }
                    val safeName = fileName.replace(Regex("[^A-Za-z0-9._-]"), "_").ifBlank { "file.txt" }
                    val dir = File(ctx.cacheDir, "shared").apply { mkdirs() }
                    val outFile = File(dir, safeName)
                    conn.inputStream.use { input ->
                        outFile.outputStream().use { output ->
                            input.copyTo(output)
                        }
                    }
                    conn.disconnect()

                    val uri = FileProvider.getUriForFile(ctx, "${ctx.packageName}.fileprovider", outFile)
                    val ext = safeName.substringAfterLast('.', "").lowercase()
                    val guessed = MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext)
                    val resolvedMime = when {
                        mimeType.isNotBlank() && mimeType != "application/octet-stream" -> mimeType
                        !guessed.isNullOrBlank() -> guessed
                        else -> "text/plain"
                    }

                    val intent = Intent(Intent.ACTION_VIEW).apply {
                        setDataAndType(uri, resolvedMime)
                        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
                    }
                    try {
                        ctx.startActivity(intent)
                    } catch (_: Exception) {
                        val fallback = Intent(Intent.ACTION_VIEW).apply {
                            setDataAndType(uri, "*/*")
                            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
                        }
                        val chooser = Intent.createChooser(fallback, "Open $safeName").apply {
                            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                        }
                        ctx.startActivity(chooser)
                    }
                } catch (e: Exception) {
                    (ctx as? AppCompatActivity)?.runOnUiThread {
                        Toast.makeText(ctx, "Could not open file: ${e.message}", Toast.LENGTH_LONG).show()
                    }
                }
            }.start()
            return true
        }

        @JavascriptInterface
        fun getPlatformInfo(): String {
            return """{"os":"android","sdk":${Build.VERSION.SDK_INT},"model":"${Build.MODEL}"}"""
        }
    }
}
