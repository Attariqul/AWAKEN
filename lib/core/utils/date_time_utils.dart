/// Utilitas tanggal & waktu deterministik untuk AWAKEN.
///
/// Seluruh stempel waktu sinkronisasi memakai format UTC ISO-8601 terstandar
/// `YYYY-MM-DDTHH:MM:SS.sssZ` agar perbandingan leksikografis LWW konsisten.
class DateTimeUtils {
  DateTimeUtils._();

  static final RegExp _ymdRegex = RegExp(r'^\d{4}-\d{2}-\d{2}$');
  static final RegExp _hhmmRegex = RegExp(r'^([01]\d|2[0-3]):[0-5]\d$');

  /// Mengembalikan timestamp UTC saat ini dalam format `YYYY-MM-DDTHH:MM:SS.sssZ`.
  static String nowUtcIso() => formatUtcIso(DateTime.now().toUtc());

  /// Memformat [DateTime] menjadi string UTC ISO-8601 dengan presisi milidetik tetap (3 digit).
  static String formatUtcIso(DateTime dt) {
    final u = dt.toUtc();
    final y = u.year.toString().padLeft(4, '0');
    final m = u.month.toString().padLeft(2, '0');
    final d = u.day.toString().padLeft(2, '0');
    final hh = u.hour.toString().padLeft(2, '0');
    final mm = u.minute.toString().padLeft(2, '0');
    final ss = u.second.toString().padLeft(2, '0');
    final ms = u.millisecond.toString().padLeft(3, '0');
    return '$y-$m-${d}T$hh:$mm:$ss.${ms}Z';
  }

  /// Mengurai string ISO-8601 menjadi [DateTime] UTC.
  static DateTime parseUtcIso(String value) {
    return DateTime.parse(value).toUtc();
  }

  /// Mengonversi [DateTime] ke tanggal kalender lokal `YYYY-MM-DD`.
  static String toLocalDateString(DateTime dt) {
    final l = dt.toLocal();
    final y = l.year.toString().padLeft(4, '0');
    final m = l.month.toString().padLeft(2, '0');
    final d = l.day.toString().padLeft(2, '0');
    return '$y-$m-$d';
  }

  /// Mengembalikan tanggal kalender lokal hari ini `YYYY-MM-DD`.
  static String todayLocalYmd() => toLocalDateString(DateTime.now());

  /// Mengurai `YYYY-MM-DD` menjadi [DateTime] tanggal kalender lokal (00:00:00).
  static DateTime parseLocalDate(String ymd) {
    if (!isValidDateYmd(ymd)) {
      throw FormatException('Format tanggal tidak valid (harus YYYY-MM-DD): $ymd');
    }
    final parts = ymd.split('-');
    return DateTime(
      int.parse(parts[0]),
      int.parse(parts[1]),
      int.parse(parts[2]),
    );
  }

  /// Menghitung selisih hari kalender eksak dari [fromYmd] ke [toYmd].
  /// Menggunakan `DateTime.utc` agar bebas pergeseran DST.
  static int daysBetweenYmd(String fromYmd, String toYmd) {
    final a = parseLocalDate(fromYmd);
    final b = parseLocalDate(toYmd);
    final utcA = DateTime.utc(a.year, a.month, a.day);
    final utcB = DateTime.utc(b.year, b.month, b.day);
    return utcB.difference(utcA).inDays;
  }

  /// Menambahkan [days] hari kalender pada [ymd] dan mengembalikan `YYYY-MM-DD`.
  static String addDaysYmd(String ymd, int days) {
    final d = parseLocalDate(ymd);
    final shifted = DateTime.utc(d.year, d.month, d.day).add(Duration(days: days));
    final y = shifted.year.toString().padLeft(4, '0');
    final m = shifted.month.toString().padLeft(2, '0');
    final day = shifted.day.toString().padLeft(2, '0');
    return '$y-$m-$day';
  }

  /// Validasi ketat format `YYYY-MM-DD` termasuk keabsahan kalender (mis. tolak 2026-02-30).
  static bool isValidDateYmd(String value) {
    if (!_ymdRegex.hasMatch(value)) return false;
    final parts = value.split('-');
    final y = int.parse(parts[0]);
    final m = int.parse(parts[1]);
    final d = int.parse(parts[2]);
    if (m < 1 || m > 12 || d < 1 || d > 31) return false;
    final dt = DateTime(y, m, d);
    return dt.year == y && dt.month == m && dt.day == d;
  }

  /// Validasi format jam 24-jam `HH:MM` (`00:00`..`23:59`).
  static bool isValidTimeHhmm(String value) => _hhmmRegex.hasMatch(value);

  /// Mengonversi UTC ISO menjadi tampilan waktu lokal ringkas `dd/MM HH:mm`.
  static String formatShortLocal(String? utcIso) {
    if (utcIso == null || utcIso.isEmpty) return '-';
    try {
      final dt = parseUtcIso(utcIso).toLocal();
      final d = dt.day.toString().padLeft(2, '0');
      final m = dt.month.toString().padLeft(2, '0');
      final hh = dt.hour.toString().padLeft(2, '0');
      final mm = dt.minute.toString().padLeft(2, '0');
      return '$d/$m $hh:$mm';
    } catch (_) {
      return utcIso;
    }
  }
}
