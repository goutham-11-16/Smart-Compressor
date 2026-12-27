export type ScreenId =
  | 'dashboard'
  | 'details'
  | 'auto'
  | 'manual'
  | 'processing'
  | 'comparison'
  | 'metadata'
  | 'history'
  | 'settings';

export type QualityProfile = 'max_quality' | 'balanced' | 'max_savings';
export type CodecFamily = 'h264' | 'hevc' | 'av1';
export type PreservationLevel = 'full' | 'compatible' | 'best_effort';

export interface PreservationSettings {
  recordingDate: boolean;
  gpsMetadata: boolean;
  hdrAndColor: boolean;
  level: PreservationLevel;
}

export interface VerificationCheck {
  field: string;
  expected: string | null;
  actual: string | null;
  status: 'preserved' | 'modified' | 'missing' | 'warning' | 'failed';
  message: string | null;
}

export const TauriBridge = {
  isTauriAvailable(): boolean {
    return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
  },
};
