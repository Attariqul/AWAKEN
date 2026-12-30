import 'package:awaken/core/database/app_database.dart';
import 'package:awaken/sync/lww_merger.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  group('LwwMerger', () {
    test('resolves newer updated_at, skips older, and breaks ties lexicographically by deviceId', () async {
      final db = await AppDatabase.openInMemory(
        deviceId: 'device-a',
        deviceName: 'Device A',
        platform: 'windows',
      );
      addTearDown(db.close);

      final merger = LwwMerger(db);

      // Initial insert
      final first = await merger.mergeTables(<String, List<Map<String, Object?>>>{
        'wallets': <Map<String, Object?>>[
          <String, Object?>{
            'id': 'w-1',
            'name': 'Dompet Lama',
            'type': 'cash',
            'initial_balance': 100000,
            'is_archived': 0,
            'created_at': '2026-04-01T10:00:00.000Z',
            'updated_at': '2026-04-01T10:00:00.000Z',
            'deleted_at': null,
            'updated_by_device': 'device-a',
          },
        ],
      });
      expect(first.inserted, 1);

      // Older update -> skipped
      final older = await merger.mergeTables(<String, List<Map<String, Object?>>>{
        'wallets': <Map<String, Object?>>[
          <String, Object?>{
            'id': 'w-1',
            'name': 'Dompet Usang',
            'type': 'cash',
            'initial_balance': 50000,
            'is_archived': 0,
            'created_at': '2026-04-01T09:00:00.000Z',
            'updated_at': '2026-04-01T09:59:59.000Z',
            'deleted_at': null,
            'updated_by_device': 'device-z',
          },
        ],
      });
      expect(older.skipped, 1);

      // Exact timestamp tie: device-b > device-a -> updated!
      final tieWin = await merger.mergeTables(<String, List<Map<String, Object?>>>{
        'wallets': <Map<String, Object?>>[
          <String, Object?>{
            'id': 'w-1',
            'name': 'Dompet Menang Tie',
            'type': 'cash',
            'initial_balance': 200000,
            'is_archived': 0,
            'created_at': '2026-04-01T10:00:00.000Z',
            'updated_at': '2026-04-01T10:00:00.000Z',
            'deleted_at': null,
            'updated_by_device': 'device-b',
          },
        ],
      });
      expect(tieWin.updated, 1);

      // Newer tombstone soft-delete wins
      final tomb = await merger.mergeTables(<String, List<Map<String, Object?>>>{
        'wallets': <Map<String, Object?>>[
          <String, Object?>{
            'id': 'w-1',
            'name': 'Dompet Menang Tie',
            'type': 'cash',
            'initial_balance': 200000,
            'is_archived': 0,
            'created_at': '2026-04-01T10:00:00.000Z',
            'updated_at': '2026-04-01T11:00:00.000Z',
            'deleted_at': '2026-04-01T11:00:00.000Z',
            'updated_by_device': 'device-a',
          },
        ],
      });
      expect(tomb.updated, 1);

      final rows = await db.db.query('wallets', where: 'id = ?', whereArgs: <Object?>['w-1']);
      expect(rows.single['name'], 'Dompet Menang Tie');
      expect(rows.single['deleted_at'], '2026-04-01T11:00:00.000Z');
    });

    test('handles split-brain habit_logs collision on uq_habit_log_active without UNIQUE error', () async {
      final db = await AppDatabase.openInMemory(
        deviceId: 'device-a',
        deviceName: 'Device A',
        platform: 'windows',
      );
      addTearDown(db.close);

      final merger = LwwMerger(db);

      // Seed parent habit + local active log id=log-local (T1)
      await merger.mergeTables(<String, List<Map<String, Object?>>>{
        'habits': <Map<String, Object?>>[
          <String, Object?>{
            'id': 'h-1',
            'title': 'Push Up',
            'category': 'fitness',
            'schedule_type': 'daily',
            'schedule_config': '{}',
            'start_date': '2026-04-01',
            'freeze_quota': 1,
            'is_archived': 0,
            'created_at': '2026-04-01T00:00:00.000Z',
            'updated_at': '2026-04-01T00:00:00.000Z',
            'deleted_at': null,
            'updated_by_device': 'device-a',
          },
        ],
        'habit_logs': <Map<String, Object?>>[
          <String, Object?>{
            'id': 'log-local',
            'habit_id': 'h-1',
            'log_date': '2026-04-08',
            'status': 'frozen',
            'note': 'Lokal',
            'created_at': '2026-04-08T07:00:00.000Z',
            'updated_at': '2026-04-08T07:00:00.000Z',
            'deleted_at': null,
            'updated_by_device': 'device-a',
          },
        ],
      });

      // Case 1: Incoming active duplicate with NEWER timestamp (T2) -> soft-deletes log-local & inserts log-remote-newer
      final resNewer = await merger.mergeTables(<String, List<Map<String, Object?>>>{
        'habit_logs': <Map<String, Object?>>[
          <String, Object?>{
            'id': 'log-remote-newer',
            'habit_id': 'h-1',
            'log_date': '2026-04-08',
            'status': 'done',
            'note': 'Remote Menang',
            'created_at': '2026-04-08T08:00:00.000Z',
            'updated_at': '2026-04-08T08:00:00.000Z',
            'deleted_at': null,
            'updated_by_device': 'device-b',
          },
        ],
      });
      expect(resNewer.inserted, 1);

      // Case 2: Incoming active duplicate with OLDER timestamp (T0) -> tombstoned & skipped, winner stays active
      final resOlder = await merger.mergeTables(<String, List<Map<String, Object?>>>{
        'habit_logs': <Map<String, Object?>>[
          <String, Object?>{
            'id': 'log-remote-older',
            'habit_id': 'h-1',
            'log_date': '2026-04-08',
            'status': 'missed',
            'note': 'Remote Kalah',
            'created_at': '2026-04-08T06:00:00.000Z',
            'updated_at': '2026-04-08T06:00:00.000Z',
            'deleted_at': null,
            'updated_by_device': 'device-c',
          },
        ],
      });
      expect(resOlder.skipped, 1);

      final activeRows = await db.db.query(
        'habit_logs',
        where: 'habit_id = ? AND log_date = ? AND deleted_at IS NULL',
        whereArgs: <Object?>['h-1', '2026-04-08'],
      );
      expect(activeRows.length, 1);
      expect(activeRows.single['id'], 'log-remote-newer');
      expect(activeRows.single['status'], 'done');

      final allRows = await db.db.query('habit_logs');
      expect(allRows.length, 3);
      final deletedCount = allRows.where((r) => r['deleted_at'] != null).length;
      expect(deletedCount, 2);

      // Empty-string habit_id / log_date must be skipped cleanly; empty deleted_at normalized to null
      final malformed = await merger.mergeTables(<String, List<Map<String, Object?>>>{
        'habit_logs': <Map<String, Object?>>[
          <String, Object?>{
            'id': 'log-bad-empty',
            'habit_id': '',
            'log_date': '2026-04-09',
            'status': 'done',
            'updated_at': '2026-04-09T06:00:00.000Z',
            'deleted_at': '',
            'updated_by_device': 'device-z',
          },
        ],
      });
      expect(malformed.skipped, 1);
    });
  });
}
