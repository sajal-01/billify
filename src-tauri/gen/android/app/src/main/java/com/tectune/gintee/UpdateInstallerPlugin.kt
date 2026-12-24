package com.tectune.gintee

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.FileProvider
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File

/**
 * Hands a verified update APK, already downloaded by the Rust updater into
 * <cacheDir>/updates/, to Android's package installer through a FileProvider
 * content URI. The user always confirms the install in the system dialog.
 */
@TauriPlugin
class UpdateInstallerPlugin(private val activity: Activity) : Plugin(activity) {

    @Command
    fun allowsSideloadUpdates(invoke: Invoke) {
        invoke.resolve(JSObject().apply { put("enabled", BuildConfig.SIDELOAD_UPDATES) })
    }

    @Command
    fun installApk(invoke: Invoke) {
        if (!BuildConfig.SIDELOAD_UPDATES) {
            invoke.reject("This build is updated through Google Play")
            return
        }
        try {
            val path = invoke.getArgs().getString("path", null)
            if (path.isNullOrBlank()) {
                invoke.reject("Missing APK path")
                return
            }

            // Only regular files inside the canonical cacheDir/updates directory
            // may be installed. canonicalFile resolves symlinks and ".." segments
            // so a path cannot escape the updates directory.
            val updatesDir = File(activity.cacheDir, UPDATES_DIR).canonicalFile
            val apkFile = File(path).canonicalFile
            val updatesPrefix = updatesDir.path + File.separator
            if (!apkFile.path.startsWith(updatesPrefix) || !apkFile.isFile) {
                invoke.reject("APK must be a file inside the app update cache")
                return
            }

            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O &&
                !activity.packageManager.canRequestPackageInstalls()
            ) {
                val settingsIntent = Intent(
                    Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                    Uri.parse("package:${activity.packageName}")
                )
                settingsIntent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                activity.startActivity(settingsIntent)

                val ret = JSObject()
                ret.put("started", false)
                ret.put("needsPermission", true)
                invoke.resolve(ret)
                return
            }

            val apkUri = FileProvider.getUriForFile(
                activity,
                "${activity.packageName}.fileprovider",
                apkFile
            )
            val installIntent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(apkUri, APK_MIME_TYPE)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            activity.startActivity(installIntent)

            val ret = JSObject()
            ret.put("started", true)
            ret.put("needsPermission", false)
            invoke.resolve(ret)
        } catch (e: Exception) {
            invoke.reject(
                "Could not start APK installation: ${e.javaClass.simpleName}",
                "install_failed"
            )
        }
    }

    /**
     * Fallback for the Android update flow: opens an allowlisted release URL
     * in the browser when the in-app installer plugin cannot be used. The
     * allowlist is enforced in Rust before this command is called.
     */
    @Command
    fun openUrl(invoke: Invoke) {
        if (!BuildConfig.SIDELOAD_UPDATES) {
            invoke.reject("This build is updated through Google Play")
            return
        }
        try {
            val url = invoke.getArgs().getString("url", null)
            val uri = url?.takeIf { it.isNotBlank() }?.let(Uri::parse)
            if (uri?.scheme != "https") {
                invoke.reject("Invalid URL")
                return
            }
            val intent = Intent(Intent.ACTION_VIEW, uri).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            activity.startActivity(intent)
            val ret = JSObject()
            ret.put("started", true)
            invoke.resolve(ret)
        } catch (e: Exception) {
            invoke.reject(
                "Could not open URL: ${e.javaClass.simpleName}",
                "open_url_failed"
            )
        }
    }

    companion object {
        private const val UPDATES_DIR = "updates"
        private const val APK_MIME_TYPE = "application/vnd.android.package-archive"
    }
}
