import React from 'react';
import type { AiProviderId } from '../types';

export interface AiProviderVisual {
  colorClass: string;
  glowRgba: string;
  label: string;
}

export const AI_PROVIDER_VISUAL: Record<AiProviderId, AiProviderVisual> = {
  openrouter: {
    colorClass: 'text-indigo-400',
    glowRgba: 'rgba(129, 140, 248, 0.78)',
    label: 'OpenRouter',
  },
  deepseek: {
    colorClass: 'text-sky-400',
    glowRgba: 'rgba(56, 189, 248, 0.80)',
    label: 'DeepSeek',
  },
  openai_admin: {
    colorClass: 'text-emerald-400',
    glowRgba: 'rgba(52, 211, 153, 0.78)',
    label: 'OpenAI',
  },
  anthropic_admin: {
    colorClass: 'text-amber-400',
    glowRgba: 'rgba(251, 191, 36, 0.78)',
    label: 'Anthropic',
  },
  groq: {
    colorClass: 'text-orange-400',
    glowRgba: 'rgba(251, 146, 60, 0.80)',
    label: 'Groq',
  },
  gemini: {
    colorClass: 'text-blue-400',
    glowRgba: 'rgba(96, 165, 250, 0.82)',
    label: 'Gemini',
  },
};

interface AiProviderIconProps {
  provider: AiProviderId | null | undefined;
  className?: string;
}

export const AiProviderIcon: React.FC<AiProviderIconProps> = ({
  provider,
  className = 'h-3.5 w-3.5',
}) => {
  switch (provider) {
    case 'gemini':
      return (
        <svg viewBox="0 0 24 24" fill="currentColor" className={className} aria-hidden="true">
          <path d="M12 2c.75 4.85 3.15 7.25 8 8-4.85.75-7.25 3.15-8 8-.75-4.85-3.15-7.25-8-8 4.85-.75 7.25-3.15 8-8Z" />
          <circle cx="18.5" cy="5.5" r="1.5" opacity="0.8" />
        </svg>
      );

    case 'openai_admin':
      return (
        <svg
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.9"
          strokeLinecap="round"
          strokeLinejoin="round"
          className={className}
          aria-hidden="true"
        >
          <path d="M12 3.2a4.4 4.4 0 0 1 3.8 2.2l2.6 1.5a4.4 4.4 0 0 1 1.6 6 4.4 4.4 0 0 1-1.6 6l-2.6 1.5a4.4 4.4 0 0 1-7.6 0l-2.6-1.5a4.4 4.4 0 0 1-1.6-6 4.4 4.4 0 0 1 1.6-6l2.6-1.5A4.4 4.4 0 0 1 12 3.2Z" />
          <circle cx="12" cy="12" r="3.1" />
        </svg>
      );

    case 'anthropic_admin':
      return (
        <svg
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          strokeWidth="2.1"
          strokeLinecap="round"
          className={className}
          aria-hidden="true"
        >
          <path d="M12 3v18M4.2 7.5l15.6 9M19.8 7.5 4.2 16.5" />
        </svg>
      );

    case 'deepseek':
      return (
        <svg
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.9"
          strokeLinecap="round"
          strokeLinejoin="round"
          className={className}
          aria-hidden="true"
        >
          <path d="M4 13.5C4 8.8 7.8 5 12.5 5c4.1 0 7.5 3 7.5 7.2 0 3.7-3 6.8-7.2 6.8-2.9 0-5.4-1.3-6.8-3.4" />
          <path d="M7.5 13c1.6-1.7 3.9-2.2 6.2-1.4 1.6.5 2.8 1.5 3.8 2.9" />
          <circle cx="15" cy="9.2" r="1.1" fill="currentColor" stroke="none" />
        </svg>
      );

    case 'openrouter':
      return (
        <svg
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          strokeWidth="2"
          strokeLinecap="round"
          strokeLinejoin="round"
          className={className}
          aria-hidden="true"
        >
          <circle cx="5.5" cy="12" r="2.2" fill="currentColor" stroke="none" />
          <circle cx="18.5" cy="6.5" r="2.2" fill="currentColor" stroke="none" />
          <circle cx="18.5" cy="17.5" r="2.2" fill="currentColor" stroke="none" />
          <path d="M7.7 12h3.1c1.6 0 2.5-5.5 5.5-5.5M7.7 12h3.1c1.6 0 2.5 5.5 5.5 5.5" />
        </svg>
      );

    case 'groq':
      return (
        <svg viewBox="0 0 24 24" fill="currentColor" className={className} aria-hidden="true">
          <path d="M13.3 2.5 5.2 13.2h5.7L9.7 21.5l9.1-11.2h-5.6l.1-7.8Z" />
        </svg>
      );

    default:
      return (
        <svg
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.9"
          strokeLinecap="round"
          strokeLinejoin="round"
          className={className}
          aria-hidden="true"
        >
          <rect x="6" y="6" width="12" height="12" rx="3" />
          <path d="M9.5 12h5M12 9.5v5M9 2v2M15 2v2M9 20v2M15 20v2M2 9h2M2 15h2M20 9h2M20 15h2" />
        </svg>
      );
  }
};
