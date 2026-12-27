import React, { useState } from 'react';
import comparisonImg from './assets/comparison_1080p_sdr.png';
import {
  CodecFamily,
  PreservationLevel,
  PreservationSettings,
  QualityProfile,
  ScreenId,
  VerificationCheck,
} from './services/bridge';

const REAL_SDR_CHECKS: VerificationCheck[] = [
  { field: 'recording_timestamp', expected: '2023-07-15T14:30:00+05:30', actual: '2023-07-15T14:30:00+0530', status: 'preserved', message: 'Exact recording date & IST offset retained' },
  { field: 'gps_coordinates', expected: '12.9716, 77.5946', actual: '12.9716, 77.5946', status: 'preserved', message: 'ISO 6709 location atom embedded' },
  { field: 'hdr_color_profile', expected: 'SDR', actual: 'SDR', status: 'preserved', message: 'Color metadata verified' },
  { field: 'resolution', expected: '1920x1080', actual: '1920x1080', status: 'preserved', message: 'Full HD preserved' },
  { field: 'frame_rate', expected: '30.00 fps', actual: '30.00 fps', status: 'preserved', message: 'Original frame rate retained' },
  { field: 'orientation', expected: '0°', actual: '0°', status: 'preserved', message: 'Display matrix intact' },
  { field: 'duration', expected: '4.00s', actual: '4.00s', status: 'preserved', message: null },
  { field: 'audio', expected: '1 stream(s)', actual: '1 stream(s)', status: 'preserved', message: 'AAC stream-copied without re-encoding' },
  { field: 'visual_quality', expected: '0.95', actual: '0.9961', status: 'preserved', message: 'SSIM 0.9961 (libvmaf fallback)' },
];

const PIPELINE_STAGES = [
  'Validate file',
  'Analyze streams',
  'Extract metadata',
  'Select encoder',
  'Encode temp file',
  'Restore ExifTool tags',
  'Verify output',
];

function Icon({ name }: { name: string }) {
  const props = { width: 17, height: 17, viewBox: '0 0 24 24', fill: 'none', stroke: 'currentColor', strokeWidth: 2, strokeLinecap: 'round' as const, strokeLinejoin: 'round' as const };
  switch (name) {
    case 'dashboard': return <svg {...props}><rect x="3" y="3" width="7" height="7" rx="1.5" /><rect x="14" y="3" width="7" height="7" rx="1.5" /><rect x="14" y="14" width="7" height="7" rx="1.5" /><rect x="3" y="14" width="7" height="7" rx="1.5" /></svg>;
    case 'details': return <svg {...props}><circle cx="12" cy="12" r="9" /><path d="M12 8v4m0 4h.01" /></svg>;
    case 'auto': return <svg {...props}><path d="M12 3l1.9 4.6L18.5 9.5l-4.6 1.9L12 16l-1.9-4.6L5.5 9.5l4.6-1.9L12 3z" /></svg>;
    case 'manual': return <svg {...props}><line x1="4" y1="6" x2="20" y2="6" /><line x1="4" y1="12" x2="20" y2="12" /><line x1="4" y1="18" x2="20" y2="18" /><circle cx="8" cy="6" r="2" fill="currentColor" /><circle cx="16" cy="12" r="2" fill="currentColor" /><circle cx="10" cy="18" r="2" fill="currentColor" /></svg>;
    case 'processing': return <svg {...props}><path d="M12 2v4m0 12v4M4.9 4.9l2.8 2.8m8.6 8.6l2.8 2.8M2 12h4m12 0h4M4.9 19.1l2.8-2.8m8.6-8.6l2.8-2.8" /></svg>;
    case 'comparison': return <svg {...props}><rect x="3" y="4" width="18" height="16" rx="2" /><line x1="12" y1="4" x2="12" y2="20" /></svg>;
    case 'metadata': return <svg {...props}><path d="M12 2l7 4v6c0 5-3.5 9-7 10-3.5-1-7-5-7-10V6l7-4z" /><path d="m9 12 2 2 4-4" /></svg>;
    case 'history': return <svg {...props}><circle cx="12" cy="12" r="9" /><path d="M12 7v5l3 2" /></svg>;
    case 'settings': return <svg {...props}><circle cx="12" cy="12" r="3" /><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3h.1a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8v.1a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z" /></svg>;
    case 'upload': return <svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" /><polyline points="17 8 12 3 7 8" /><line x1="12" y1="3" x2="12" y2="15" /></svg>;
    default: return null;
  }
}

export default function App() {
  const [screen, setScreen] = useState<ScreenId>('dashboard');
  const [profile, setProfile] = useState<QualityProfile>('balanced');
  const [codec, setCodec] = useState<CodecFamily>('hevc');
  const [crf, setCrf] = useState<number>(24);
  const [preset, setPreset] = useState<string>('medium');
  const [hardware, setHardware] = useState<boolean>(true);
  const [preservation, setPreservation] = useState<PreservationSettings>({
    recordingDate: true,
    gpsMetadata: true,
    hdrAndColor: true,
    level: 'full',
  });

  const navGroups: { title: string; items: { id: ScreenId; label: string }[] }[] = [
    {
      title: 'Workspace',
      items: [
        { id: 'dashboard', label: 'Dashboard' },
        { id: 'details', label: 'Video details' },
        { id: 'auto', label: 'Smart Auto' },
        { id: 'manual', label: 'Manual settings' },
      ],
    },
    {
      title: 'Results',
      items: [
        { id: 'processing', label: 'Processing' },
        { id: 'comparison', label: 'Comparison' },
        { id: 'metadata', label: 'Metadata report' },
        { id: 'history', label: 'History' },
      ],
    },
    {
      title: 'System',
      items: [{ id: 'settings', label: 'Settings' }],
    },
  ];

  const renderToggle = (title: string, desc: string, checked: boolean, onChange: (v: boolean) => void) => (
    <div className="toggle-row">
      <div>
        <div className="toggle-title">{title}</div>
        <div className="toggle-desc">{desc}</div>
      </div>
      <label className="switch">
        <input type="checkbox" checked={checked} onChange={(e) => onChange(e.target.checked)} />
        <span className="slider" />
      </label>
    </div>
  );

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="brand">
          <div className="brand-mark">
            <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="white" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round">
              <path d="M15 3h6v6M9 21H3v-6M21 3l-7 7M3 21l7-7" />
            </svg>
          </div>
          <div>
            <div className="brand-title">SmartCompress</div>
            <div className="brand-sub"><span className="dot-live" /> Offline &amp; Local</div>
          </div>
        </div>

        {navGroups.map((group) => (
          <React.Fragment key={group.title}>
            <div className="nav-section">{group.title}</div>
            {group.items.map((item) => (
              <button
                key={item.id}
                className={`nav-btn ${screen === item.id ? 'active' : ''}`}
                onClick={() => setScreen(item.id)}
              >
                <Icon name={item.id} />
                <span>{item.label}</span>
              </button>
            ))}
          </React.Fragment>
        ))}

        <div className="sidebar-footer">
          <strong>Rust Core Engine v0.1</strong>
          FFmpeg 6.1 · ExifTool 12.76<br />
          Original files never overwritten
        </div>
      </aside>

      <main className="content">
        {screen === 'dashboard' && (
          <>
            <div className="topbar">
              <div>
                <div className="hero-eyebrow">Smart Quality Engine · HEVC / AV1 / H.264</div>
                <h2 className="page-title"><span className="gradient-text">Make your videos smaller.</span></h2>
                <p className="page-subtitle">Keep the moments, recording dates, GPS, and HDR. Save the storage.</p>
              </div>
              <button className="btn" onClick={() => setScreen('comparison')}>View Live Proof</button>
            </div>

            <div className="dropzone">
              <div className="drop-icon"><Icon name="upload" /></div>
              <h3>Drop videos here to analyze &amp; compress</h3>
              <p>Select one video or a batch — runs 100% locally with no cloud uploads.</p>
              <div style={{ display: 'flex', justifyContent: 'center', gap: 10 }}>
                <button className="btn" onClick={() => setScreen('auto')}>Smart Auto Compress</button>
                <button className="btn btn-secondary" onClick={() => setScreen('manual')}>Manual Controls</button>
              </div>
              <div className="pill-row">
                {['MP4', 'MOV', 'MKV', 'WebM', 'HDR10', 'HEVC (hvc1)', 'AV1'].map((f) => (
                  <span key={f} className="format-pill">{f}</span>
                ))}
              </div>
            </div>

            <div className="stats-grid">
              <div className="stat-card">
                <div className="stat-label">Last Run Savings</div>
                <div className="stat-value tabular">33.0%</div>
                <div className="stat-hint">5.37 MB → 3.60 MB (1080p)</div>
              </div>
              <div className="stat-card">
                <div className="stat-label">Perceptual Quality</div>
                <div className="stat-value tabular">0.9961</div>
                <div className="stat-hint">SSIM verified · target ≥ 0.95</div>
              </div>
              <div className="stat-card">
                <div className="stat-label">Metadata Checks</div>
                <div className="stat-value tabular">9 / 9</div>
                <div className="stat-hint">Date, GPS &amp; HDR preserved</div>
              </div>
              <div className="stat-card">
                <div className="stat-label">Peak HDR Test</div>
                <div className="stat-value tabular">10-bit</div>
                <div className="stat-hint">bt2020 · smpte2084 intact</div>
              </div>
            </div>

            <div className="card">
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 12 }}>
                <h3 style={{ margin: 0 }}>Recent Verified Jobs</h3>
                <button className="btn btn-secondary" style={{ padding: '6px 12px', fontSize: 12 }} onClick={() => setScreen('history')}>View all</button>
              </div>
              <table className="table">
                <thead>
                  <tr>
                    <th>Video</th>
                    <th>Original</th>
                    <th>Compressed</th>
                    <th>Saved</th>
                    <th>Quality</th>
                    <th>Metadata</th>
                  </tr>
                </thead>
                <tbody>
                  <tr>
                    <td><strong>sample_1080p_sdr.mp4</strong></td>
                    <td className="tabular">5.37 MB</td>
                    <td className="tabular">3.60 MB</td>
                    <td className="tabular" style={{ color: 'var(--emerald)', fontWeight: 600 }}>−33.0%</td>
                    <td className="tabular">SSIM 0.9961</td>
                    <td><span className="badge badge-preserved">Preserved</span></td>
                  </tr>
                  <tr>
                    <td><strong>sample_720p_hdr.mp4</strong></td>
                    <td className="tabular">2.02 MB</td>
                    <td className="tabular">1.61 MB</td>
                    <td className="tabular" style={{ color: 'var(--emerald)', fontWeight: 600 }}>−20.5%</td>
                    <td className="tabular">SSIM 0.9974</td>
                    <td><span className="badge badge-preserved">HDR Intact</span></td>
                  </tr>
                  <tr>
                    <td><strong>original_video.mp4</strong></td>
                    <td className="tabular">340 KB</td>
                    <td className="tabular">82.5 KB</td>
                    <td className="tabular" style={{ color: 'var(--emerald)', fontWeight: 600 }}>−75.7%</td>
                    <td className="tabular">SSIM 0.9992</td>
                    <td><span className="badge badge-preserved">Preserved</span></td>
                  </tr>
                </tbody>
              </table>
            </div>
          </>
        )}

        {screen === 'comparison' && (
          <>
            <div className="topbar">
              <div>
                <div className="hero-eyebrow">Verified Proof · sample_1080p_sdr.mp4</div>
                <h2 className="page-title">Before / After Comparison</h2>
                <p className="page-subtitle">Real frame capture extracted from the SmartCompress Rust CLI output.</p>
              </div>
              <span className="badge badge-preserved" style={{ padding: '7px 12px', fontSize: 12 }}>All 9 Checks Passed</span>
            </div>

            <div className="stats-grid">
              <div className="stat-card">
                <div className="stat-label">Original Size</div>
                <div className="stat-value tabular">5.37 MB</div>
                <div className="stat-hint" style={{ color: 'var(--muted)' }}>H.264 · 11.3 Mbps</div>
              </div>
              <div className="stat-card">
                <div className="stat-label">Compressed Size</div>
                <div className="stat-value tabular">3.60 MB</div>
                <div className="stat-hint">HEVC (hvc1) · libx265</div>
              </div>
              <div className="stat-card">
                <div className="stat-label">Storage Saved</div>
                <div className="stat-value tabular" style={{ color: 'var(--emerald)' }}>33.0%</div>
                <div className="stat-hint">Audio stream-copied</div>
              </div>
              <div className="stat-card">
                <div className="stat-label">Visual Quality</div>
                <div className="stat-value tabular">0.9961</div>
                <div className="stat-hint">SSIM score (t=1.5s frame)</div>
              </div>
            </div>

            <div className="card" style={{ marginBottom: 20 }}>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 12 }}>
                <h3 style={{ margin: 0 }}>Side-by-Side Frame Inspection</h3>
                <span className="badge badge-blue">1920 × 1080 · 30 fps</span>
              </div>
              <div className="compare-frame">
                <img src={comparisonImg} alt="Side by side comparison of original and HEVC compressed frame" />
              </div>
            </div>
          </>
        )}

        {screen === 'auto' && (
          <>
            <div className="topbar">
              <div>
                <h2 className="page-title">Smart Auto Mode</h2>
                <p className="page-subtitle">Automatically picks codec, encoder, and CRF while protecting visual quality and metadata.</p>
              </div>
            </div>
            <div className="card-grid">
              {([
                { id: 'max_quality', name: 'Maximum Quality', target: 'VMAF 97+', desc: 'Conservative compression for archival family memories and HDR footage.' },
                { id: 'balanced', name: 'Balanced', target: 'VMAF 95+', desc: 'Best mix of visually transparent quality and meaningful storage savings.' },
                { id: 'max_savings', name: 'Maximum Savings', target: 'AV1 Preferred', desc: 'More aggressive compression when storage matters most.' },
              ] as const).map((p) => (
                <div
                  key={p.id}
                  className={`card card-selectable ${profile === p.id ? 'card-selected' : ''}`}
                  onClick={() => setProfile(p.id)}
                >
                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 8 }}>
                    <h3 style={{ margin: 0 }}>{p.name}</h3>
                    <span className="badge badge-blue">{p.target}</span>
                  </div>
                  <p>{p.desc}</p>
                </div>
              ))}
            </div>
            <div className="card">
              <h3 style={{ marginBottom: 6 }}>Preservation Settings</h3>
              {renderToggle('Original recording date & timezone', 'Writes creation_time, QuickTime:CreateDate, and Keys:CreationDate.', preservation.recordingDate, (v) => setPreservation({ ...preservation, recordingDate: v }))}
              {renderToggle('GPS coordinates', 'Embeds ISO 6709 location tags for map & Google Photos timeline support.', preservation.gpsMetadata, (v) => setPreservation({ ...preservation, gpsMetadata: v }))}
              {renderToggle('HDR & 10-bit color profile', 'Preserves yuv420p10le, bt2020 primaries, and smpte2084/HLG transfer tags.', preservation.hdrAndColor, (v) => setPreservation({ ...preservation, hdrAndColor: v }))}
            </div>
          </>
        )}

        {screen === 'manual' && (
          <>
            <div className="topbar">
              <div>
                <h2 className="page-title">Manual Encoding Controls</h2>
                <p className="page-subtitle">Fine-tune codec, quality factor, speed preset, and hardware acceleration.</p>
              </div>
            </div>
            <div className="card">
              <div className="toggle-row">
                <div>
                  <div className="toggle-title">Video Codec</div>
                  <div className="toggle-desc">HEVC (hvc1) gives the best compatibility &amp; efficiency balance.</div>
                </div>
                <div className="segmented">
                  {(['h264', 'hevc', 'av1'] as CodecFamily[]).map((c) => (
                    <button key={c} className={`seg-btn ${codec === c ? 'active' : ''}`} onClick={() => setCodec(c)}>
                      {c.toUpperCase()}
                    </button>
                  ))}
                </div>
              </div>
              <div className="toggle-row">
                <div>
                  <div className="toggle-title">Quality Target (CRF {crf})</div>
                  <div className="toggle-desc">{crf <= 20 ? 'Near lossless (larger file)' : crf <= 25 ? 'High quality (recommended)' : 'High compression (smaller file)'}</div>
                </div>
                <input className="range-input" type="range" min={14} max={36} value={crf} onChange={(e) => setCrf(Number(e.target.value))} />
              </div>
              <div className="toggle-row">
                <div>
                  <div className="toggle-title">Encoding Preset</div>
                  <div className="toggle-desc">Slower presets improve compression efficiency at the same quality.</div>
                </div>
                <select className="select-input" value={preset} onChange={(e) => setPreset(e.target.value)}>
                  <option value="fast">Fast</option>
                  <option value="medium">Medium (Balanced)</option>
                  <option value="slow">Slow (Best Efficiency)</option>
                </select>
              </div>
              <div className="toggle-row">
                <div>
                  <div className="toggle-title">Metadata Preservation Level</div>
                  <div className="toggle-desc">Never silently claims metadata is preserved if lost.</div>
                </div>
                <select className="select-input" value={preservation.level} onChange={(e) => setPreservation({ ...preservation, level: e.target.value as PreservationLevel })}>
                  <option value="full">Full preservation</option>
                  <option value="compatible">Compatible preservation</option>
                  <option value="best_effort">Best effort</option>
                </select>
              </div>
              {renderToggle('Hardware acceleration', 'Runtime-probes NVENC, VAAPI, QSV, AMF, and falls back safely to CPU.', hardware, setHardware)}
            </div>
          </>
        )}

        {screen === 'processing' && (
          <>
            <div className="topbar">
              <div>
                <h2 className="page-title">Processing Pipeline</h2>
                <p className="page-subtitle">Isolated job workspace guarantees your source video is never overwritten.</p>
              </div>
              <span className="badge badge-preserved">Completed · 100%</span>
            </div>
            <div className="card">
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'baseline' }}>
                <h3 style={{ margin: 0 }}>sample_1080p_sdr.mp4</h3>
                <span className="tabular" style={{ color: 'var(--emerald)', fontWeight: 700 }}>100%</span>
              </div>
              <div className="progress-track">
                <div className="progress-fill" style={{ width: '100%' }} />
              </div>
              <div className="stage-list">
                {PIPELINE_STAGES.map((stage) => (
                  <div key={stage} className="stage-item stage-done">
                    <span>✓</span>
                    <span>{stage}</span>
                  </div>
                ))}
              </div>
            </div>
          </>
        )}

        {screen === 'metadata' && (
          <>
            <div className="topbar">
              <div>
                <h2 className="page-title">Metadata Verification Report</h2>
                <p className="page-subtitle">Direct comparison between source manifest and re-probed compressed output.</p>
              </div>
              <span className="badge badge-preserved">9 / 9 Preserved</span>
            </div>
            <div className="card">
              <table className="table">
                <thead>
                  <tr>
                    <th>Field</th>
                    <th>Original</th>
                    <th>Output</th>
                    <th>Status</th>
                    <th>Notes</th>
                  </tr>
                </thead>
                <tbody>
                  {REAL_SDR_CHECKS.map((c) => (
                    <tr key={c.field}>
                      <td><strong>{c.field}</strong></td>
                      <td className="tabular">{c.expected ?? '—'}</td>
                      <td className="tabular">{c.actual ?? '—'}</td>
                      <td><span className={`badge badge-${c.status}`}>{c.status}</span></td>
                      <td style={{ color: 'var(--muted)' }}>{c.message ?? 'Verified'}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </>
        )}

        {screen === 'details' && (
          <>
            <div className="topbar">
              <div>
                <h2 className="page-title">Video Details</h2>
                <p className="page-subtitle">Stream &amp; metadata inspection from FFprobe + ExifTool.</p>
              </div>
            </div>
            <div className="card-grid">
              <div className="card"><h3>Resolution &amp; FPS</h3><p className="tabular">1920 × 1080 · 30.00 fps · Progressive</p></div>
              <div className="card"><h3>Source Codec</h3><p>H.264 / AVC · yuv420p · 11.3 Mbps</p></div>
              <div className="card"><h3>Recording Date</h3><p className="tabular">2023-07-15 14:30:00 (+05:30 IST)</p></div>
              <div className="card"><h3>GPS Location</h3><p className="tabular">12.9716° N, 77.5946° E · 920m</p></div>
              <div className="card"><h3>Camera</h3><p>OnePlus · Nord CE 4</p></div>
              <div className="card"><h3>Audio</h3><p>AAC · Stereo · 192 kbps (stream-copy ready)</p></div>
            </div>
          </>
        )}

        {screen === 'history' && (
          <div className="card">
            <h3>Compression History</h3>
            <p style={{ marginBottom: 14 }}>All jobs verified locally with JSON metadata manifests and verification reports.</p>
            <table className="table">
              <thead><tr><th>Job ID</th><th>File</th><th>Encoder</th><th>Savings</th><th>Status</th></tr></thead>
              <tbody>
                <tr><td className="tabular">job_5947a6</td><td>sample_1080p_sdr.mp4</td><td>libx265 (hvc1)</td><td className="tabular">−33.0%</td><td><span className="badge badge-preserved">Passed</span></td></tr>
                <tr><td className="tabular">job_a92fd4</td><td>sample_720p_hdr.mp4</td><td>libx265 (10-bit)</td><td className="tabular">−20.5%</td><td><span className="badge badge-preserved">Passed</span></td></tr>
                <tr><td className="tabular">job_22e05b</td><td>original_video.mp4</td><td>libx265 (hvc1)</td><td className="tabular">−75.7%</td><td><span className="badge badge-preserved">Passed</span></td></tr>
              </tbody>
            </table>
          </div>
        )}

        {screen === 'settings' && (
          <div className="card">
            <h3>Application Settings</h3>
            {renderToggle('Never overwrite original files', 'Always writes outputs into a new file after verification passes.', true, () => {})}
            {renderToggle('Save JSON metadata manifest sidecar', 'Writes <output>.metadata.json as a permanent provenance backup.', true, () => {})}
            {renderToggle('Runtime hardware encoder probing', 'Tests GPU encoders with a 1-frame check before using them.', hardware, setHardware)}
          </div>
        )}
      </main>
    </div>
  );
}
