package io.github.chlebqowy.naron

import android.app.Activity
import android.content.Intent

/**
 * The home screen when Naron is the home app (off until Settings > Look > Home app turns it on):
 * brings [EguiActivity] to the front with Apps open. [EguiActivity] can't be the home activity
 * itself: Android keeps home in a task of its own and would create a second instance for it, and
 * the Rust event loop exists once per process.
 */
class HomeActivity : Activity() {
    override fun onResume() {
        super.onResume()
        startActivity(
            Intent(this, EguiActivity::class.java)
                .setAction(EguiActivity.ACTION_APPS)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_NO_ANIMATION),
        )
    }
}
