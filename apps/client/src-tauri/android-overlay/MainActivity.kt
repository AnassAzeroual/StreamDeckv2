// Source of truth overlay: apps/client/src-tauri/android-overlay/MainActivity.kt.
// Copy over this file if gen/android is ever regenerated.
package com.streamdeck.client

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.media.AudioManager
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Bundle
import android.os.VibrationEffect
import android.os.Vibrator
import android.os.VibratorManager
import android.util.Log
import android.view.WindowManager
import android.webkit.JavascriptInterface
import android.webkit.WebView
import android.widget.Toast
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.ContextCompat

/**
 * StreamDeck Android entry point.
 *
 * Tauri's generated `TauriActivity` already owns WebView + plugin lifecycle; here we add the two
 * Android networking prerequisites for local discovery and control:
 *
 * 1. Android 17 (API 37)+ local-network protection: with targetSdk 37, mDNS and QUIC/UDP to LAN
 *    addresses are blocked until `ACCESS_LOCAL_NETWORK` (runtime, "Nearby devices" group) is
 *    granted. We request it once at launch on API 37+ only. On Android 15/16 the permission does
 *    not exist and the request is skipped; `INTERNET` is sufficient there.
 * 2. Wi-Fi multicast: the Wi-Fi stack filters multicast/broadcast frames not addressed to this
 *    device. mDNS answers never arrive unless a non-reference-counted `MulticastLock` is held.
 *    The lock is acquired in `onResume` and released in `onPause`, so it is only held while the
 *    deck is in the foreground (documented battery cost; auto-released if the process dies).
 * 3. Screen awake: `FLAG_KEEP_SCREEN_ON` is set on the activity window in `onResume` and cleared
 *    in `onPause`. The display therefore stays on while the deck is in use (no screen timeout,
 *    no permission needed) and returns to the normal timeout when the user leaves or exits the
 *    app. It does not override a manual power-button press. The Settings page can toggle it
 *    On/Off through the `StreamDeckNative` JavaScript bridge; the choice is persisted in
 *    SharedPreferences (default On) and applied immediately.
 *
 * Denial is surfaced with a Toast and logged; discovery/connection failures in the UI repeat the
 * "allow Nearby devices" guidance. We do not crash or loop the prompt.
 */
class MainActivity : TauriActivity() {
    private var multicastLock: WifiManager.MulticastLock? = null
    private val prefs by lazy { getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE) }
    @Volatile
    private var keepScreenOnEnabled = true

    private inner class KeepScreenBridge {
        @JavascriptInterface
        fun getKeepScreenOn(): Boolean = keepScreenOnEnabled

        @JavascriptInterface
        fun setKeepScreenOn(enabled: Boolean) {
            runOnUiThread {
                keepScreenOnEnabled = enabled
                prefs.edit().putBoolean(KEY_KEEP_SCREEN_ON, enabled).apply()
                applyKeepScreenOn()
            }
        }

        /**
         * Key-press feedback policy:
         * - ringer NORMAL: "sound" -> the web layer plays the click asset;
         * - ringer VIBRATE: perform a quick haptic pulse and return "vibrate"
         *   (the web layer skips audio);
         * - ringer SILENT: return "silent" (no sound, no vibration).
         */
        @JavascriptInterface
        fun keyFeedback(): String {
            val audio = getSystemService(Context.AUDIO_SERVICE) as? AudioManager
            return when (audio?.ringerMode) {
                AudioManager.RINGER_MODE_SILENT -> "silent"
                AudioManager.RINGER_MODE_VIBRATE -> {
                    vibrateKey()
                    "vibrate"
                }
                else -> "sound"
            }
        }
    }

    /** Short, crisp tick for vibrate mode; respects the system vibrator. */
    private fun vibrateKey() {
        try {
            val vibrator: Vibrator? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                (getSystemService(Context.VIBRATOR_MANAGER_SERVICE) as? VibratorManager)
                    ?.defaultVibrator
            } else {
                @Suppress("DEPRECATION")
                getSystemService(Context.VIBRATOR_SERVICE) as? Vibrator
            }
            if (vibrator == null || !vibrator.hasVibrator()) return
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                vibrator.vibrate(VibrationEffect.createOneShot(KEY_VIBRATE_MS, KEY_VIBRATE_AMPLITUDE))
            } else {
                @Suppress("DEPRECATION")
                vibrator.vibrate(KEY_VIBRATE_MS)
            }
        } catch (error: Exception) {
            Log.w(TAG, "Key vibration failed", error)
        }
    }

    private val localNetworkPermission =
        registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
            if (granted) {
                Log.i(TAG, "ACCESS_LOCAL_NETWORK granted; local discovery and QUIC are available")
            } else {
                Log.w(TAG, "ACCESS_LOCAL_NETWORK denied; local network access is blocked on Android 17+")
                Toast.makeText(
                    applicationContext,
                    "Local network access is needed to find and control PCs. Allow Nearby devices for StreamDeck in Settings > Apps > Permissions.",
                    Toast.LENGTH_LONG,
                ).show()
            }
        }

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        keepScreenOnEnabled = prefs.getBoolean(KEY_KEEP_SCREEN_ON, true)
        if (Build.VERSION.SDK_INT >= 37 &&
            ContextCompat.checkSelfPermission(this, LOCAL_NETWORK_PERMISSION) !=
                PackageManager.PERMISSION_GRANTED
        ) {
            localNetworkPermission.launch(LOCAL_NETWORK_PERMISSION)
        }
    }

    override fun onWebViewCreate(webView: WebView) {
        super.onWebViewCreate(webView)
        webView.addJavascriptInterface(KeepScreenBridge(), "StreamDeckNative")
    }

    override fun onResume() {
        super.onResume()
        // Respect the Settings toggle (default On); cleared in onPause so the normal
        // screen timeout resumes as soon as the user leaves or exits the app.
        keepScreenOnEnabled = prefs.getBoolean(KEY_KEEP_SCREEN_ON, true)
        applyKeepScreenOn()
        acquireMulticastLock()
    }

    override fun onPause() {
        releaseMulticastLock()
        window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        super.onPause()
    }

    private fun applyKeepScreenOn() {
        if (keepScreenOnEnabled) {
            window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        } else {
            window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        }
    }

    private fun acquireMulticastLock() {
        if (multicastLock?.isHeld == true) return
        try {
            val wifi = applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
            if (wifi == null) {
                Log.w(TAG, "No WifiManager on this device; mDNS discovery will not resolve")
                return
            }
            multicastLock = wifi.createMulticastLock(TAG).apply {
                setReferenceCounted(false)
                acquire()
            }
            Log.i(TAG, "Wi-Fi multicast lock acquired; mDNS discovery ready")
        } catch (error: Exception) {
            // OEMs/degraded devices may refuse the lock; discovery degrades, the app keeps running.
            Log.w(TAG, "Could not acquire the Wi-Fi multicast lock", error)
        }
    }

    private fun releaseMulticastLock() {
        try {
            multicastLock?.takeIf { it.isHeld }?.release()
        } catch (error: Exception) {
            Log.w(TAG, "Could not release the Wi-Fi multicast lock", error)
        } finally {
            multicastLock = null
        }
    }

    companion object {
        private const val TAG = "streamdeck-mdns"
        private const val LOCAL_NETWORK_PERMISSION = "android.permission.ACCESS_LOCAL_NETWORK"
        private const val PREFS_NAME = "streamdeck"
        private const val KEY_KEEP_SCREEN_ON = "keep_screen_on"
        private const val KEY_VIBRATE_MS = 18L
        // Amplitude 0..255; a light, quick tick rather than a harsh buzz.
        private const val KEY_VIBRATE_AMPLITUDE = 150
    }
}
