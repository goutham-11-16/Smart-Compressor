# Google Photos Compatibility Verification Suite

Metadata preservation inside an MP4/MOV file does **not** automatically guarantee identical Google Photos timeline placement across all recording devices. Use this checklist with real uploads before claiming compatibility.

## Test Matrix

| Device / Source | Container | Codec | HDR | Timezone | Date Match | Time Match | GPS Match | Timeline Position | Notes |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| OnePlus Nord CE 4 (camera) | MP4 | H.264 / HEVC | SDR / HDR | IST (+05:30) | [ ] | [ ] | [ ] | [ ] | |
| Android Pixel / Samsung | MP4 | HEVC | HDR10 | Local | [ ] | [ ] | [ ] | [ ] | |
| iPhone MOV | MOV | HEVC | Dolby/HLG | Local | [ ] | [ ] | [ ] | [ ] | |
| Google Takeout download | MP4 + JSON | H.264 / HEVC | SDR | UTC / Local | [ ] | [ ] | [ ] | [ ] | Compare with Takeout sidecar |

## Verification Procedure

1. Record original date, time, timezone offset, and GPS coordinates from the source clip.
2. Compress with SmartCompress (`--preservation-level full --include-gps`).
3. Confirm `verification_report.json` reports `recording_timestamp` and `gps_coordinates` as `preserved`.
4. Upload the compressed video to Google Photos (test album).
5. Verify in Google Photos Web & Mobile:
   - Appears under the **original recording date** (not upload date).
   - **Time and timezone** match the original recording.
   - **Location pin** appears at the original coordinates.
   - **Chronological position** matches the original clip in the timeline.
