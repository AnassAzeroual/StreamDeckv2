// Source of truth overlay: apps/client/src-tauri/android-overlay/MainActivity.kt.
// Copy over this file if gen/android is ever regenerated.
package com.streamdeck.client

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.content.pm.Signature
import android.media.AudioManager
import android.net.Uri
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Bundle
import android.os.VibrationEffect
import android.os.Vibrator
import android.os.VibratorManager
import android.provider.Settings
import android.util.Log
import android.view.WindowManager
import android.webkit.JavascriptInterface
import android.webkit.WebView
import android.widget.Toast
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import org.json.JSONArray
import org.json.JSONObject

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

        /** Polled JSON snapshot of the GitHub release update state. */
        @JavascriptInterface
        fun getUpdateStatus(): String = updateStatusJson()

        /** Start a background check of the latest public GitHub release. */
        @JavascriptInterface
        fun checkForUpdate() {
            startUpdateCheck()
        }

        /**
         * If an update is available, download and verify its APK. If it is
         * already downloaded (or install permission was just requested), open
         * the Android package installer again.
         */
        @JavascriptInterface
        fun downloadAndInstallUpdate() {
            startUpdateDownloadOrInstall()
        }

        /**
         * Make a version announced by the connected server available for
         * download without calling the rate-limited GitHub API. The native
         * installer still downloads from the allowlisted GitHub release URL and
        * validates the APK signature and version before installing.
         */
        @JavascriptInterface
        fun applyUpdateHint(version: String, releaseName: String, releaseUrl: String): String =
            if (applyServerUpdateHint(version, releaseName, releaseUrl)) "ok" else "rejected"
    }

    private data class UpdateInfo(
        val phase: String = "idle",
        val currentVersion: String = BuildConfig.VERSION_NAME,
        val latestVersion: String? = null,
        val releaseName: String? = null,
        val releaseUrl: String? = null,
        val assetName: String? = null,
        val assetUrl: String? = null,
        val assetDigest: String? = null,
        val bytesDownloaded: Long = 0,
        val totalBytes: Long = 0,
        val error: String? = null,
        val message: String? = null,
    )

    private val updateLock = Any()
    @Volatile
    private var updateInfo = UpdateInfo()
    private var pendingInstallPath: String? = null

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

    private fun updateStatusJson(): String = synchronized(updateLock) {
        val info = updateInfo
        JSONObject().apply {
            put("phase", info.phase)
            put("currentVersion", info.currentVersion)
            put("latestVersion", info.latestVersion ?: JSONObject.NULL)
            put("releaseName", info.releaseName ?: JSONObject.NULL)
            put("releaseUrl", info.releaseUrl ?: JSONObject.NULL)
            put("assetName", info.assetName ?: JSONObject.NULL)
            put("bytesDownloaded", info.bytesDownloaded)
            put("totalBytes", info.totalBytes)
            put("error", info.error ?: JSONObject.NULL)
            put("message", info.message ?: JSONObject.NULL)
        }.toString()
    }

    private fun failUpdate(message: String) {
        synchronized(updateLock) {
            updateInfo = updateInfo.copy(phase = "error", error = message, message = null)
        }
        Log.w(TAG_UPDATE, message)
    }

    /** A failed background check must not erase an update already offered by the server hint. */
    private fun failUpdateCheck(message: String) {
        synchronized(updateLock) {
            if (updateInfo.phase == "checking") {
                updateInfo = updateInfo.copy(phase = "error", error = message, message = null)
            }
        }
        Log.w(TAG_UPDATE, message)
    }

    /**
     * Check the latest public GitHub release. This runs off the UI thread and
     * publishes its state for the web UI to poll through getUpdateStatus().
     */
    private fun startUpdateCheck() {
        synchronized(updateLock) {
            when (updateInfo.phase) {
                "checking", "available", "downloading", "ready", "permission", "installing" -> return
            }
            updateInfo = UpdateInfo(phase = "checking")
        }
        Thread({ performUpdateCheck() }, "streamdeck-update-check").start()
    }

    private fun performUpdateCheck() {
        try {
            val connection =
                URL(LATEST_RELEASE_URL).openConnection() as HttpURLConnection
            connection.requestMethod = "GET"
            connection.connectTimeout = 8_000
            connection.readTimeout = 12_000
            connection.instanceFollowRedirects = true
            connection.setRequestProperty("Accept", "application/vnd.github+json")
            connection.setRequestProperty(
                "User-Agent",
                "StreamDeck-Android/${BuildConfig.VERSION_NAME}",
            )
            try {
                val code = connection.responseCode
                if (code != 200) {
                    throw IOException("GitHub update check returned HTTP $code")
                }
                val body = connection.inputStream.bufferedReader(Charsets.UTF_8)
                    .use { it.readText() }
                val release = JSONObject(body)
                val tag = release.optString("tag_name").trim()
                if (tag.isBlank()) throw IOException("Latest release has no tag")
                val latest = normalizeVersion(tag)
                val releaseUrl = release.optString("html_url").takeIf { it.isNotBlank() }
                val releaseName = release.optString("name").takeIf { it.isNotBlank() }
                if (!isVersionNewer(latest, BuildConfig.VERSION_NAME)) {
                    synchronized(updateLock) {
                        if (updateInfo.phase == "checking") {
                            updateInfo = updateInfo.copy(
                                phase = "up_to_date",
                                latestVersion = latest,
                                releaseName = releaseName,
                                releaseUrl = releaseUrl,
                            )
                        }
                    }
                    Log.i(
                        TAG_UPDATE,
                        "update check: current=${BuildConfig.VERSION_NAME} latest=$latest -> up_to_date",
                    )
                    return
                }
                val asset = findAndroidAsset(release.optJSONArray("assets"), latest)
                    ?: throw IOException("Release $tag has no Android APK asset")
                val assetName = asset.optString("name")
                val assetUrl = asset.optString("browser_download_url")
                if (!isAllowedUpdateAssetUrl(assetUrl)) {
                    throw IOException("Release $tag has an unexpected download URL")
                }
                val digest = asset.optString("digest")
                    .takeIf { it.startsWith("sha256:", ignoreCase = true) }
                synchronized(updateLock) {
                    if (updateInfo.phase == "checking") {
                        updateInfo = UpdateInfo(
                            phase = "available",
                            currentVersion = BuildConfig.VERSION_NAME,
                            latestVersion = latest,
                            releaseName = releaseName,
                            releaseUrl = releaseUrl,
                            assetName = assetName,
                            assetUrl = assetUrl,
                            assetDigest = digest,
                        )
                    }
                }
                Log.i(
                    TAG_UPDATE,
                    "update check: current=${BuildConfig.VERSION_NAME} latest=$latest -> available ($assetName)",
                )
            } finally {
                connection.disconnect()
            }
        } catch (error: Exception) {
            failUpdateCheck("Update check failed: ${error.message ?: error.javaClass.simpleName}")
        }
    }

    private fun applyServerUpdateHint(
        version: String,
        releaseName: String,
        releaseUrl: String,
    ): Boolean {
        Log.i(
            TAG_UPDATE,
            "server hint: requested=$version installed=${BuildConfig.VERSION_NAME} " +
                "phase=${updateInfo.phase} latest=${updateInfo.latestVersion}",
        )
        val normalized = normalizeVersion(version)
        if (!isVersionNewer(normalized, BuildConfig.VERSION_NAME)) {
            Log.w(TAG_UPDATE, "server hint rejected: $normalized is not newer than installed")
            return false
        }
        val assetName = "streamDeckv2-android-$normalized.apk"
        val assetUrl =
            "https://github.com/AnassAzeroual/StreamDeckv2/releases/download/v$normalized/$assetName"
        if (!isAllowedUpdateAssetUrl(assetUrl)) {
            Log.w(TAG_UPDATE, "server hint rejected: asset URL not allowed: $assetUrl")
            return false
        }
        synchronized(updateLock) {
            if (
                updateInfo.phase in
                    setOf("downloading", "ready", "permission", "installing")
            ) {
                Log.w(TAG_UPDATE, "server hint rejected: phase=${updateInfo.phase} is busy")
                return false
            }
            val currentLatest = updateInfo.latestVersion
            if (
                updateInfo.phase == "available" &&
                currentLatest != null &&
                !isVersionNewer(normalized, currentLatest)
            ) {
                return true
            }
            updateInfo = UpdateInfo(
                phase = "available",
                currentVersion = BuildConfig.VERSION_NAME,
                latestVersion = normalized,
                releaseName = releaseName.takeIf { it.isNotBlank() },
                releaseUrl = releaseUrl.takeIf { it.isNotBlank() },
                assetName = assetName,
                assetUrl = assetUrl,
                assetDigest = null,
                message = "Update offered by the connected server",
            )
        }
        Log.i(TAG_UPDATE, "update hint from server: latest=$normalized ($assetName)")
        return true
    }

    private fun normalizeVersion(tag: String): String =
        tag.trim().removePrefix("v").removePrefix("V")

    private fun parseVersion(value: String): IntArray? {
        val core = normalizeVersion(value)
            .substringBefore('-')
            .substringBefore('+')
        if (core.isBlank()) return null
        val parts = core.split('.')
        val numbers = IntArray(parts.size)
        for (index in parts.indices) {
            val number = parts[index].toIntOrNull() ?: return null
            if (number < 0) return null
            numbers[index] = number
        }
        return numbers
    }

    private fun isVersionNewer(candidate: String, current: String): Boolean {
        val newer = parseVersion(candidate) ?: return false
        val installed = parseVersion(current) ?: return false
        for (index in 0 until maxOf(newer.size, installed.size)) {
            val a = newer.getOrElse(index) { 0 }
            val b = installed.getOrElse(index) { 0 }
            if (a != b) return a > b
        }
        return false
    }

    private fun findAndroidAsset(assets: JSONArray?, version: String): JSONObject? {
        if (assets == null) return null
        val exactName = "streamDeckv2-android-$version.apk"
        var fallback: JSONObject? = null
        for (index in 0 until assets.length()) {
            val asset = assets.optJSONObject(index) ?: continue
            val name = asset.optString("name")
            if (name == exactName) return asset
            if (
                fallback == null &&
                Regex("^streamDeckv2-android-\\d+(?:\\.\\d+)*\\.apk$").matches(name)
            ) {
                fallback = asset
            }
        }
        return fallback
    }

    private fun isAllowedUpdateAssetUrl(url: String): Boolean {
        val uri = Uri.parse(url)
        return uri.scheme == "https" &&
            uri.host.equals("github.com", ignoreCase = true) &&
            uri.path?.contains("/AnassAzeroual/StreamDeckv2/releases/download/") == true
    }

    private fun startUpdateDownloadOrInstall() {
        var action = ""
        synchronized(updateLock) {
            Log.i(
                TAG_UPDATE,
                "update action requested: phase=${updateInfo.phase} latest=${updateInfo.latestVersion}",
            )
            when (updateInfo.phase) {
                "available" -> {
                    updateInfo = updateInfo.copy(
                        phase = "downloading",
                        bytesDownloaded = 0,
                        totalBytes = 0,
                        error = null,
                        message = null,
                    )
                    action = "download"
                }
                "ready", "permission", "installing" -> action = "install"
                else -> return
            }
        }
        if (action == "download") {
            Log.i(TAG_UPDATE, "update download starting: url=${updateInfo.assetUrl}")
            Thread({ performUpdateDownload() }, "streamdeck-update-download").start()
        } else {
            runOnUiThread { installDownloadedUpdate() }
        }
    }

    private fun performUpdateDownload() {
        val snapshot = synchronized(updateLock) { updateInfo }
        val latest = snapshot.latestVersion
        val assetUrl = snapshot.assetUrl
        Log.i(TAG_UPDATE, "update download worker: latest=$latest asset=$assetUrl")
        if (
            latest.isNullOrBlank() ||
            assetUrl.isNullOrBlank() ||
            !isAllowedUpdateAssetUrl(assetUrl)
        ) {
            failUpdate("Update download URL is missing or invalid")
            return
        }
        val directory = File(cacheDir, "updates").apply { mkdirs() }
        val target = File(directory, "streamdeck-update.apk")
        val part = File(directory, "streamdeck-update.apk.part")
        try {
            part.delete()
            target.delete()
            val connection = URL(assetUrl).openConnection() as HttpURLConnection
            connection.requestMethod = "GET"
            connection.connectTimeout = 12_000
            connection.readTimeout = 30_000
            connection.instanceFollowRedirects = true
            connection.setRequestProperty(
                "User-Agent",
                "StreamDeck-Android/${BuildConfig.VERSION_NAME}",
            )
            try {
                val code = connection.responseCode
                Log.i(TAG_UPDATE, "update download response: HTTP $code length=${connection.contentLengthLong}")
                if (code != 200) throw IOException("Update download returned HTTP $code")
                val total = connection.contentLengthLong.takeIf { it > 0 } ?: 0L
                val digest = MessageDigest.getInstance("SHA-256")
                var downloaded = 0L
                var lastReport = 0L
                connection.inputStream.use { input ->
                    part.outputStream().use { output ->
                        val buffer = ByteArray(64 * 1024)
                        while (true) {
                            val read = input.read(buffer)
                            if (read < 0) break
                            output.write(buffer, 0, read)
                            digest.update(buffer, 0, read)
                            downloaded += read
                            if (downloaded - lastReport >= 128 * 1024) {
                                lastReport = downloaded
                                synchronized(updateLock) {
                                    if (updateInfo.phase == "downloading") {
                                        updateInfo = updateInfo.copy(
                                            bytesDownloaded = downloaded,
                                            totalBytes = total,
                                        )
                                    }
                                }
                            }
                        }
                    }
                }
                val actualDigest = digest.digest().joinToString("") {
                    "%02x".format(it.toInt() and 0xff)
                }
                val expectedDigest = snapshot.assetDigest
                    ?.removePrefix("sha256:")
                    ?.lowercase()
                if (
                    !expectedDigest.isNullOrEmpty() &&
                    actualDigest != expectedDigest
                ) {
                    throw IOException("Downloaded APK failed the SHA-256 integrity check")
                }
                if (!part.renameTo(target)) {
                    part.copyTo(target, overwrite = true)
                    part.delete()
                }
                validateDownloadedApk(target, latest)
                synchronized(updateLock) {
                    if (updateInfo.phase == "downloading") {
                        updateInfo = updateInfo.copy(
                            phase = "ready",
                            bytesDownloaded = downloaded,
                            totalBytes = if (total > 0) total else downloaded,
                            error = null,
                            message = "Update downloaded. Opening the installer…",
                        )
                    }
                }
                runOnUiThread { installDownloadedUpdate() }
            } finally {
                connection.disconnect()
            }
        } catch (error: Exception) {
            part.delete()
            failUpdate("Update download failed: ${error.message ?: error.javaClass.simpleName}")
        }
    }

    private fun validateDownloadedApk(file: File, expectedVersion: String) {
        val manager = packageManager
        @Suppress("DEPRECATION")
        val flags = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            PackageManager.GET_SIGNING_CERTIFICATES
        } else {
            PackageManager.GET_SIGNATURES
        }
        @Suppress("DEPRECATION")
        val archive = manager.getPackageArchiveInfo(file.absolutePath, flags)
            ?: throw IOException("Downloaded file is not a valid Android APK")
        if (archive.packageName != packageName) {
            throw IOException("Downloaded APK has the wrong package name")
        }
        if ((archive.versionName ?: "") != expectedVersion) {
            throw IOException(
                "Downloaded APK version ${archive.versionName} does not match release $expectedVersion",
            )
        }
        @Suppress("DEPRECATION")
        val installed = manager.getPackageInfo(packageName, flags)
        val newCode = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            archive.longVersionCode
        } else {
            @Suppress("DEPRECATION")
            archive.versionCode.toLong()
        }
        val installedCode = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            installed.longVersionCode
        } else {
            @Suppress("DEPRECATION")
            installed.versionCode.toLong()
        }
        if (newCode <= installedCode) {
            throw IOException("Downloaded APK is not newer than the installed app")
        }
        val archiveCerts = signerFingerprints(archive)
        val installedCerts = signerFingerprints(installed)
        if (archiveCerts.isEmpty() || installedCerts.isEmpty()) {
            throw IOException("Could not verify the downloaded APK signature")
        }
        if (!installedCerts.containsAll(archiveCerts)) {
            throw IOException(
                "Update is signed with a different key; use a release APK signed with the installed app's key",
            )
        }
    }

    private fun signerFingerprints(info: PackageInfo): Set<String> {
        val signatures = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            info.signingInfo?.apkContentsSigners
        } else {
            @Suppress("DEPRECATION")
            info.signatures
        } ?: return emptySet()
        return signatures.map { signature ->
            MessageDigest.getInstance("SHA-256")
                .digest(signature.toByteArray())
                .joinToString("") { "%02x".format(it.toInt() and 0xff) }
        }.toSet()
    }

    private fun installDownloadedUpdate() {
        val snapshot = synchronized(updateLock) { updateInfo }
        if (snapshot.phase !in setOf("ready", "permission", "installing")) return
        val file = File(cacheDir, "updates/streamdeck-update.apk")
        if (!file.isFile) {
            failUpdate("Downloaded update is no longer available; check for updates again")
            return
        }
        try {
            validateDownloadedApk(file, snapshot.latestVersion ?: "")
        } catch (error: Exception) {
            failUpdate("Update cannot be installed: ${error.message ?: error.javaClass.simpleName}")
            return
        }
        if (
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.O &&
            !packageManager.canRequestPackageInstalls()
        ) {
            pendingInstallPath = file.absolutePath
            prefs.edit().putString(KEY_PENDING_UPDATE, file.absolutePath).apply()
            synchronized(updateLock) {
                updateInfo = updateInfo.copy(
                    phase = "permission",
                    message = "Allow StreamDeck to install unknown apps, then return to the app",
                )
            }
            try {
                startActivity(
                    Intent(
                        Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                        Uri.parse("package:$packageName"),
                    ).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                )
            } catch (error: Exception) {
                failUpdate("Could not open the install permission screen")
            }
            return
        }
        launchUpdateInstaller(file)
    }

    private fun launchUpdateInstaller(file: File) {
        try {
            val uri = FileProvider.getUriForFile(this, "$packageName.fileprovider", file)
            val intent = Intent(Intent.ACTION_VIEW)
                .setDataAndType(uri, "application/vnd.android.package-archive")
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
            pendingInstallPath = null
            prefs.edit().remove(KEY_PENDING_UPDATE).apply()
            synchronized(updateLock) {
                updateInfo = updateInfo.copy(
                    phase = "installing",
                    message = "Finish installing the update in the Android installer",
                )
            }
            startActivity(intent)
        } catch (error: Exception) {
            failUpdate("Could not open the Android package installer")
        }
    }

    private fun retryPendingUpdateInstall() {
        val pending = pendingInstallPath ?: prefs.getString(KEY_PENDING_UPDATE, null) ?: return
        if (pending.isBlank()) return
        val file = File(pending)
        if (!file.isFile) {
            pendingInstallPath = null
            prefs.edit().remove(KEY_PENDING_UPDATE).apply()
            return
        }
        if (
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.O &&
            !packageManager.canRequestPackageInstalls()
        ) {
            return
        }
        pendingInstallPath = pending
        launchUpdateInstaller(file)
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
        // Local QA automation uses Chrome DevTools Protocol to drive and audit the
        // WebView through ADB. Only expose it while ADB debugging is enabled.
        val debuggable = (applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0
        val adbEnabled = Settings.Global.getInt(contentResolver, Settings.Global.ADB_ENABLED, 0) == 1
        if (debuggable || adbEnabled) {
            WebView.setWebContentsDebuggingEnabled(true)
        }
        webView.addJavascriptInterface(KeepScreenBridge(), "StreamDeckNative")
    }

    override fun onResume() {
        super.onResume()
        // Respect the Settings toggle (default On); cleared in onPause so the normal
        // screen timeout resumes as soon as the user leaves or exits the app.
        keepScreenOnEnabled = prefs.getBoolean(KEY_KEEP_SCREEN_ON, true)
        applyKeepScreenOn()
        acquireMulticastLock()
        retryPendingUpdateInstall()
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
        private const val TAG_UPDATE = "streamdeck-update"
        private const val LOCAL_NETWORK_PERMISSION = "android.permission.ACCESS_LOCAL_NETWORK"
        private const val PREFS_NAME = "streamdeck"
        private const val KEY_KEEP_SCREEN_ON = "keep_screen_on"
        private const val KEY_PENDING_UPDATE = "pending_update_apk"
        private const val LATEST_RELEASE_URL =
            "https://api.github.com/repos/AnassAzeroual/StreamDeckv2/releases/latest"
        private const val KEY_VIBRATE_MS = 18L
        // Amplitude 0..255; a light, quick tick rather than a harsh buzz.
        private const val KEY_VIBRATE_AMPLITUDE = 150
    }
}
