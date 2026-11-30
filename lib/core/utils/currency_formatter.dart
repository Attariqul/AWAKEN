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
}
