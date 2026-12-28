package com.nerium.awaken

import android.app.AppOpsManager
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

class MainActivity : FlutterActivity() {
    companion object {
        private const val SCREEN_TIME_CHANNEL = "com.nerium.awaken/screen_time"
    }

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
                "queryScreenTime14d" -> result.success(queryScreenTime14d())
                else -> result.notImplemented()
            }
        }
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

            val cal = Calendar.getInstance()
            cal.set(Calendar.HOUR_OF_DAY, 0)
            cal.set(Calendar.MINUTE, 0)
            cal.set(Calendar.SECOND, 0)
            cal.set(Calendar.MILLISECOND, 0)
            // Keep today + previous 13 days = 14 local days
            cal.add(Calendar.DAY_OF_YEAR, -13)

            val labelCache = mutableMapOf<String, String>()

            for (i in 0 until 14) {
                val dayStart = cal.timeInMillis
                val dayEnd = dayStart + 86_400_000L - 1L
                val dateKey = dateFmt.format(cal.time)
                val stats = usm.queryUsageStats(
                    UsageStatsManager.INTERVAL_DAILY,
                    dayStart,
                    dayEnd,
                ) ?: emptyList()

                var dayTotalSec = 0L
                val appMap = mutableMapOf<String, Long>()
                for (entry in stats) {
                    val sec = entry.totalTimeInForeground / 1000L
                    if (sec <= 0L) continue
                    val pkg = entry.packageName ?: continue
                    val label = labelCache.getOrPut(pkg) {
                        resolveFriendlyAppName(pm, pkg)
                    }
                    dayTotalSec += sec
                    appMap[label] = (appMap[label] ?: 0L) + sec
                }

                if (dayTotalSec > 0L) {
                    output[dateKey] = mapOf(
                        "active_seconds" to dayTotalSec,
                        "apps" to appMap,
                    )
                }
                cal.add(Calendar.DAY_OF_YEAR, 1)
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
