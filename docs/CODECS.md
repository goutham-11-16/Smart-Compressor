# Codecs & Smart Auto Policy

| Codec | Default Use | Software Encoder | Hardware Backends |
| --- | --- | --- | --- |
| H.265 / HEVC | Default recommendation (`hvc1` tag) | `libx265` | NVENC, VAAPI, QSV, AMF, VideoToolbox, MediaCodec |
| AV1 | Maximum savings profile (where supported) | `libsvtav1`, `libaom-av1` | NVENC, VAAPI, QSV, AMF |
| H.264 / AVC | Broad compatibility fallback | `libx264` | NVENC, VAAPI, QSV, AMF, VideoToolbox, MediaCodec |

## Smart Auto Rules

- **Already efficient inputs** (HEVC/AV1 with low bitrate relative to resolution): emit a warning instead of forcing destructive re-encoding.
- **HDR / 10-bit inputs**: preserve `yuv420p10le`, `color_primaries`, `color_trc`, and `colorspace`.
- **Audio streams**: stream-copy compatible codecs (`aac`, `mp3`, `alac`, `ac3`, `eac3`) without unnecessary re-encoding.
