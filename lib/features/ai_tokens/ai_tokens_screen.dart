import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import '../../core/providers/app_providers.dart';
import '../../core/theme/awaken_theme.dart';
import '../../core/widgets/awaken_ui.dart';
import '../../data/models/ai_token_models.dart';

IconData aiProviderIconData(AiProviderId provider) {
  switch (provider) {
    case AiProviderId.openrouter:
      return Icons.alt_route_rounded;
    case AiProviderId.deepseek:
      return Icons.waves_rounded;
    case AiProviderId.openaiAdmin:
      return Icons.hub_rounded;
    case AiProviderId.anthropicAdmin:
      return Icons.flare_rounded;
    case AiProviderId.groq:
      return Icons.bolt_rounded;
    case AiProviderId.gemini:
      return Icons.auto_awesome_rounded;
  }
}

Color aiProviderAccentColor(AiProviderId provider, {bool isDark = true}) {
  if (isDark) {
    switch (provider) {
      case AiProviderId.openrouter:
        return const Color(0xFF818CF8);
      case AiProviderId.deepseek:
        return const Color(0xFF38BDF8);
      case AiProviderId.openaiAdmin:
        return const Color(0xFF34D399);
      case AiProviderId.anthropicAdmin:
        return const Color(0xFFFBBF24);
      case AiProviderId.groq:
        return const Color(0xFFFB923C);
      case AiProviderId.gemini:
        return const Color(0xFF60A5FA);
    }
  }
  switch (provider) {
    case AiProviderId.openrouter:
      return const Color(0xFF4F46E5);
    case AiProviderId.deepseek:
      return const Color(0xFF0369A1);
    case AiProviderId.openaiAdmin:
      return const Color(0xFF146C34);
    case AiProviderId.anthropicAdmin:
      return const Color(0xFF9A4507);
    case AiProviderId.groq:
      return const Color(0xFFC2410C);
    case AiProviderId.gemini:
      return const Color(0xFF1D4ED8);
  }
}

String formatUsd(double? value) {
  if (value == null || !value.isFinite) return '—';
  return '\$${value.toStringAsFixed(value >= 10 ? 2 : 3)}';
}

String formatCompactTokens(int? value) {
  if (value == null) return '—';
  if (value >= 1000000) return '${(value / 1000000).toStringAsFixed(2)}M';
  if (value >= 1000) return '${(value / 1000).toStringAsFixed(1)}K';
  return '$value';
}

String _formatRelativeTimestamp(String iso) {
  final dt = DateTime.tryParse(iso)?.toLocal();
  if (dt == null) return iso;
  final diff = DateTime.now().difference(dt);
  if (diff.inSeconds < 60) return 'Baru saja';
  if (diff.inMinutes < 60) return '${diff.inMinutes}m lalu';
  if (diff.inHours < 24) return '${diff.inHours}j lalu';
  return '${diff.inDays}h lalu';
}

class AiTokensScreen extends ConsumerStatefulWidget {
  const AiTokensScreen({super.key});

  @override
  ConsumerState<AiTokensScreen> createState() => _AiTokensScreenState();
}

class _AiTokensScreenState extends ConsumerState<AiTokensScreen> {
  String? _selectedHistoryId;
  bool _refreshingAll = false;
  String? _refreshingId;

  Future<void> _refreshAll() async {
    setState(() => _refreshingAll = true);
    try {
      final count = await ref.read(aiTokenServiceProvider).refreshAllEnabled();
      ref.invalidate(aiAccountsProvider);
      if (_selectedHistoryId != null) {
        ref.invalidate(aiUsageHistoryProvider(_selectedHistoryId!));
      }
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text('$count akun AI aktif berhasil disegarkan.')),
        );
      }
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text('Gagal refresh semua akun: $e')),
        );
      }
    } finally {
      if (mounted) setState(() => _refreshingAll = false);
    }
  }

  Future<void> _refreshOne(String accountId) async {
    setState(() => _refreshingId = accountId);
    try {
      final snap =
          await ref.read(aiTokenServiceProvider).refreshAccount(accountId);
      ref.invalidate(aiAccountsProvider);
      ref.invalidate(aiUsageHistoryProvider(accountId));
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(
              snap.status == 'ok'
                  ? 'Snapshot kuota AI diperbarui.'
                  : (snap.errorMessage ?? 'Gagal menyegarkan kuota AI.'),
            ),
          ),
        );
      }
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text('Gagal menyegarkan akun: $e')),
        );
      }
    } finally {
      if (mounted) setState(() => _refreshingId = null);
    }
  }

  Future<void> _toggleEnabled(AiAccountWithLatest item) async {
    final a = item.account;
    try {
      await ref.read(aiTokenRepositoryProvider).upsertAccount(
            AiProviderAccountInput(
              id: a.id,
              provider: a.provider,
              label: a.label,
              baseUrl: a.baseUrl,
              orgOrProjectId: a.orgOrProjectId,
              monthlyBudgetUsd: a.monthlyBudgetUsd,
              tokenQuotaLimit: a.tokenQuotaLimit,
              alertThresholdPct: a.alertThresholdPct,
              refreshIntervalSec: a.refreshIntervalSec,
              enabled: !a.enabled,
            ),
          );
      ref.invalidate(aiAccountsProvider);
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text('Gagal mengubah status: $e')),
        );
      }
    }
  }

  Future<void> _confirmDelete(AiProviderAccount account) async {
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: const Text('Hapus Akun AI?'),
        content: Text(
          'Akun "${account.label}" dan API Key terenkripsi di Credential Vault akan dihapus permanen.',
        ),
        actions: <Widget>[
          TextButton(
            onPressed: () => Navigator.of(ctx).pop(false),
            child: const Text('Batal'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(ctx).pop(true),
            style: FilledButton.styleFrom(
              backgroundColor: context.tokens.danger,
              foregroundColor: Colors.white,
            ),
            child: const Text('Hapus'),
          ),
        ],
      ),
    );
    if (confirmed != true) return;
    await ref.read(aiTokenRepositoryProvider).deleteAccount(account.id);
    if (_selectedHistoryId == account.id) {
      setState(() => _selectedHistoryId = null);
    }
    ref.invalidate(aiAccountsProvider);
    if (mounted) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(
          content: Text('Akun AI dan secret key di vault berhasil dihapus.'),
        ),
      );
    }
  }

  Future<void> _openAccountForm({AiAccountWithLatest? editing}) async {
    final saved = await showModalBottomSheet<AiProviderAccount>(
      context: context,
      isScrollControlled: true,
      useSafeArea: true,
      showDragHandle: true,
      builder: (ctx) => _AiAccountFormSheet(editing: editing?.account),
    );
    if (saved != null) {
      setState(() => _selectedHistoryId = saved.id);
      ref.invalidate(aiAccountsProvider);
      ref.invalidate(aiUsageHistoryProvider(saved.id));
    }
  }

  @override
  Widget build(BuildContext context) {
    final accountsAsync = ref.watch(aiAccountsProvider);
    final t = context.tokens;

    return Scaffold(
      appBar: AppBar(
        title: const Text('AI Token & Kuota Online'),
        actions: <Widget>[
          IconButton(
            tooltip: 'Refresh Semua',
            onPressed: _refreshingAll ? null : _refreshAll,
            icon: _refreshingAll
                ? const SizedBox(
                    width: 18,
                    height: 18,
                    child: CircularProgressIndicator(strokeWidth: 2),
                  )
                : const Icon(Icons.refresh_rounded),
          ),
          Padding(
            padding: const EdgeInsets.only(right: 12),
            child: FilledButton.icon(
              onPressed: () => _openAccountForm(),
              icon: const Icon(Icons.add_rounded, size: 18),
              label: const Text('Tambah'),
            ),
          ),
        ],
      ),
      floatingActionButton: FloatingActionButton.extended(
        onPressed: () => _openAccountForm(),
        icon: const Icon(Icons.key_rounded),
        label: const Text('Akun AI'),
      ),
      body: accountsAsync.when(
        loading: () => const Center(child: CircularProgressIndicator()),
        error: (e, _) => Center(
          child: Padding(
            padding: const EdgeInsets.all(24),
            child: Text('Gagal memuat akun AI: $e'),
          ),
        ),
        data: (accounts) {
          final selectedId = _selectedHistoryId ??
              (accounts.isNotEmpty ? accounts.first.account.id : null);

          var totalBalanceUsd = 0.0;
          var totalSpentUsd = 0.0;
          var healthyCount = 0;
          var warningCount = 0;
          var errorCount = 0;

          for (final item in accounts) {
            final latest = item.latest;
            if (latest == null) continue;
            if (latest.balanceUsd != null && latest.balanceUsd!.isFinite) {
              totalBalanceUsd += latest.balanceUsd!;
            }
            if (latest.spentUsd != null && latest.spentUsd!.isFinite) {
              totalSpentUsd += latest.spentUsd!;
            }
            if (latest.status == 'error') {
              errorCount += 1;
            } else if (latest.remainingPct != null &&
                latest.remainingPct! <= item.account.alertThresholdPct) {
              warningCount += 1;
            } else if (latest.status == 'ok') {
              healthyCount += 1;
            }
          }

          return RefreshIndicator(
            onRefresh: _refreshAll,
            child: ListView(
              padding: const EdgeInsets.only(top: 10, bottom: 96),
              children: <Widget>[
                AwakenPageBody(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: <Widget>[
                      AwakenSurfaceCard(
                        padding: const EdgeInsets.all(14),
                        child: Row(
                          children: <Widget>[
                            Container(
                              padding: const EdgeInsets.all(10),
                              decoration: BoxDecoration(
                                color: t.primary.withValues(alpha: 0.14),
                                borderRadius: BorderRadius.circular(12),
                              ),
                              child: Icon(
                                Icons.shield_outlined,
                                color: t.primary,
                              ),
                            ),
                            const SizedBox(width: 12),
                            Expanded(
                              child: Text(
                                'Pantau sisa kredit USD, spend bulanan, & rate-limit 6 provider AI. API Key disimpan aman di Android Keystore lokal dan tidak dikirim via LAN Sync.',
                                style: TextStyle(
                                  fontSize: 12.5,
                                  color: t.textSecondary,
                                  height: 1.35,
                                ),
                              ),
                            ),
                          ],
                        ),
                      ),
                      const SizedBox(height: AwakenSpace.md),
                      LayoutBuilder(
                        builder: (context, constraints) {
                          final wide = constraints.maxWidth >= 680;
                          final cards = <Widget>[
                            _KpiCard(
                              label: 'Total Saldo Kredit',
                              value: formatUsd(totalBalanceUsd),
                              subtitle: 'Saldo kredit USD tersedia',
                              icon: Icons.bolt_rounded,
                              accent: t.primary,
                            ),
                            _KpiCard(
                              label: 'Pemakaian Tercatat',
                              value: formatUsd(totalSpentUsd),
                              subtitle: 'Spend yang dilaporkan provider',
                              icon: Icons.show_chart_rounded,
                              accent: t.warning,
                            ),
                            _KpiCard(
                              label: 'Akun Terhubung',
                              value: '${accounts.length}',
                              subtitle:
                                  '$healthyCount sehat · $warningCount menipis · $errorCount error',
                              icon: Icons.verified_user_rounded,
                              accent: t.accent,
                            ),
                          ];
                          if (wide) {
                            return Row(
                              children: <Widget>[
                                Expanded(child: cards[0]),
                                const SizedBox(width: AwakenSpace.md),
                                Expanded(child: cards[1]),
                                const SizedBox(width: AwakenSpace.md),
                                Expanded(child: cards[2]),
                              ],
                            );
                          }
                          return Column(
                            children: <Widget>[
                              Row(
                                children: <Widget>[
                                  Expanded(child: cards[0]),
                                  const SizedBox(width: AwakenSpace.md),
                                  Expanded(child: cards[1]),
                                ],
                              ),
                              const SizedBox(height: AwakenSpace.md),
                              cards[2],
                            ],
                          );
                        },
                      ),
                      const SizedBox(height: AwakenSpace.lg),
                      if (accounts.isEmpty)
                        AwakenSurfaceCard(
                          padding: const EdgeInsets.symmetric(
                            horizontal: 20,
                            vertical: 36,
                          ),
                          child: Column(
                            children: <Widget>[
                              Icon(
                                Icons.memory_rounded,
                                size: 44,
                                color: t.primary.withValues(alpha: 0.85),
                              ),
                              const SizedBox(height: 12),
                              const Text(
                                'Belum ada akun AI yang terhubung',
                                style: TextStyle(
                                  fontSize: 15,
                                  fontWeight: FontWeight.w700,
                                ),
                              ),
                              const SizedBox(height: 6),
                              Text(
                                'Tambahkan API Key OpenRouter, DeepSeek, OpenAI Admin, Anthropic Admin, Groq, atau Gemini untuk memantau kuota Anda dari Android.',
                                textAlign: TextAlign.center,
                                style: TextStyle(
                                  fontSize: 12.5,
                                  color: t.textMuted,
                                ),
                              ),
                              const SizedBox(height: 16),
                              FilledButton.icon(
                                onPressed: () => _openAccountForm(),
                                icon: const Icon(Icons.add_rounded),
                                label: const Text('Hubungkan Akun AI'),
                              ),
                            ],
                          ),
                        )
                      else ...<Widget>[
                        LayoutBuilder(
                          builder: (context, constraints) {
                            final twoCols = constraints.maxWidth >= 760;
                            if (!twoCols) {
                              return Column(
                                children: accounts
                                    .map(
                                      (item) => Padding(
                                        padding:
                                            const EdgeInsets.only(bottom: 12),
                                        child: _AiAccountCard(
                                          item: item,
                                          isSelected:
                                              item.account.id == selectedId,
                                          isRefreshing: _refreshingId ==
                                              item.account.id,
                                          onSelect: () => setState(
                                            () => _selectedHistoryId =
                                                item.account.id,
                                          ),
                                          onRefresh: () =>
                                              _refreshOne(item.account.id),
                                          onEdit: () =>
                                              _openAccountForm(editing: item),
                                          onToggleEnabled: () =>
                                              _toggleEnabled(item),
                                          onDelete: () =>
                                              _confirmDelete(item.account),
                                        ),
                                      ),
                                    )
                                    .toList(),
                              );
                            }
                            return GridView.builder(
                              shrinkWrap: true,
                              physics: const NeverScrollableScrollPhysics(),
                              gridDelegate:
                                  const SliverGridDelegateWithFixedCrossAxisCount(
                                crossAxisCount: 2,
                                crossAxisSpacing: 12,
                                mainAxisSpacing: 12,
                                mainAxisExtent: 262,
                              ),
                              itemCount: accounts.length,
                              itemBuilder: (_, idx) {
                                final item = accounts[idx];
                                return _AiAccountCard(
                                  item: item,
                                  isSelected: item.account.id == selectedId,
                                  isRefreshing:
                                      _refreshingId == item.account.id,
                                  onSelect: () => setState(
                                    () => _selectedHistoryId = item.account.id,
                                  ),
                                  onRefresh: () =>
                                      _refreshOne(item.account.id),
                                  onEdit: () => _openAccountForm(editing: item),
                                  onToggleEnabled: () => _toggleEnabled(item),
                                  onDelete: () => _confirmDelete(item.account),
                                );
                              },
                            );
                          },
                        ),
                        if (selectedId != null) ...<Widget>[
                          const SizedBox(height: AwakenSpace.lg),
                          _AiHistorySection(
                            accounts: accounts,
                            selectedId: selectedId,
                            onSelectAccount: (id) =>
                                setState(() => _selectedHistoryId = id),
                          ),
                        ],
                      ],
                    ],
                  ),
                ),
              ],
            ),
          );
        },
      ),
    );
  }
}

class _KpiCard extends StatelessWidget {
  final String label;
  final String value;
  final String subtitle;
  final IconData icon;
  final Color accent;

  const _KpiCard({
    required this.label,
    required this.value,
    required this.subtitle,
    required this.icon,
    required this.accent,
  });

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    return AwakenSurfaceCard(
      padding: const EdgeInsets.all(14),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          Row(
            children: <Widget>[
              Expanded(
                child: Text(
                  label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(fontSize: 12, color: t.textMuted),
                ),
              ),
              const SizedBox(width: 6),
              Icon(icon, size: 18, color: accent),
            ],
          ),
          const SizedBox(height: 6),
          Text(
            value,
            style: const TextStyle(
              fontSize: 22,
              fontWeight: FontWeight.w800,
              fontFeatures: <FontFeature>[FontFeature.tabularFigures()],
            ),
          ),
          const SizedBox(height: 2),
          Text(
            subtitle,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: TextStyle(fontSize: 11, color: t.textMuted),
          ),
        ],
      ),
    );
  }
}

class _AiAccountCard extends StatelessWidget {
  final AiAccountWithLatest item;
  final bool isSelected;
  final bool isRefreshing;
  final VoidCallback onSelect;
  final VoidCallback onRefresh;
  final VoidCallback onEdit;
  final VoidCallback onToggleEnabled;
  final VoidCallback onDelete;

  const _AiAccountCard({
    required this.item,
    required this.isSelected,
    required this.isRefreshing,
    required this.onSelect,
    required this.onRefresh,
    required this.onEdit,
    required this.onToggleEnabled,
    required this.onDelete,
  });

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final a = item.account;
    final latest = item.latest;
    final providerColor = aiProviderAccentColor(a.provider, isDark: t.isDark);
    final isError = latest?.status == 'error';
    final pct = latest?.remainingPct;
    final isLow = pct != null && pct <= a.alertThresholdPct;

    final Color statusColor;
    final String statusText;
    if (!a.enabled) {
      statusColor = t.textMuted;
      statusText = 'Nonaktif';
    } else if (isError) {
      statusColor = t.danger;
      statusText = 'Error';
    } else if (isLow) {
      statusColor = t.warning;
      statusText = 'Menipis';
    } else if (latest != null) {
      statusColor = t.accent;
      statusText = 'Online';
    } else {
      statusColor = t.primary;
      statusText = 'Belum Poll';
    }

    final barColor = isError
        ? t.danger
        : isLow
            ? t.warning
            : t.primary;
    final progressValue =
        pct != null ? (pct.clamp(3.0, 100.0) / 100.0) : 1.0;

    return AwakenSurfaceCard(
      onTap: onSelect,
      padding: const EdgeInsets.all(14),
      borderColor: isSelected ? t.primary.withValues(alpha: 0.7) : null,
      child: Opacity(
        opacity: a.enabled ? 1.0 : 0.65,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                Container(
                  width: 36,
                  height: 36,
                  decoration: BoxDecoration(
                    color: providerColor.withValues(alpha: 0.16),
                    borderRadius: BorderRadius.circular(10),
                  ),
                  child: Icon(
                    aiProviderIconData(a.provider),
                    size: 19,
                    color: providerColor,
                  ),
                ),
                const SizedBox(width: 10),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: <Widget>[
                      Wrap(
                        spacing: 6,
                        runSpacing: 4,
                        crossAxisAlignment: WrapCrossAlignment.center,
                        children: <Widget>[
                          Text(
                            a.provider.displayName,
                            style: TextStyle(
                              fontSize: 10.5,
                              fontWeight: FontWeight.w800,
                              color: providerColor,
                            ),
                          ),
                          Container(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 7,
                              vertical: 2,
                            ),
                            decoration: BoxDecoration(
                              color: statusColor.withValues(alpha: 0.15),
                              borderRadius: BorderRadius.circular(999),
                            ),
                            child: Text(
                              statusText,
                              style: TextStyle(
                                fontSize: 10,
                                fontWeight: FontWeight.w700,
                                color: statusColor,
                              ),
                            ),
                          ),
                        ],
                      ),
                      const SizedBox(height: 2),
                      Text(
                        a.label,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: const TextStyle(
                          fontSize: 14,
                          fontWeight: FontWeight.w700,
                        ),
                      ),
                      Text(
                        'Key: ${a.apiKeyMasked.isEmpty ? '••••••••' : a.apiKeyMasked}',
                        style: TextStyle(
                          fontSize: 10.5,
                          color: t.textMuted,
                          fontFamily: 'monospace',
                        ),
                      ),
                    ],
                  ),
                ),
                IconButton(
                  tooltip: 'Refresh sekarang',
                  onPressed: isRefreshing ? null : onRefresh,
                  icon: isRefreshing
                      ? const SizedBox(
                          width: 16,
                          height: 16,
                          child: CircularProgressIndicator(strokeWidth: 2),
                        )
                      : const Icon(Icons.refresh_rounded, size: 18),
                  visualDensity: VisualDensity.compact,
                ),
                PopupMenuButton<String>(
                  padding: EdgeInsets.zero,
                  iconSize: 18,
                  onSelected: (val) {
                    if (val == 'edit') onEdit();
                    if (val == 'toggle') onToggleEnabled();
                    if (val == 'delete') onDelete();
                  },
                  itemBuilder: (_) => <PopupMenuEntry<String>>[
                    const PopupMenuItem<String>(
                      value: 'edit',
                      child: Text('Edit Akun'),
                    ),
                    PopupMenuItem<String>(
                      value: 'toggle',
                      child: Text(a.enabled ? 'Nonaktifkan' : 'Aktifkan'),
                    ),
                    const PopupMenuItem<String>(
                      value: 'delete',
                      child: Text('Hapus Akun'),
                    ),
                  ],
                ),
              ],
            ),
            const SizedBox(height: 12),
            Row(
              mainAxisAlignment: MainAxisAlignment.spaceBetween,
              children: <Widget>[
                Text(
                  'Sisa Kuota (ambang ${a.alertThresholdPct.toStringAsFixed(0)}%)',
                  style: TextStyle(fontSize: 11, color: t.textMuted),
                ),
                Text(
                  pct != null ? '${pct.toStringAsFixed(1)}%' : 'Terverifikasi',
                  style: const TextStyle(
                    fontSize: 12,
                    fontWeight: FontWeight.w700,
                    fontFeatures: <FontFeature>[FontFeature.tabularFigures()],
                  ),
                ),
              ],
            ),
            const SizedBox(height: 5),
            ClipRRect(
              borderRadius: BorderRadius.circular(999),
              child: LinearProgressIndicator(
                value: progressValue,
                minHeight: 7,
                backgroundColor: t.surfaceSubtle,
                valueColor: AlwaysStoppedAnimation<Color>(barColor),
              ),
            ),
            const SizedBox(height: 10),
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
              decoration: BoxDecoration(
                color: t.surfaceSubtle,
                borderRadius: BorderRadius.circular(10),
                border: Border.all(color: t.border),
              ),
              child: Row(
                children: <Widget>[
                  Expanded(
                    child: _MetricCol(
                      label: 'Saldo / Sisa',
                      value: latest?.balanceUsd != null
                          ? formatUsd(latest!.balanceUsd)
                          : formatCompactTokens(latest?.tokensRemaining),
                    ),
                  ),
                  Expanded(
                    child: _MetricCol(
                      label: 'Terpakai',
                      value: latest?.spentUsd != null
                          ? formatUsd(latest!.spentUsd)
                          : formatCompactTokens(latest?.tokensUsed),
                    ),
                  ),
                  Expanded(
                    child: _MetricCol(
                      label: latest?.requestsRemaining != null
                          ? 'Req Sisa'
                          : 'Batas',
                      value: latest?.requestsRemaining != null
                          ? '${latest!.requestsRemaining}/${latest.requestsLimit ?? '—'}'
                          : (latest?.limitUsd != null
                              ? formatUsd(latest!.limitUsd)
                              : formatCompactTokens(latest?.tokensLimit)),
                    ),
                  ),
                ],
              ),
            ),
            if (isError && latest?.errorMessage != null) ...<Widget>[
              const SizedBox(height: 8),
              Container(
                padding: const EdgeInsets.all(8),
                decoration: BoxDecoration(
                  color: t.danger.withValues(alpha: 0.12),
                  borderRadius: BorderRadius.circular(8),
                  border: Border.all(color: t.danger.withValues(alpha: 0.3)),
                ),
                child: Text(
                  latest!.errorMessage!,
                  maxLines: 2,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(fontSize: 11, color: t.danger),
                ),
              ),
            ],
            const SizedBox(height: 8),
            Row(
              mainAxisAlignment: MainAxisAlignment.spaceBetween,
              children: <Widget>[
                Text(
                  latest != null
                      ? 'Sync ${_formatRelativeTimestamp(latest.fetchedAt)}'
                      : 'Belum disinkronkan',
                  style: TextStyle(fontSize: 11, color: t.textMuted),
                ),
                Text(
                  isSelected ? 'Grafik aktif' : 'Ketuk untuk grafik',
                  style: TextStyle(
                    fontSize: 11,
                    fontWeight: FontWeight.w600,
                    color: t.primary,
                  ),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}

class _MetricCol extends StatelessWidget {
  final String label;
  final String value;

  const _MetricCol({required this.label, required this.value});

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    return Column(
      children: <Widget>[
        Text(label, style: TextStyle(fontSize: 10, color: t.textMuted)),
        const SizedBox(height: 2),
        Text(
          value,
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: const TextStyle(
            fontSize: 12,
            fontWeight: FontWeight.w700,
            fontFeatures: <FontFeature>[FontFeature.tabularFigures()],
          ),
        ),
      ],
    );
  }
}

class _AiHistorySection extends ConsumerWidget {
  final List<AiAccountWithLatest> accounts;
  final String selectedId;
  final ValueChanged<String> onSelectAccount;

  const _AiHistorySection({
    required this.accounts,
    required this.selectedId,
    required this.onSelectAccount,
  });

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final t = context.tokens;
    final historyAsync = ref.watch(aiUsageHistoryProvider(selectedId));

    return AwakenSurfaceCard(
      padding: const EdgeInsets.all(16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          Row(
            children: <Widget>[
              Icon(Icons.layers_rounded, size: 18, color: t.primary),
              const SizedBox(width: 8),
              const Expanded(
                child: Text(
                  'Riwayat Sisa Kuota & Saldo',
                  style: TextStyle(fontSize: 14, fontWeight: FontWeight.w700),
                ),
              ),
              DropdownButton<String>(
                value: selectedId,
                underline: const SizedBox.shrink(),
                isDense: true,
                items: accounts
                    .map(
                      (item) => DropdownMenuItem<String>(
                        value: item.account.id,
                        child: Text(
                          item.account.label,
                          style: const TextStyle(fontSize: 12),
                        ),
                      ),
                    )
                    .toList(),
                onChanged: (v) {
                  if (v != null) onSelectAccount(v);
                },
              ),
            ],
          ),
          const SizedBox(height: 4),
          Text(
            'Hingga 30 snapshot terakhir yang tersimpan lokal di SQLite.',
            style: TextStyle(fontSize: 11, color: t.textMuted),
          ),
          const SizedBox(height: 14),
          SizedBox(
            height: 165,
            child: historyAsync.when(
              loading: () => const Center(child: CircularProgressIndicator()),
              error: (e, _) => Center(child: Text('Gagal memuat riwayat: $e')),
              data: (rows) {
                if (rows.isEmpty) {
                  return Center(
                    child: Text(
                      'Belum ada riwayat snapshot. Tekan Refresh pada kartu akun.',
                      style: TextStyle(fontSize: 12, color: t.textMuted),
                    ),
                  );
                }
                final values = rows.map((h) {
                  if (h.remainingPct != null) return h.remainingPct!;
                  if (h.balanceUsd != null) return h.balanceUsd!;
                  if (h.spentUsd != null) return h.spentUsd!;
                  return 0.0;
                }).toList();

                return CustomPaint(
                  painter: _AiHistoryChartPainter(
                    values: values,
                    lineColor: t.primary,
                    gridColor: t.border,
                    labelColor: t.textMuted,
                  ),
                );
              },
            ),
          ),
        ],
      ),
    );
  }
}

class _AiHistoryChartPainter extends CustomPainter {
  final List<double> values;
  final Color lineColor;
  final Color gridColor;
  final Color labelColor;

  const _AiHistoryChartPainter({
    required this.values,
    required this.lineColor,
    required this.gridColor,
    required this.labelColor,
  });

  @override
  void paint(Canvas canvas, Size size) {
    if (values.isEmpty) return;
    const leftPad = 34.0;
    const bottomPad = 14.0;
    const topPad = 10.0;
    final chartW = (size.width - leftPad - 8).clamp(1.0, size.width);
    final chartH = (size.height - topPad - bottomPad).clamp(1.0, size.height);

    final minV = values.reduce((a, b) => a < b ? a : b);
    var maxV = values.reduce((a, b) => a > b ? a : b);
    if ((maxV - minV).abs() < 1e-6) {
      maxV = minV + 10.0;
    }

    final gridPaint = Paint()
      ..color = gridColor
      ..strokeWidth = 1;
    for (var i = 0; i <= 2; i++) {
      final y = topPad + chartH * (i / 2.0);
      canvas.drawLine(
        Offset(leftPad, y),
        Offset(leftPad + chartW, y),
        gridPaint,
      );
      final labelVal = maxV - (maxV - minV) * (i / 2.0);
      final tp = TextPainter(
        text: TextSpan(
          text: labelVal.toStringAsFixed(0),
          style: TextStyle(fontSize: 10, color: labelColor),
        ),
        textDirection: TextDirection.ltr,
      )..layout();
      tp.paint(canvas, Offset(2, y - tp.height / 2));
    }

    final points = <Offset>[];
    for (var i = 0; i < values.length; i++) {
      final x = values.length == 1
          ? leftPad + chartW / 2
          : leftPad + chartW * (i / (values.length - 1));
      final norm = (values[i] - minV) / (maxV - minV);
      final y = topPad + chartH * (1.0 - norm);
      points.add(Offset(x, y));
    }

    final linePath = Path()..moveTo(points.first.dx, points.first.dy);
    for (var i = 1; i < points.length; i++) {
      linePath.lineTo(points[i].dx, points[i].dy);
    }

    if (points.length >= 2) {
      final fillPath = Path.from(linePath)
        ..lineTo(points.last.dx, topPad + chartH)
        ..lineTo(points.first.dx, topPad + chartH)
        ..close();
      final fillPaint = Paint()
        ..shader = LinearGradient(
          begin: Alignment.topCenter,
          end: Alignment.bottomCenter,
          colors: <Color>[
            lineColor.withValues(alpha: 0.36),
            lineColor.withValues(alpha: 0.02),
          ],
        ).createShader(Rect.fromLTWH(leftPad, topPad, chartW, chartH));
      canvas.drawPath(fillPath, fillPaint);
    }

    final strokePaint = Paint()
      ..color = lineColor
      ..style = PaintingStyle.stroke
      ..strokeWidth = 2.2
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    canvas.drawPath(linePath, strokePaint);

    final dotPaint = Paint()..color = lineColor;
    for (final pt in points) {
      canvas.drawCircle(pt, 3.2, dotPaint);
    }
  }

  @override
  bool shouldRepaint(covariant _AiHistoryChartPainter oldDelegate) {
    return oldDelegate.values != values || oldDelegate.lineColor != lineColor;
  }
}

class _AiAccountFormSheet extends ConsumerStatefulWidget {
  final AiProviderAccount? editing;

  const _AiAccountFormSheet({this.editing});

  @override
  ConsumerState<_AiAccountFormSheet> createState() =>
      _AiAccountFormSheetState();
}

class _AiAccountFormSheetState extends ConsumerState<_AiAccountFormSheet> {
  late AiProviderId _provider;
  late final TextEditingController _labelCtrl;
  late final TextEditingController _keyCtrl;
  late final TextEditingController _baseUrlCtrl;
  late final TextEditingController _orgCtrl;
  late final TextEditingController _budgetCtrl;
  late final TextEditingController _quotaCtrl;
  late final TextEditingController _thresholdCtrl;
  late int _intervalSec;
  late bool _enabled;
  bool _showKey = false;
  bool _testing = false;
  bool _saving = false;
  AiUsageSnapshot? _probe;

  @override
  void initState() {
    super.initState();
    final e = widget.editing;
    _provider = e?.provider ?? AiProviderId.openrouter;
    _labelCtrl = TextEditingController(text: e?.label ?? '');
    _keyCtrl = TextEditingController();
    _baseUrlCtrl = TextEditingController(text: e?.baseUrl ?? '');
    _orgCtrl = TextEditingController(text: e?.orgOrProjectId ?? '');
    _budgetCtrl = TextEditingController(
      text: e?.monthlyBudgetUsd != null ? '${e!.monthlyBudgetUsd}' : '',
    );
    _quotaCtrl = TextEditingController(
      text: e?.tokenQuotaLimit != null ? '${e!.tokenQuotaLimit}' : '',
    );
    _thresholdCtrl = TextEditingController(
      text: e != null ? e.alertThresholdPct.toStringAsFixed(0) : '20',
    );
    _intervalSec = e?.refreshIntervalSec ?? 300;
    _enabled = e?.enabled ?? true;
  }

  @override
  void dispose() {
    _labelCtrl.dispose();
    _keyCtrl.dispose();
    _baseUrlCtrl.dispose();
    _orgCtrl.dispose();
    _budgetCtrl.dispose();
    _quotaCtrl.dispose();
    _thresholdCtrl.dispose();
    super.dispose();
  }

  AiProviderAccountInput _buildInput() {
    return AiProviderAccountInput(
      id: widget.editing?.id,
      provider: _provider,
      label: _labelCtrl.text.trim().isEmpty
          ? _provider.displayName
          : _labelCtrl.text.trim(),
      apiKey: _keyCtrl.text.trim().isEmpty ? null : _keyCtrl.text.trim(),
      baseUrl:
          _baseUrlCtrl.text.trim().isEmpty ? null : _baseUrlCtrl.text.trim(),
      orgOrProjectId:
          _orgCtrl.text.trim().isEmpty ? null : _orgCtrl.text.trim(),
      monthlyBudgetUsd: double.tryParse(_budgetCtrl.text.trim()),
      tokenQuotaLimit: int.tryParse(_quotaCtrl.text.trim()),
      alertThresholdPct: double.tryParse(_thresholdCtrl.text.trim()) ?? 20.0,
      refreshIntervalSec: _intervalSec,
      enabled: _enabled,
    );
  }

  Future<void> _testConnection() async {
    if (_keyCtrl.text.trim().isEmpty && widget.editing == null) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(
          content: Text('Masukkan API Key terlebih dahulu sebelum uji koneksi.'),
        ),
      );
      return;
    }
    setState(() {
      _testing = true;
      _probe = null;
    });
    try {
      final res =
          await ref.read(aiTokenServiceProvider).testConnection(_buildInput());
      if (mounted) setState(() => _probe = res);
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text('Uji koneksi gagal: $e')),
        );
      }
    } finally {
      if (mounted) setState(() => _testing = false);
    }
  }

  Future<void> _save() async {
    if (_labelCtrl.text.trim().isEmpty) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(content: Text('Label akun AI wajib diisi.')),
      );
      return;
    }
    if (widget.editing == null && _keyCtrl.text.trim().isEmpty) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(content: Text('API Key wajib diisi untuk akun AI baru.')),
      );
      return;
    }
    setState(() => _saving = true);
    try {
      final saved = await ref
          .read(aiTokenServiceProvider)
          .saveAndRefreshAccount(_buildInput());
      if (mounted) Navigator.of(context).pop(saved);
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(content: Text('Gagal menyimpan akun: $e')),
        );
      }
    } finally {
      if (mounted) setState(() => _saving = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final bottomInset = MediaQuery.viewInsetsOf(context).bottom;

    return Padding(
      padding: EdgeInsets.fromLTRB(16, 4, 16, 16 + bottomInset),
      child: SingleChildScrollView(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          mainAxisSize: MainAxisSize.min,
          children: <Widget>[
            Text(
              widget.editing == null
                  ? 'Hubungkan Akun Provider AI'
                  : 'Edit Akun Provider AI',
              style: const TextStyle(fontSize: 16, fontWeight: FontWeight.w800),
            ),
            const SizedBox(height: 4),
            Text(
              _provider.note,
              style: TextStyle(fontSize: 11.5, color: t.textMuted),
            ),
            const SizedBox(height: 14),
            DropdownButtonFormField<AiProviderId>(
              initialValue: _provider,
              decoration: const InputDecoration(labelText: 'Provider AI'),
              items: AiProviderId.values
                  .map(
                    (p) => DropdownMenuItem<AiProviderId>(
                      value: p,
                      child: Text('${p.displayName} (${p.badge})'),
                    ),
                  )
                  .toList(),
              onChanged: (v) {
                if (v != null) {
                  setState(() {
                    _provider = v;
                    _probe = null;
                  });
                }
              },
            ),
            const SizedBox(height: 10),
            TextField(
              controller: _labelCtrl,
              decoration: InputDecoration(
                labelText: 'Label Akun',
                hintText: 'Contoh: ${_provider.displayName} Pribadi',
              ),
            ),
            const SizedBox(height: 10),
            TextField(
              controller: _keyCtrl,
              obscureText: !_showKey,
              decoration: InputDecoration(
                labelText: widget.editing == null
                    ? 'API Key'
                    : 'API Key Baru (kosongkan jika tetap)',
                hintText: _provider.keyHint,
                suffixIcon: IconButton(
                  onPressed: () => setState(() => _showKey = !_showKey),
                  icon: Icon(
                    _showKey
                        ? Icons.visibility_off_rounded
                        : Icons.visibility_rounded,
                  ),
                ),
              ),
            ),
            const SizedBox(height: 10),
            Row(
              children: <Widget>[
                Expanded(
                  child: TextField(
                    controller: _budgetCtrl,
                    keyboardType:
                        const TextInputType.numberWithOptions(decimal: true),
                    decoration: const InputDecoration(
                      labelText: 'Budget USD (Opsional)',
                      hintText: '25',
                    ),
                  ),
                ),
                const SizedBox(width: 10),
                Expanded(
                  child: TextField(
                    controller: _quotaCtrl,
                    keyboardType: TextInputType.number,
                    decoration: const InputDecoration(
                      labelText: 'Kuota Token (Opsional)',
                      hintText: '1000000',
                    ),
                  ),
                ),
              ],
            ),
            const SizedBox(height: 10),
            Row(
              children: <Widget>[
                Expanded(
                  child: TextField(
                    controller: _thresholdCtrl,
                    keyboardType: TextInputType.number,
                    decoration: const InputDecoration(
                      labelText: 'Ambang Peringatan (%)',
                    ),
                  ),
                ),
                const SizedBox(width: 10),
                Expanded(
                  child: DropdownButtonFormField<int>(
                    initialValue: _intervalSec,
                    decoration: const InputDecoration(labelText: 'Interval'),
                    items: const <DropdownMenuItem<int>>[
                      DropdownMenuItem<int>(value: 60, child: Text('1 menit')),
                      DropdownMenuItem<int>(value: 300, child: Text('5 menit')),
                      DropdownMenuItem<int>(value: 900, child: Text('15 menit')),
                      DropdownMenuItem<int>(value: 3600, child: Text('1 jam')),
                    ],
                    onChanged: (v) {
                      if (v != null) setState(() => _intervalSec = v);
                    },
                  ),
                ),
              ],
            ),
            const SizedBox(height: 10),
            TextField(
              controller: _baseUrlCtrl,
              decoration: InputDecoration(
                labelText: 'Custom Base URL (Opsional)',
                hintText: _provider.defaultBaseUrl,
              ),
            ),
            if (_provider.supportsOrg) ...<Widget>[
              const SizedBox(height: 10),
              TextField(
                controller: _orgCtrl,
                decoration: const InputDecoration(
                  labelText: 'Organization ID (Opsional)',
                  hintText: 'org-...',
                ),
              ),
            ],
            SwitchListTile(
              contentPadding: EdgeInsets.zero,
              title: const Text(
                'Aktifkan pemantauan akun ini',
                style: TextStyle(fontSize: 13),
              ),
              value: _enabled,
              onChanged: (v) => setState(() => _enabled = v),
            ),
            if (_probe != null) ...<Widget>[
              Container(
                padding: const EdgeInsets.all(10),
                decoration: BoxDecoration(
                  color: (_probe!.status == 'ok' ? t.accent : t.danger)
                      .withValues(alpha: 0.12),
                  borderRadius: BorderRadius.circular(10),
                  border: Border.all(
                    color: (_probe!.status == 'ok' ? t.accent : t.danger)
                        .withValues(alpha: 0.35),
                  ),
                ),
                child: Text(
                  _probe!.status == 'ok'
                      ? 'Terhubung (${_probe!.metricKind}) · Saldo: ${formatUsd(_probe!.balanceUsd)} · Spend: ${formatUsd(_probe!.spentUsd)} · Sisa: ${formatCompactTokens(_probe!.tokensRemaining)}${_probe!.remainingPct != null ? ' (${_probe!.remainingPct!.toStringAsFixed(1)}%)' : ''}'
                      : (_probe!.errorMessage ?? 'Koneksi gagal.'),
                  style: TextStyle(
                    fontSize: 12,
                    color: _probe!.status == 'ok' ? t.accent : t.danger,
                  ),
                ),
              ),
              const SizedBox(height: 10),
            ],
            Row(
              children: <Widget>[
                Expanded(
                  child: OutlinedButton.icon(
                    onPressed: _testing ? null : _testConnection,
                    icon: _testing
                        ? const SizedBox(
                            width: 14,
                            height: 14,
                            child: CircularProgressIndicator(strokeWidth: 2),
                          )
                        : const Icon(Icons.wifi_tethering_rounded, size: 16),
                    label: Text(_testing ? 'Menguji...' : 'Uji Koneksi'),
                  ),
                ),
                const SizedBox(width: 10),
                Expanded(
                  child: FilledButton.icon(
                    onPressed: _saving ? null : _save,
                    icon: _saving
                        ? const SizedBox(
                            width: 14,
                            height: 14,
                            child: CircularProgressIndicator(strokeWidth: 2),
                          )
                        : const Icon(Icons.save_rounded, size: 16),
                    label: Text(_saving ? 'Menyimpan...' : 'Simpan'),
                  ),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}
