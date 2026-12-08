import React from 'react';
import { AlertTriangle, RotateCcw } from 'lucide-react';

interface State {
  hasError: boolean;
  message: string;
}

export class ErrorBoundary extends React.Component<
  { children: React.ReactNode; fallbackTitle?: string },
  State
> {
  state: State = { hasError: false, message: '' };

  static getDerivedStateFromError(error: Error): State {
    return {
      hasError: true,
      message: error?.message || 'Terjadi kesalahan rendering UI.',
    };
  }

  componentDidCatch(error: Error, info: React.ErrorInfo): void {
    console.error('[AWAKEN UI ErrorBoundary]', error, info);
  }

  render(): React.ReactNode {
    if (!this.state.hasError) {
      return this.props.children;
    }
    return (
      <div className="flex h-full w-full flex-col items-center justify-center gap-2 rounded-xl border border-rose-500/30 bg-rose-500/10 p-4 text-center">
        <AlertTriangle className="h-5 w-5 text-rose-400" />
        <p className="text-xs font-semibold text-[var(--text-primary)]">
          {this.props.fallbackTitle ?? 'Panel tidak dapat dimuat'}
        </p>
        <p className="max-w-[280px] truncate text-[11px] text-[var(--text-muted)]">
          {this.state.message}
        </p>
        <button
          type="button"
          onClick={() => this.setState({ hasError: false, message: '' })}
          className="inline-flex items-center gap-1.5 rounded-lg bg-rose-500/20 px-2.5 py-1 text-[11px] font-medium text-rose-300 transition hover:bg-rose-500/30"
        >
          <RotateCcw className="h-3 w-3" />
          Muat Ulang
        </button>
      </div>
    );
  }
}
