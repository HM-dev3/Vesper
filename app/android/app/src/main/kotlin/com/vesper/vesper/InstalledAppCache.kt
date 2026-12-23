package com.vesper.vesper

import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.os.Build
import android.util.Base64
import android.util.Log
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.File

object InstalledAppCache {
    private const val TAG = "VesperApps"
    private const val FILE_NAME = "split_apps.json"
    private const val MAX_ICON_PX = 72

    @Volatile private var cached: String? = null
    @Volatile private var refreshing = false

    fun read(context: Context): String? {
        cached?.let { return it }
        val file = File(context.filesDir, FILE_NAME)
        if (!file.isFile) {
            return null
        }
        return runCatching { file.readText().takeIf { it.isNotBlank() } }
            .onSuccess { cached = it }
            .getOrNull()
    }

    @Synchronized
    fun refresh(context: Context): String? {
        if (refreshing) {
            return cached
        }
        refreshing = true
        val startedAt = System.currentTimeMillis()
        return try {
            val packageManager = context.packageManager
            val launcher = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
            val activities = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                packageManager.queryIntentActivities(
                    launcher,
                    android.content.pm.PackageManager.ResolveInfoFlags.of(0),
                )
            } else {
                @Suppress("DEPRECATION")
                packageManager.queryIntentActivities(launcher, 0)
            }
            val seen = HashSet<String>()
            val entries = mutableListOf<JSONObject>()
            for (entry in activities) {
                val info = entry.activityInfo ?: continue
                val packageName = info.packageName
                if (packageName == context.packageName || !seen.add(packageName)) {
                    continue
                }
                val label = runCatching {
                    info.applicationInfo.loadLabel(packageManager).toString()
                }.getOrDefault(packageName)
                val icon = runCatching { packageManager.getApplicationIcon(packageName) }
                    .getOrNull()
                    ?.let { drawable ->
                        val bitmap = Bitmap.createBitmap(
                            MAX_ICON_PX,
                            MAX_ICON_PX,
                            Bitmap.Config.ARGB_8888,
                        )
                        val canvas = Canvas(bitmap)
                        drawable.setBounds(0, 0, canvas.width, canvas.height)
                        drawable.draw(canvas)
                        val stream = ByteArrayOutputStream()
                        bitmap.compress(Bitmap.CompressFormat.PNG, 90, stream)
                        stream.toByteArray()
                    }
                entries.add(
                    JSONObject()
                        .put("packageName", packageName)
                        .put("label", label)
                        .put(
                            "system",
                            (info.applicationInfo.flags and
                                android.content.pm.ApplicationInfo.FLAG_SYSTEM) != 0,
                        )
                        .put(
                            "icon",
                            icon?.let {
                                Base64.encodeToString(it, Base64.NO_WRAP)
                            },
                        ),
                )
            }
            val sorted = entries.sortedBy { it.optString("label").lowercase() }
            val array = JSONArray()
            sorted.forEach { array.put(it) }
            val encoded = array.toString()
            val target = File(context.filesDir, FILE_NAME)
            val temporary = File(context.filesDir, "$FILE_NAME.tmp")
            temporary.writeText(encoded)
            if (!temporary.renameTo(target)) {
                target.delete()
                temporary.renameTo(target)
            }
            cached = encoded
            Log.i(TAG, "split app cache refreshed: ${sorted.size} apps in ${System.currentTimeMillis() - startedAt}ms")
            encoded
        } catch (error: Exception) {
            Log.e(TAG, "split app cache refresh failed", error)
            cached
        } finally {
            refreshing = false
        }
    }
}
