package io.github.chlebqowy.naron

import android.app.Activity
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.Canvas
import org.json.JSONArray
import java.nio.ByteBuffer

/** The phone's launchable apps and the home-app switch (Rust: `android-egui/src/apps.rs`). */
object Apps {
    private val launcherIntent get() = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
    private val homeIntent get() = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_HOME)

    /** `[[label, component], …]` of every launcher entry but Naron's own. */
    fun list(context: Context): String {
        val pm = context.packageManager
        val out = JSONArray()
        for (app in pm.queryIntentActivities(launcherIntent, 0)) {
            val info = app.activityInfo
            if (info.packageName == context.packageName) continue
            out.put(JSONArray().put(app.loadLabel(pm).toString()).put(ComponentName(info.packageName, info.name).flattenToString()))
        }
        return out.toString()
    }

    /** The icon as premultiplied RGBA, [px] square; empty if the app is gone. */
    fun icon(context: Context, component: String, px: Int): ByteArray = runCatching {
        val name = ComponentName.unflattenFromString(component) ?: return ByteArray(0)
        val icon = context.packageManager.getActivityIcon(name)
        val bitmap = Bitmap.createBitmap(px, px, Bitmap.Config.ARGB_8888)
        icon.setBounds(0, 0, px, px)
        icon.draw(Canvas(bitmap))
        ByteArray(px * px * 4).also {
            bitmap.copyPixelsToBuffer(ByteBuffer.wrap(it))
            bitmap.recycle()
        }
    }.getOrDefault(ByteArray(0))

    fun launch(activity: Activity, component: String): Boolean = runCatching {
        activity.startActivity(
            launcherIntent
                .setComponent(ComponentName.unflattenFromString(component))
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_RESET_TASK_IF_NEEDED),
        )
    }.isSuccess

    fun isHome(context: Context): Boolean =
        context.packageManager.resolveActivity(homeIntent, PackageManager.MATCH_DEFAULT_ONLY)?.activityInfo?.packageName == context.packageName

    /** Offers (or stops offering) Naron as a home app. */
    fun offerAsHome(context: Context, on: Boolean) = context.packageManager.setComponentEnabledSetting(
        ComponentName(context, HomeActivity::class.java),
        if (on) PackageManager.COMPONENT_ENABLED_STATE_ENABLED else PackageManager.COMPONENT_ENABLED_STATE_DISABLED,
        PackageManager.DONT_KILL_APP,
    )
}
