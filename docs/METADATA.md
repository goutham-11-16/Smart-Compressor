# Metadata Preservation Engine

SmartCompress separates extraction, backup manifest creation, container restoration, and verification:

1. **Extract**: Reads container/stream tags via `ffprobe` and optionally enriches via `exiftool`.
2. **Manifest**: Persists `<output>.metadata.json` containing original values, provenance (`sources`), and timezone offsets.
3. **Restore**: Embeds supported fields directly into the output container via FFmpeg `-metadata` and ExifTool (`QuickTime:CreateDate`, `Keys:CreationDate`, `Keys:GPSCoordinates`, `Keys:Make`, `Keys:Model`).
4. **Verify**: Re-probes the output file and explicitly marks each field as `preserved`, `modified`, `missing`, `warning`, or `failed`.

## Preservation Levels

- **Full**: Keep all supported metadata including recording time, timezone, GPS, and camera info.
- **Compatible**: Keep fields supported by the target container and commonly read by photo libraries.
- **Best Effort**: Restore available metadata and explicitly report any fields that could not be preserved.

## Google Photos Compatibility

Timeline placement depends on embedded container timestamps (`creation_time`, `com.apple.quicktime.creationdate`, `QuickTime:CreateDate`) and GPS tags — not just filesystem timestamps or JSON sidecars. Run real upload tests before claiming guaranteed compatibility for a specific device/format.
