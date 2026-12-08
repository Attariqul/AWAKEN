/// Formatter nominal Rupiah berbasis integer murni (tanpa floating-point).
class CurrencyFormatter {
  CurrencyFormatter._();

  /// Memformat nominal integer Rupiah ke format Indonesia, misal `Rp 150.000`.
  static String formatRupiah(int amount, {bool showSign = false}) {
    final isNegative = amount < 0;
    final digits = amount.abs().toString();
    final buffer = StringBuffer();

    for (var i = 0; i < digits.length; i++) {
      final remaining = digits.length - i;
      if (i > 0 && remaining % 3 == 0) {
        buffer.write('.');
      }
      buffer.write(digits[i]);
    }

    final prefix = isNegative
        ? '-Rp '
        : (showSign && amount > 0 ? '+Rp ' : 'Rp ');
    return '$prefix$buffer';
  }

  /// Memformat nominal Rupiah secara ringkas untuk sumbu/label grafik (mis. `50rb`, `1,5jt`, `1,2M`).
  static String formatCompactRupiah(int amount, {bool includePrefix = false}) {
    if (amount == 0) {
      return includePrefix ? 'Rp 0' : '0';
    }

    final isNegative = amount < 0;
    final abs = amount.abs();
    final String formatted;

    if (abs < 1000) {
      formatted = abs.toString();
    } else if (abs < 1000000) {
      formatted = _formatScaled(abs, 1000, 'rb');
    } else if (abs < 1000000000) {
      formatted = _formatScaled(abs, 1000000, 'jt');
    } else {
      formatted = _formatScaled(abs, 1000000000, 'M');
    }

    final sign = isNegative ? '-' : '';
    final prefix = includePrefix ? 'Rp ' : '';
    return '$sign$prefix$formatted';
  }

  static String _formatScaled(int absAmount, int divisor, String suffix) {
    final whole = absAmount ~/ divisor;
    final tenths = ((absAmount % divisor) * 10) ~/ divisor;
    if (whole < 100 && tenths > 0) {
      return '$whole,$tenths$suffix';
    }
    return '$whole$suffix';
  }
}
