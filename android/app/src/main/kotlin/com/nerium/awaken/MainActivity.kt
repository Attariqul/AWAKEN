package com.nerium.awaken

import android.app.AppOpsManager
import android.app.usage.UsageEvents
import android.app.usage.UsageStatsManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Process
import android.provider.Settings
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Locale
import java.util.concurrent.Executors

class MainActivity : FlutterActivity() {
    companion object {
        private const val SCREEN_TIME_CHANNEL = "com.nerium.awaken/screen_time"
        private const val EVENT_ACTIVITY_RESUMED = 1 // MOVE_TO_FOREGROUND
        private const val EVENT_ACTIVITY_PAUSED = 2 // MOVE_TO_BACKGROUND
        private const val EVENT_SCREEN_NON_INTERACTIVE = 16
        private const val EVENT_ACTIVITY_STOPPED = 23
        private const val EVENT_DEVICE_SHUTDOWN = 26
    }

    private val bgExecutor = Executors.newSingleThreadExecutor()

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        MethodChannel(
            flutterEngine.dartExecutor.binaryMessenger,
            SCREEN_TIME_CHANNEL,
        ).setMethodCallHandler { call, result ->
            when (call.method) {
                "hasUsageAccess" -> result.success(hasUsageAccess())
                "openUsageAccessSettings" -> {
                    openUsageAccessSettings()
                    result.success(true)
                }
                "queryScreenTime14d" -> {
                    bgExecutor.execute {
                        val data = queryScreenTime14d()
                        runOnUiThread {
                            result.success(data)
                        }
                    }
                }
                else -> result.notImplemented()
            }
        }
    }

    override fun onDestroy() {
        bgExecutor.shutdownNow()
        super.onDestroy()
    }

    private fun hasUsageAccess(): Boolean {
        return try {
            val appOps = getSystemService(Context.APP_OPS_SERVICE) as? AppOpsManager
                ?: return false
            val mode = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                appOps.unsafeCheckOpNoThrow(
                    AppOpsManager.OPSTR_GET_USAGE_STATS,
                    Process.myUid(),
                    packageName,
                )
            } else {
                @Suppress("DEPRECATION")
                appOps.checkOpNoThrow(
                    AppOpsManager.OPSTR_GET_USAGE_STATS,
                    Process.myUid(),
                    packageName,
                )
            }
            mode == AppOpsManager.MODE_ALLOWED
        } catch (_: Throwable) {
            false
        }
    }

    private fun openUsageAccessSettings() {
        try {
            val intent = Intent(Settings.ACTION_USAGE_ACCESS_SETTINGS).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            startActivity(intent)
        } catch (_: Throwable) {
            // Fallback silently on restricted OEM ROMs.
        }
    }

    private fun queryScreenTime14d(): Map<String, Map<String, Any>> {
        val output = mutableMapOf<String, Map<String, Any>>()
        if (!hasUsageAccess()) return output
        try {
            val usm = getSystemService(Context.USAGE_STATS_SERVICE) as? UsageStatsManager
                ?: return output
            val pm = packageManager
            val dateFmt = SimpleDateFormat("yyyy-MM-dd", Locale.US)

            val nowMs = System.currentTimeMillis()
            val startCal = Calendar.getInstance()
            startCal.set(Calendar.HOUR_OF_DAY, 0)
            startCal.set(Calendar.MINUTE, 0)
            startCal.set(Calendar.SECOND, 0)
            startCal.set(Calendar.MILLISECOND, 0)
            // Keep today + previous 13 local days = 14 local days
            startCal.add(Calendar.DAY_OF_MONTH, -13)
            val windowStartMs = startCal.timeInMillis

            val dayMsByDate = mutableMapOf<String, MutableMap<String, Long>>()
            val activeStarts = mutableMapOf<String, Long>()
            val labelCache = mutableMapOf<String, String>()

            fun addInterval(pkg: String, rawStart: Long, rawEnd: Long) {
                var s = maxOf(rawStart, windowStartMs)
                val endClamped = minOf(rawEnd, nowMs)
                if (endClamped <= s) return
                val label = labelCache.getOrPut(pkg) { resolveFriendlyAppName(pm, pkg) }
                val c = Calendar.getInstance()
                while (s < endClamped) {
                    c.timeInMillis = s
                    val key = dateFmt.format(c.time)
                    c.set(Calendar.HOUR_OF_DAY, 0)
                    c.set(Calendar.MINUTE, 0)
                    c.set(Calendar.SECOND, 0)
                    c.set(Calendar.MILLISECOND, 0)
                    c.add(Calendar.DAY_OF_MONTH, 1)
                    val nextMidnight = c.timeInMillis
                    val segEnd = minOf(endClamped, nextMidnight)
                    val dur = segEnd - s
                    if (dur > 0L) {
                        val bucket = dayMsByDate.getOrPut(key) { mutableMapOf() }
                        bucket[label] = (bucket[label] ?: 0L) + dur
                    }
                    s = segEnd
                }
            }

            // Use queryEvents partitioned at exact local midnight to eliminate UTC INTERVAL_DAILY double-counting.
            val events = usm.queryEvents(windowStartMs, nowMs)
            val event = UsageEvents.Event()
            while (events != null && events.hasNextEvent()) {
                events.getNextEvent(event)
                val ts = event.timeStamp
                val pkg = event.packageName
                when (event.eventType) {
                    EVENT_ACTIVITY_RESUMED -> {
                        if (!pkg.isNullOrEmpty()) {
                            activeStarts.putIfAbsent(pkg, ts)
                        }
                    }
                    EVENT_ACTIVITY_PAUSED, EVENT_ACTIVITY_STOPPED -> {
                        if (!pkg.isNullOrEmpty()) {
                            val start = activeStarts.remove(pkg)
                            if (start != null && ts > start) {
                                addInterval(pkg, start, ts)
                            }
                        }
                    }
                    EVENT_SCREEN_NON_INTERACTIVE, EVENT_DEVICE_SHUTDOWN -> {
                        for ((activePkg, start) in activeStarts) {
                            if (ts > start) addInterval(activePkg, start, ts)
                        }
                        activeStarts.clear()
                    }
                }
            }
            // Close still-foreground apps at query time
            for ((activePkg, start) in activeStarts) {
                if (nowMs > start) addInterval(activePkg, start, nowMs)
            }

            for ((dateKey, appMsMap) in dayMsByDate) {
                val appSecMap = mutableMapOf<String, Long>()
                var dayTotalSec = 0L
                for ((label, ms) in appMsMap) {
                    val sec = ms / 1000L
                    if (sec > 0L) {
                        appSecMap[label] = sec
                        dayTotalSec += sec
                    }
                }
                if (dayTotalSec > 0L) {
                    output[dateKey] = mapOf(
                        "active_seconds" to dayTotalSec,
                        "apps" to appSecMap,
                    )
                }
            }
        } catch (_: Throwable) {
            // Do not crash on OEM ROMs (HyperOS/MIUI) with restricted UsageStats behavior.
        }
        return output
    }

    private fun resolveFriendlyAppName(pm: PackageManager, packageName: String): String {
        return try {
            val info = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                pm.getApplicationInfo(packageName, PackageManager.ApplicationInfoFlags.of(0))
            } else {
                @Suppress("DEPRECATION")
                pm.getApplicationInfo(packageName, 0)
            }
            val label = pm.getApplicationLabel(info).toString().trim()
            if (label.isNotEmpty()) label else packageName
        } catch (_: Throwable) {
            packageName.substringAfterLast('.').ifEmpty { packageName }
        }
    }
}
