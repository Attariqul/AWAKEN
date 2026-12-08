import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'app.dart';
import 'core/database/app_database.dart';
import 'core/providers/app_providers.dart';
import 'domain/services/alarm_scheduler.dart';
import 'features/island/desktop_island_models.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();

  final database = await AppDatabase.openDefault();
  final scheduler = AlarmScheduler();
  try {
    await scheduler.initialize();
  } catch (_) {
    // Tetap lanjutkan aplikasi bila plugin notifikasi platform tidak tersedia.
  }

  final isWindowsDesktop = !kIsWeb && Platform.isWindows;

  runApp(
    ProviderScope(
      overrides: <Override>[
        appDatabaseProvider.overrideWithValue(database),
        if (isWindowsDesktop)
          desktopIslandInitialModeProvider.overrideWithValue(
            DesktopWindowMode.dynamicIsland,
          ),
        alarmSchedulerProvider.overrideWith((ref) {
          ref.onDispose(() {
            scheduler.dispose();
          });
          return scheduler;
        }),
      ],
      child: const AwakenApp(),
    ),
  );
}
