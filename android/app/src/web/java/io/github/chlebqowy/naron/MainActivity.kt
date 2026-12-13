package io.github.chlebqowy.naron

import android.annotation.SuppressLint
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.OpenableColumns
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
import androidx.activity.result.contract.ActivityResultContracts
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
    private var pageLoaded = false

    /** A file opened/shared with Naron before the page could take it (JSON for the web app). */
    @Volatile
    private var pendingFileJson: String = ""

    /** Hybrid launch request from Naron (`EguiActivity`, PLAN A9) for TUI / Editor / Shell. */
    @Volatile
    private var pendingHybridJson: String = ""
    @Volatile
    private var hybridMode: Boolean = false

    private val pickDocument = registerForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            // Keep write access so Save works for picked files
            try {
                contentResolver.takePersistableUriPermission(
                    uri,
                    Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION
                )
            } catch (_: Exception) {
            }
            deliverFile(readOpenedFile(uri, writable = true))
        }
    }

    private fun displayName(uri: Uri): String {
        if (uri.scheme == "file") return uri.lastPathSegment ?: "file.txt"
        return try {
            contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                if (c.moveToFirst()) c.getString(0) else null
            } ?: (uri.lastPathSegment ?: "file.txt")
        } catch (_: Exception) {
            uri.lastPathSegment ?: "file.txt"
        }
    }

    /** Reads a text file for the Editor tab; binary and huge files come back with an error. */
    private fun readOpenedFile(uri: Uri, writable: Boolean): JSONObject {
        val out = JSONObject()
        out.put("uri", uri.toString())
        out.put("name", displayName(uri))
        out.put("mime", contentResolver.getType(uri) ?: "")
        try {
            val bytes = contentResolver.openInputStream(uri)?.use { input ->
                val buf = java.io.ByteArrayOutputStream()
                val chunk = ByteArray(64 * 1024)
                var total = 0
                while (true) {
                    val n = input.read(chunk)
                    if (n < 0) break
                    total += n
                    if (total > 8 * 1024 * 1024) throw RuntimeException("file is larger than 8 MB")
                    buf.write(chunk, 0, n)
                }
                buf.toByteArray()
            } ?: throw RuntimeException("could not open it")
            val head = bytes.copyOf(minOf(bytes.size, 8192))
            if (head.any { it == 0.toByte() }) throw RuntimeException("it looks like a binary file")
            out.put("text", String(bytes, Charsets.UTF_8))
            val canWrite = writable || (uri.scheme == "file" && File(uri.path ?: "").canWrite())
            out.put("writable", canWrite)
        } catch (e: Exception) {
            out.put("error", e.message ?: "could not read it")
        }
        return out
    }

    private fun deliverFile(obj: JSONObject) {
        val json = obj.toString()
        if (pageLoaded) {
            webView.evaluateJavascript(
                "window.__naronOpenFile ? window.__naronOpenFile($json) : 0",
                null
            )
        } else {
            pendingFileJson = json
        }
    }

    /** VIEW / EDIT / SEND intents from other apps ("Open with Naron", share sheet). */
    private fun handleFileIntent(intent: Intent?) {
        if (intent == null) return
        when (intent.action) {
            Intent.ACTION_VIEW, Intent.ACTION_EDIT -> {
                val uri = intent.data ?: return
                val writable = intent.action == Intent.ACTION_EDIT ||
                    (intent.flags and Intent.FLAG_GRANT_WRITE_URI_PERMISSION) != 0
                deliverFile(readOpenedFile(uri, writable))
            }
            Intent.ACTION_SEND -> {
                @Suppress("DEPRECATION")
                val stream = intent.getParcelableExtra<Uri>(Intent.EXTRA_STREAM)
                if (stream != null) {
                    deliverFile(readOpenedFile(stream, writable = false))
                } else {
                    val text = intent.getStringExtra(Intent.EXTRA_TEXT) ?: return
                    val obj = JSONObject()
                    obj.put("uri", "naron:shared-text")
                    obj.put("name", (intent.getStringExtra(Intent.EXTRA_SUBJECT) ?: "Shared text") + ".txt")
                    obj.put("text", text)
                    obj.put("writable", false)
                    deliverFile(obj)
                }
            }
        }
    }

    private fun handleHybridIntent(intent: Intent?) {
        val tab = intent?.getStringExtra("naron_tab") ?: return
        if (tab.isBlank()) return
        hybridMode = true
        val obj = JSONObject().apply {
            put("tab", tab)
            put("backend", intent.getStringExtra("naron_backend") ?: "")
            put("file", intent.getStringExtra("naron_file") ?: "")
            put("editorMode", intent.getStringExtra("naron_editor_mode") ?: "")
        }
        val json = obj.toString()
        if (pageLoaded) {
            webView.evaluateJavascript(
                "window.__naronHybridLaunch ? window.__naronHybridLaunch($json) : 0",
                null
            )
        } else {
            pendingHybridJson = json
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleHybridIntent(intent)
        handleFileIntent(intent)
    }

    companion object {
        private const val PERMISSION_TERMUX_RUN = Termux.PERMISSION_RUN
        private const val REQ_TERMUX_PERM = 1001
        private const val PREFS_NAME = "naron_prefs"
        private const val KEY_LAST_SYNCED_BUILD = "last_synced_bridge_build"
    }

    private fun readBundledBuildTag(): String {
        return try {
            assets.open("bridge/bridge-version.txt").bufferedReader().use { it.readText().trim() }
        } catch (_: Exception) {
            try {
                val pInfo = packageManager.getPackageInfo(packageName, 0)
                pInfo.versionName ?: "2.1.0"
            } catch (_: Exception) {
                "2.1.0"
            }
        }
    }

    private fun maybeAutoSyncTermuxOnAppUpdate(bridge: AndroidBridgeImpl) {
        val currentTag = readBundledBuildTag()
        val prefs = getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        val lastTag = prefs.getString(KEY_LAST_SYNCED_BUILD, "") ?: ""
        if (currentTag.isNotBlank() && currentTag != lastTag) {
            prefs.edit().putString(KEY_LAST_SYNCED_BUILD, currentTag).apply()
            // Only make sure the bridge is up. The web app compares build tags on connect and
            // pushes the bundled bridge itself (bridge:update_files), which installs and restarts
            // it. (A /sdcard staging copy used to win this race: scoped storage froze it at an old
            // version, and running setup from it overwrote the freshly pushed bridge.)
            bridge.startTermuxBridge()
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
                override fun onPageFinished(view: WebView, url: String) {
                    super.onPageFinished(view, url)
                    pageLoaded = true
                }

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
        handleHybridIntent(intent)
        handleFileIntent(intent)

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
        fun startTermuxBridge(): Boolean = Termux.startBridge(ctx)

        @JavascriptInterface
        fun restartTermuxBridge(): Boolean = Termux.startBridge(ctx, restart = true)

        @JavascriptInterface
        fun runTermuxSetup(): Boolean = Termux.runSetup(ctx)

        @JavascriptInterface
        fun getAppBuildTag(): String = Termux.bundledBuildTag(ctx)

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

        /** First-time Termux setup with the bundled bridge (see [Termux.bootstrap]). */
        @JavascriptInterface
        fun bootstrapTermux(): Boolean = Termux.bootstrap(ctx)

        @JavascriptInterface
        fun openTermux(): Boolean = Termux.open(ctx)

        @JavascriptInterface
        fun copyToClipboard(text: String) = Termux.copyToClipboard(ctx, text)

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
        fun openUrl(url: String): Boolean {
            return try {
                ctx.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                true
            } catch (_: Exception) {
                false
            }
        }

        @JavascriptInterface
        fun pickFile(): Boolean {
            val act = ctx as? MainActivity ?: return false
            act.runOnUiThread { act.pickDocument.launch(arrayOf("*/*")) }
            return true
        }

        @JavascriptInterface
        fun writeContentUri(uri: String, text: String): Boolean {
            return try {
                val u = Uri.parse(uri)
                if (u.scheme == "naron" || u.scheme == "orbit") return false
                ctx.contentResolver.openOutputStream(u, "wt")?.use { it.write(text.toByteArray(Charsets.UTF_8)) }
                    ?: return false
                true
            } catch (_: Exception) {
                false
            }
        }

        @JavascriptInterface
        fun takePendingFile(): String {
            val act = ctx as? MainActivity ?: return ""
            val json = act.pendingFileJson
            act.pendingFileJson = ""
            return json
        }

        @JavascriptInterface
        fun takeHybridLaunch(): String {
            val act = ctx as? MainActivity ?: return ""
            val json = act.pendingHybridJson
            act.pendingHybridJson = ""
            return json
        }

        @JavascriptInterface
        fun returnToNativeChat(): Boolean {
            val act = ctx as? MainActivity ?: return false
            if (!act.hybridMode) return false
            act.runOnUiThread { act.finish() }
            return true
        }

        @JavascriptInterface
        fun getPlatformInfo(): String {
            return """{"os":"android","sdk":${Build.VERSION.SDK_INT},"model":"${Build.MODEL}"}"""
        }
    }
}
