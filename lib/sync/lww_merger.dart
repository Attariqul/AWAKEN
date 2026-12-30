import 'package:sqflite/sqflite.dart';

import '../core/database/app_database.dart';

/// Ringkasan jumlah baris yang disisipkan, diperbarui, atau dilewati saat merge LWW.
class MergeSummary {
  final int inserted;
  final int updated;
  final int skipped;

  const MergeSummary({
    required this.inserted,
    required this.updated,
    required this.skipped,
  });

  int get totalApplied => inserted + updated;
  int get totalProcessed => inserted + updated + skipped;

  @override
  String toString() =>
      'MergeSummary(inserted: $inserted, updated: $updated, skipped: $skipped)';
}

/// Mesin penggabungan Last-Write-Wins (LWW) atomik dalam satu transaksi SQLite.
///
/// Memproses tabel sesuai urutan foreign key (`wallets`, `transactions`, `budgets`,
/// `habits`, `habit_logs`, `alarms`) dan menerapkan resolusi bentrok split-brain
/// pada indeks unik parsial `uq_habit_log_active`.
class LwwMerger {
  static const Map<String, Set<String>> _allowedColumns = <String, Set<String>>{
    'wallets': <String>{
      'id',
      'name',
      'type',
      'initial_balance',
      'is_archived',
      'created_at',
      'updated_at',
      'deleted_at',
      'updated_by_device',
    },
    'transactions': <String>{
      'id',
      'wallet_id',
      'transfer_to_wallet_id',
      'tx_type',
      'category',
      'amount',
      'tx_date',
      'note',
      'created_at',
      'updated_at',
      'deleted_at',
      'updated_by_device',
    },
    'budgets': <String>{
      'id',
      'category',
      'period_type',
      'limit_amount',
      'start_day',
      'created_at',
      'updated_at',
      'deleted_at',
      'updated_by_device',
    },
    'habits': <String>{
      'id',
      'title',
      'category',
      'schedule_type',
      'schedule_config',
      'start_date',
      'freeze_quota',
      'is_archived',
      'created_at',
      'updated_at',
      'deleted_at',
      'updated_by_device',
    },
    'habit_logs': <String>{
      'id',
      'habit_id',
      'log_date',
      'status',
      'note',
      'created_at',
      'updated_at',
      'deleted_at',
      'updated_by_device',
    },
    'alarms': <String>{
      'id',
      'title',
      'time_hhmm',
      'repeat_rule',
      'repeat_config',
      'enabled',
      'snooze_min',
      'sync_dismiss',
      'linked_habit_id',
      'last_dismissed_at',
      'created_at',
      'updated_at',
      'deleted_at',
      'updated_by_device',
    },
    'schedule_items': <String>{
      'id',
      'title',
      'day_of_week',
      'start_time',
      'end_time',
      'category',
      'location',
      'note',
      'source',
      'linked_alarm_id',
      'created_at',
      'updated_at',
      'deleted_at',
      'updated_by_device',
    },
  };

  final AppDatabase _database;

  LwwMerger(this._database);

  /// Membandingkan rekaman masuk dengan rekaman lokal memakai aturan LWW deterministik:
  /// 1. `updated_at` UTC ISO-8601 terbaru menang.
  /// 2. Jika `updated_at` sama persis, `updated_by_device` leksikografis lebih besar menang.
  ///
  /// Mengembalikan nilai `> 0` jika rekaman masuk menang.
  static int compareLww({
    required String incomingUpdatedAt,
    required String incomingDevice,
    required String existingUpdatedAt,
    required String existingDevice,
  }) {
    final tsCmp = incomingUpdatedAt.compareTo(existingUpdatedAt);
    if (tsCmp != 0) return tsCmp;
    return incomingDevice.compareTo(existingDevice);
  }

  /// Menggabungkan seluruh delta tabel secara atomik di dalam satu transaksi SQLite.
  Future<MergeSummary> mergeTables(
    Map<String, List<Map<String, Object?>>> incomingTables,
  ) async {
    var inserted = 0;
    var updated = 0;
    var skipped = 0;

    await _database.db.transaction((txn) async {
      for (final table in AppDatabase.syncTables) {
        final rows = incomingTables[table];
        if (rows == null || rows.isEmpty) continue;

        final allowed = _allowedColumns[table]!;
        for (final rawRow in rows) {
          final sanitized = <String, Object?>{};
          for (final entry in rawRow.entries) {
            if (allowed.contains(entry.key)) {
              sanitized[entry.key] = entry.value;
            }
          }

          // Normalisasi empty-string deleted_at menjadi SQL NULL (aktif).
          if (sanitized['deleted_at'] == '') {
            sanitized['deleted_at'] = null;
          }

          final id = sanitized['id'];
          final incomingUpdatedAt = sanitized['updated_at'];
          final incomingDevice = sanitized['updated_by_device'];
          if (id is! String ||
              id.isEmpty ||
              incomingUpdatedAt is! String ||
              incomingUpdatedAt.isEmpty ||
              incomingDevice is! String ||
              incomingDevice.isEmpty) {
            skipped += 1;
            continue;
          }

          if (table == 'habit_logs') {
            final outcome = await _mergeHabitLogRow(
              txn,
              sanitized,
              id: id,
              incomingUpdatedAt: incomingUpdatedAt,
              incomingDevice: incomingDevice,
            );
            switch (outcome) {
              case _RowMergeOutcome.inserted:
                inserted += 1;
              case _RowMergeOutcome.updated:
                updated += 1;
              case _RowMergeOutcome.skipped:
                skipped += 1;
            }
          } else {
            final outcome = await _mergeStandardRow(
              txn,
              table,
              sanitized,
              id: id,
              incomingUpdatedAt: incomingUpdatedAt,
              incomingDevice: incomingDevice,
            );
            switch (outcome) {
              case _RowMergeOutcome.inserted:
                inserted += 1;
              case _RowMergeOutcome.updated:
                updated += 1;
              case _RowMergeOutcome.skipped:
                skipped += 1;
            }
          }
        }
      }
    });

    return MergeSummary(
      inserted: inserted,
      updated: updated,
      skipped: skipped,
    );
  }

  Future<_RowMergeOutcome> _mergeStandardRow(
    Transaction txn,
    String table,
    Map<String, Object?> sanitized, {
    required String id,
    required String incomingUpdatedAt,
    required String incomingDevice,
  }) async {
    final existingRows = await txn.query(
      table,
      columns: const <String>['id', 'updated_at', 'updated_by_device'],
      where: 'id = ?',
      whereArgs: <Object?>[id],
      limit: 1,
    );

    if (existingRows.isEmpty) {
      await txn.insert(table, sanitized);
      return _RowMergeOutcome.inserted;
    }

    final existing = existingRows.first;
    final cmp = compareLww(
      incomingUpdatedAt: incomingUpdatedAt,
      incomingDevice: incomingDevice,
      existingUpdatedAt: existing['updated_at'] as String,
      existingDevice: existing['updated_by_device'] as String,
    );

    if (cmp > 0) {
      await txn.update(
        table,
        sanitized,
        where: 'id = ?',
        whereArgs: <Object?>[id],
      );
      return _RowMergeOutcome.updated;
    }

    return _RowMergeOutcome.skipped;
  }

  /// Menangani merge `habit_logs` beserta guard bentrok split-brain pada
  /// `uq_habit_log_active (habit_id, log_date) WHERE deleted_at IS NULL`.
  Future<_RowMergeOutcome> _mergeHabitLogRow(
    Transaction txn,
    Map<String, Object?> sanitized, {
    required String id,
    required String incomingUpdatedAt,
    required String incomingDevice,
  }) async {
    final existingByIdRows = await txn.query(
      'habit_logs',
      columns: const <String>['id', 'updated_at', 'updated_by_device'],
      where: 'id = ?',
      whereArgs: <Object?>[id],
      limit: 1,
    );

    // Jika baris masuk sudah memiliki ID yang sama di DB lokal dan kalah LWW, skip segera.
    if (existingByIdRows.isNotEmpty) {
      final existing = existingByIdRows.first;
      final cmp = compareLww(
        incomingUpdatedAt: incomingUpdatedAt,
        incomingDevice: incomingDevice,
        existingUpdatedAt: existing['updated_at'] as String,
        existingDevice: existing['updated_by_device'] as String,
      );
      if (cmp <= 0) {
        return _RowMergeOutcome.skipped;
      }
    }

    final isIncomingActive = sanitized['deleted_at'] == null;
    if (isIncomingActive) {
      final habitId = sanitized['habit_id'];
      final logDate = sanitized['log_date'];
      if (habitId is! String ||
          habitId.isEmpty ||
          logDate is! String ||
          logDate.isEmpty) {
        return _RowMergeOutcome.skipped;
      }
      {
        final conflictingActive = await txn.query(
          'habit_logs',
          columns: const <String>['id', 'updated_at', 'updated_by_device'],
          where:
              'habit_id = ? AND log_date = ? AND deleted_at IS NULL AND id != ?',
          whereArgs: <Object?>[habitId, logDate, id],
          limit: 1,
        );

        if (conflictingActive.isNotEmpty) {
          final conflict = conflictingActive.first;
          final conflictId = conflict['id'] as String;
          final conflictUpdatedAt = conflict['updated_at'] as String;
          final conflictDevice = conflict['updated_by_device'] as String;

          final cmp = compareLww(
            incomingUpdatedAt: incomingUpdatedAt,
            incomingDevice: incomingDevice,
            existingUpdatedAt: conflictUpdatedAt,
            existingDevice: conflictDevice,
          );

          if (cmp > 0) {
            // Baris masuk menang: soft-delete duplikat aktif lama agar indeks unik terbebas.
            await txn.update(
              'habit_logs',
              <String, Object?>{
                'deleted_at': incomingUpdatedAt,
                'updated_at': incomingUpdatedAt,
                'updated_by_device': incomingDevice,
              },
              where: 'id = ?',
              whereArgs: <Object?>[conflictId],
            );
          } else {
            // Baris aktif lokal menang: simpan baris masuk sebagai tombstone agar peer ikut konvergen.
            final tombstonedIncoming = Map<String, Object?>.from(sanitized)
              ..['deleted_at'] = conflictUpdatedAt
              ..['updated_at'] = conflictUpdatedAt
              ..['updated_by_device'] = conflictDevice;

            if (existingByIdRows.isEmpty) {
              await txn.insert('habit_logs', tombstonedIncoming);
            } else {
              await txn.update(
                'habit_logs',
                tombstonedIncoming,
                where: 'id = ?',
                whereArgs: <Object?>[id],
              );
            }
            return _RowMergeOutcome.skipped;
          }
        }
      }
    }

    if (existingByIdRows.isEmpty) {
      await txn.insert('habit_logs', sanitized);
      return _RowMergeOutcome.inserted;
    }

    await txn.update(
      'habit_logs',
      sanitized,
      where: 'id = ?',
      whereArgs: <Object?>[id],
    );
    return _RowMergeOutcome.updated;
  }
}

enum _RowMergeOutcome { inserted, updated, skipped }
