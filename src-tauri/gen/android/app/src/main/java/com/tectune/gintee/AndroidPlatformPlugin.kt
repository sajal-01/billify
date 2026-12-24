package com.tectune.gintee

import android.app.Activity
import android.app.ActivityManager
import android.os.StatFs
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@TauriPlugin
class AndroidPlatformPlugin(private val activity: Activity) : Plugin(activity) {
    @Command
    fun deviceInfo(invoke: Invoke) {
        try {
            val manager = activity.getSystemService(ActivityManager::class.java)
            val memory = ActivityManager.MemoryInfo().also { manager.getMemoryInfo(it) }
            val result = JSObject()
            result.put("totalBytes", memory.totalMem)
            result.put("availableBytes", memory.availMem)
            result.put("memoryThreshold", memory.threshold)
            result.put("lowMemory", memory.lowMemory)
            result.put("lowRamDevice", manager.isLowRamDevice)
            result.put("freeDiskBytes", StatFs(activity.filesDir.absolutePath).availableBytes)
            result.put("aiEnabled", BuildConfig.ON_DEVICE_AI_ENABLED)
            invoke.resolve(result)
        } catch (_: Exception) {
            invoke.reject("Android resource information is unavailable")
        }
    }
}
