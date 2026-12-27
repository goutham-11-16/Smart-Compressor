import React, { useState } from 'react';
import {
  CodecFamily,
  PreservationSettings,
  QualityProfile,
  ScreenId,
  VerificationCheck,
} from './services/bridge';

const NAV_ITEMS: { id: ScreenId; label: string }[] = [
  { id: 'dashboard', label: 'Dashboard' },
  { id: 'details', label: 'Video details' },
  { id: 'auto', label: 'Smart Auto' },
  { id: 'manual', label: 'Manual settings' },
  { id: 'processing', label: 'Processing' },
  { id: 'comparison', label: 'Comparison' },
  { id: 'metadata', label: 'Metadata report' },
  { id: 'history', label: 'History' },
  { id: 'settings', label: 'Settings' },
];

const SAMPLE_CHECKS: VerificationCheck[] = [
  { field: 'recording_timestamp', expected: '2023-07-15T14:30:00+05:30', actual: '2023-07-15T14:30:00+05:30', status: 'preserved', message: null },
  { field: 'gps_coordinates', expected: '12.9716, 77.5946', actual: '12.9716, 77.5946', status: 'preserved', message: null },
  { field: 'hdr_color_profile', expected: 'HDR', actual: 'HDR', status: 'preserved', message: null },
  { field: 'orientation', expected: '0°', actual: '0°', status: 'preserved', message: null },
  { field: 'duration', expected: '20.00s', actual: '20.00s', status: 'preserved', message: null },
];

export default function App() {
  const [screen, setScreen] = useState<ScreenId>('dashboard');
  const [profile, setProfile] = useState<QualityProfile>('balanced');
  const [codec, setCodec] = useState<CodecFamily>('hevc');
  const [crf, setCrf] = useState<number>(24);
  const [hardware, setHardware] = useState<boolean>(true);
  const [preservation, setPreservation] = useState<PreservationSettings>({
    recordingDate: true,
    gpsMetadata: true,
    hdrAndColor: true,
    level: 'full',
  });

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="brand">
          <h1>SmartCompress</h1>
          <span className="badge">Offline</span>
        </div>
        {NAV_ITEMS.map((item) => (
          <button
            key={item.id}
            className={`nav-btn ${screen === item.id ? 'active' : ''}`}
            onClick={() => setScreen(item.id)}
          >
            {item.label}
          </button>
        ))}
      </aside>

      <main className="content">
        {screen === 'dashboard' && (
          <>
            <div className="hero">
              <h2>Make your videos smaller.</h2>
              <p>Keep the moments. Save the storage.</p>
            </div>
            <div className="dropzone">
              <h3>Drop videos here</h3>
              <p>Select one video or batch of videos · MP4 · MOV · MKV · WebM</p>
              <button className="btn" onClick={() => setScreen('auto')}>
                Configure Compression
              </button>
            </div>
            <div className="card-grid">
              <div className="card">
                <h3>Smart Auto</h3>
                <p>Automatic quality optimization targeting VMAF 95+.</p>
              </div>
              <div className="card">
                <h3>Manual</h3>
                <p>Control codec (H.264 / HEVC / AV1), CRF, resolution, and hardware.</p>
              </div>
              <div className="card">
                <h3>Original Never Overwritten</h3>
                <p>Verified output + JSON manifest backup before finalizing.</p>
              </div>
            </div>
          </>
        )}

        {screen === 'auto' && (
          <div className="card">
            <h3>Smart Auto Profile</h3>
            <div className="card-grid" style={{ marginTop: 14 }}>
              {(['max_quality', 'balanced', 'max_savings'] as QualityProfile[]).map((p) => (
                <div
                  key={p}
                  className="card"
                  style={{
                    borderColor: profile === p ? 'var(--accent)' : 'var(--border)',
                    cursor: 'pointer',
                  }}
                  onClick={() => setProfile(p)}
                >
                  <h3>{p.replace('_', ' ')}</h3>
                  <p>
                    {p === 'max_quality' && 'Conservative compression (VMAF 97+)'}
                    {p === 'balanced' && 'Good quality with meaningful savings (VMAF 95+)'}
                    {p === 'max_savings' && 'More aggressive compression (prefers AV1)'}
                  </p>
                </div>
              ))}
            </div>
            <div className="toggle-row">
              <span>Original recording date</span>
              <input
                type="checkbox"
                checked={preservation.recordingDate}
                onChange={(e) => setPreservation({ ...preservation, recordingDate: e.target.checked })}
              />
            </div>
            <div className="toggle-row">
              <span>GPS metadata</span>
              <input
                type="checkbox"
                checked={preservation.gpsMetadata}
                onChange={(e) => setPreservation({ ...preservation, gpsMetadata: e.target.checked })}
              />
            </div>
            <div className="toggle-row">
              <span>HDR and colour information</span>
              <input
                type="checkbox"
                checked={preservation.hdrAndColor}
                onChange={(e) => setPreservation({ ...preservation, hdrAndColor: e.target.checked })}
              />
            </div>
          </div>
        )}

        {screen === 'manual' && (
          <div className="card">
            <h3>Manual Encoding Controls</h3>
            <div className="toggle-row">
              <span>Codec</span>
              <select value={codec} onChange={(e) => setCodec(e.target.value as CodecFamily)}>
                <option value="h264">H.264 / AVC</option>
                <option value="hevc">H.265 / HEVC (hvc1)</option>
                <option value="av1">AV1</option>
              </select>
            </div>
            <div className="toggle-row">
              <span>Quality (CRF: {crf})</span>
              <input
                type="range"
                min={14}
                max={38}
                value={crf}
                onChange={(e) => setCrf(Number(e.target.value))}
              />
            </div>
            <div className="toggle-row">
              <span>Hardware acceleration</span>
              <input
                type="checkbox"
                checked={hardware}
                onChange={(e) => setHardware(e.target.checked)}
              />
            </div>
          </div>
        )}

        {screen === 'metadata' && (
          <div className="card">
            <h3>Metadata Verification Report</h3>
            <table className="table">
              <thead>
                <tr>
                  <th>Field</th>
                  <th>Original</th>
                  <th>Output</th>
                  <th>Status</th>
                </tr>
              </thead>
              <tbody>
                {SAMPLE_CHECKS.map((c) => (
                  <tr key={c.field}>
                    <td>{c.field}</td>
                    <td>{c.expected ?? '—'}</td>
                    <td>{c.actual ?? '—'}</td>
                    <td className={`status-${c.status}`}>{c.status}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}

        {(['details', 'processing', 'comparison', 'history', 'settings'] as ScreenId[]).includes(screen) && (
          <div className="card">
            <h3 style={{ textTransform: 'capitalize' }}>{screen}</h3>
            <p>
              Connected to the shared Rust core via Tauri commands. Drop a video or run via{' '}
              <code>smartcompress</code> CLI to populate live metrics.
            </p>
          </div>
        )}
      </main>
    </div>
  );
}
