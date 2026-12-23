package com.vesper.vesper

import android.content.Context
import java.io.File

object VesperNativeStrings {
    private const val PREFS = "vesper_ui"
    private const val KEY = "language"
    private const val LANG_DIR = "vesper"
    private const val LANG_FILE = "ui_language"

    private fun languageFile(context: Context): File =
        File(File(context.filesDir, LANG_DIR).apply { mkdirs() }, LANG_FILE)

    fun language(context: Context): String = "en"

    fun setLanguage(context: Context, value: String) {
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            .edit()
            .putString(KEY, "en")
            .apply()
        runCatching { languageFile(context).writeText("en") }
    }

    private fun pick(context: Context, english: String, dari: String): String =
        if (language(context) == "fa_AF") dari else english

    private val fa = mapOf(
        "Connecting" to "در حال وصل شدن",
        "Restoring" to "در حال بازیابی",
        "Waiting" to "در انتظار",
        "Retrying" to "تلاش دوباره",
        "Protected" to "محافظت‌شده",
        "Tunnel failed" to "تونل ناموفق",
        "Preparing the TUN device" to "آماده‌سازی دستگاه TUN",
        "Loading the sealed Always-On plan" to "بارگذاری پلان مهروموم‌شده همیشه فعال",
        "Waiting for a network" to "در انتظار شبکه",
        "Sealed plan resumes when a network is available" to "پلان مهروموم‌شده با دسترس بودن شبکه ادامه می‌یابد",
        "Network available · sealed plan" to "شبکه موجود است · پلان مهروموم‌شده",
        "Building the split DNS route" to "ساخت مسیر تقسیم‌شده DNS",
        "Restoring the split route" to "بازیابی مسیر تقسیم‌شده",
        "Paused · captive portal" to "متوقف · پورتال وای‌فای",
        "Paused · screen off" to "متوقف · صفحه خاموش",
        "Telemetry paused · screen off" to "آمار متوقف · صفحه خاموش",
        "Disconnect" to "قطع اتصال",
        "DNS Shield" to "سپر DNS",
        "Vesper · DNS Shield" to "Vesper · سپر DNS",
        "AdGuard DNS" to "DNS AdGuard",
        "Unfiltered" to "بدون فیلتر",
        "AdBlock" to "مسدودکننده تبلیغات",
        "Free p0" to "رایگان p0",
        "Free p1" to "رایگان p1",
        "Free p2" to "رایگان p2",
        "Security" to "امنیتی",
        "ECS Fast" to "سریع",
        "Protective" to "محافظتی",
        "NoAds" to "بدون تبلیغات",
        "AdGuard DNS · Unfiltered" to "DNS AdGuard · بدون فیلتر",
        "AdGuard DNS · AdBlock" to "DNS AdGuard · مسدودکننده تبلیغات",
        "Control D · Free p0" to "Control D · رایگان p0",
        "Control D · Free p1" to "Control D · رایگان p1",
        "Control D · Free p2" to "Control D · رایگان p2",
        "Quad9 · Security" to "Quad9 · امنیتی",
        "Quad9 · ECS Fast" to "Quad9 · سریع",
        "DNS4EU · Unfiltered" to "DNS4EU · بدون فیلتر",
        "DNS4EU · Protective" to "DNS4EU · محافظتی",
        "DNS4EU · NoAds" to "DNS4EU · بدون تبلیغات",
        "Creating the /32 DNS split route" to "ساخت مسیر تقسیم‌شده DNS",
        "The VPN network did not become usable" to "شبکه VPN قابل استفاده نشد",
        "The tunnel engine did not start within 3 seconds." to "موتور تونل در ۳ ثانیه شروع نشد.",
        "Readiness probe interrupted" to "بررسی آماده‌بودن قطع شد",
        "The sealed DNS plan has no resolver settings." to "پلان مهروموم‌شده DNS تنظیمات ریزالور ندارد.",
        "Could not wait for a network." to "انتظار برای شبکه ممکن نشد.",
        "The libbox command server is not running." to "سرور فرمان موتور تونل فعال نیست.",
        "PRIVATE VAULT · QR IMPORT" to "گنجینه خصوصی · وارد کردن QR",
        "Cancel" to "لغو",
        "Point the camera at a Vesper or WireGuard QR code." to "کمره را به کود QR Vesper یا WireGuard بگیرید.",
        "Camera permission is required to scan a QR code." to "برای اسکن کود QR اجازه کمره لازم است.",
        "The tunnel engine stopped responding. Try again." to "موتور تونل پاسخ نمی‌دهد. دوباره تلاش کنید.",
        "The tunnel did not finish connecting. Try again." to "تونل اتصال را کامل نکرد. دوباره تلاش کنید.",
        "Selected location unreachable right now · Try another city or Fast Shield" to "موقعیت انتخاب‌شده اکنون در دسترس نیست · شهر دیگری یا سپر سریع را امتحان کنید",
        "Fast Shield unreachable right now · Try again in a moment" to "سپر سریع اکنون در دسترس نیست · کمی بعد دوباره تلاش کنید",
        "Retrying with the next candidate…" to "تلاش با نامزد بعدی…",
        "No saved tunnel plan. Open Vesper and connect again." to "پلان ذخیره‌شده تونل وجود ندارد. Vesper را باز کرده دوباره وصل شوید.",
        "The saved tunnel plan could not be opened securely." to "پلان ذخیره‌شده تونل به‌گونه مصون باز نشد.",
        "The tunnel plan has no fallback candidates." to "پلان تونل هیچ نامزد جایگزین ندارد.",
        "The libbox engine could not start." to "موتور تونل آغاز شده نتوانست.",
        "The engine stopped the tunnel." to "موتور تونل اتصال را متوقف کرد.",
        "Captive portal detected · DNS Shield paused" to "پورتال وای‌فای شناسایی شد · سپر DNS متوقف شد",
        "Android VPN consent is missing" to "اجازه VPN اندروید موجود نیست",
        "App Firewall" to "فایروال برنامه‌ها",
        "App Firewall active" to "فایروال برنامه‌ها فعال است",
        "Re-routing" to "مسیرگذاری مجدد",
        "Re-routing..." to "در حال مسیرگذاری مجدد…",
        "Connection stalled · check your connection" to "اتصال متوقف شد · انترنت خود را بررسی کنید",
    )

    private val countries = mapOf(
        "Germany" to "جرمنی",
        "France" to "فرانسه",
        "Netherlands" to "هالند",
        "The Netherlands" to "هالند",
        "Sweden" to "سویدن",
        "Finland" to "فنلند",
        "Kazakhstan" to "قزاقستان",
        "Poland" to "پولند",
        "Russia" to "روسیه",
        "United States" to "ایالات متحده",
        "Lithuania" to "لیتوانیا",
        "Brazil" to "برازیل",
        "Belarus" to "بلاروس",
        "Switzerland" to "سویس",
        "United Kingdom" to "بریتانیا",
    )

    private val cities = mapOf(
        "Frankfurt am Main" to "فرانکفورت",
        "Düsseldorf" to "دوسلدورف",
        "Dusseldorf" to "دوسلدورف",
        "Nuremberg" to "نورنبرگ",
        "Paris" to "پاریس",
        "Roubaix" to "روبه",
        "Strasbourg" to "استراسبورگ",
        "Amsterdam" to "آمستردام",
        "Haarlem" to "هارلم",
        "Halfweg" to "هالف‌ویگ",
        "Stockholm" to "استکهلم",
        "Helsinki" to "هلسینکی",
        "Almaty" to "آلماتی",
        "Warsaw" to "وارساو",
        "St Petersburg" to "سنت پترزبورگ",
        "Washington D.C." to "واشنگتن دی‌سی",
        "Vilnius" to "ویلنیوس",
        "Mogi das Cruzes" to "موگی داس کروزس",
        "Minsk" to "مینسک",
        "Buchs" to "بوخس",
        "Oberengstringen" to "اوبرن‌اشترینگن",
        "Downham Market" to "داونهام مارکت",
        "Fort William" to "فورت ویلیام",
        "Stretford" to "استرتفورد",
    )

    private fun part(value: String): String =
        fa[value] ?: countries[value] ?: cities[value] ?: value

    private fun phrase(value: String): String {
        fa[value]?.let { return it }
        if (value.contains(" · ")) {
            return value.split(" · ").joinToString(" · ") { part(it.trim()) }
        }
        return part(value)
    }

    fun title(context: Context, value: String): String {
        if (language(context) != "fa_AF") {
            return value
        }
        return fa[value] ?: value
    }

    fun body(context: Context, value: String): String {
        if (language(context) != "fa_AF") {
            return value
        }
        fa[value]?.let { return it }
        val blockedApps = Regex("^(\\d+) app\\(s\\) blocked$").find(value)
        if (blockedApps != null) {
            return "${blockedApps.groupValues[1]} برنامه مسدود شد"
        }
        val rerouted = Regex("^Re-routed to (.*)$").find(value)
        if (rerouted != null) {
            return "مسیرگذاری مجدد به ${phrase(rerouted.groupValues[1].trim())}"
        }
        if (Regex("^Establishing libbox.*$").matches(value)) {
            return "آماده‌سازی موتور تونل"
        }
        val verifying = Regex("^Verifying (.*)$").find(value)
        if (verifying != null) {
            return "در حال بررسی ${phrase(verifying.groupValues[1].trim())}"
        }
        val switching = Regex("^Switching to (.*)…$").find(value)
        if (switching != null) {
            return "تغییر خودکار به ${phrase(switching.groupValues[1].trim())}…"
        }
        val switched = Regex("^Auto-switched to (.*)$").find(value)
        if (switched != null) {
            return "تغییر خودکار به ${phrase(switched.groupValues[1].trim())}"
        }
        val gaming = Regex("^Gaming · (.*)$").find(value)
        if (gaming != null) {
            return "حالت بازی · ${phrase(gaming.groupValues[1].trim())}"
        }
        if (value == "Captive portal cleared · restoring DNS Shield") {
            return "پورتال وای‌فای پاک شد · بازیابی سپر DNS"
        }
        val attempt = Regex("^Attempt (\\d+)/(\\d+) · (.*)$").find(value)
        if (attempt != null) {
            val translated = phrase(attempt.groupValues[3])
            return "تلاش ${attempt.groupValues[1]}/${attempt.groupValues[2]} · $translated"
        }
        val prefixed = Regex("^(.*) · (\\d+) queries · (\\d+) blocked$").find(value)
        if (prefixed != null) {
            return "${phrase(prefixed.groupValues[1].trim())} · ${prefixed.groupValues[2]} پرسش · ${prefixed.groupValues[3]} مسدود"
        }
        val queries = Regex("^(\\d+) queries · (\\d+) blocked$").find(value)
        if (queries != null) {
            return "${queries.groupValues[1]} پرسش · ${queries.groupValues[2]} مسدود"
        }
        if (value.contains(" · ")) {
            return phrase(value)
        }
        return part(value)
    }

    fun channelDescription(context: Context): String =
        pick(context, "Active Vesper tunnel", "تونل فعال Vesper")

    fun disconnect(context: Context): String = pick(context, "Disconnect", "قطع اتصال")

    fun tileState(context: Context, phase: String): String = when (phase) {
        "connected" -> pick(context, "Protected", "محافظت‌شده")
        "dns" -> pick(context, "DNS Active", "DNS فعال")
        "connecting", "reconnecting" -> pick(context, "Connecting", "در حال وصل شدن")
        else -> pick(context, "Off", "خاموش")
    }

    fun qrTitle(context: Context): String = pick(context, "PRIVATE VAULT · QR IMPORT", "گنجینه خصوصی · وارد کردن QR")

    fun cancel(context: Context): String = pick(context, "Cancel", "لغو")

    fun qrHint(context: Context): String = pick(
        context,
        "Point the camera at a Vesper or WireGuard QR code.",
        "کمره را به کود QR Vesper یا WireGuard بگیرید.",
    )

    fun qrPermission(context: Context): String = pick(
        context,
        "Camera permission is required to scan a QR code.",
        "برای اسکن کود QR اجازه کمره لازم است.",
    )
}
