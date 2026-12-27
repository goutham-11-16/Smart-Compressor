# Quality Evaluation

SmartCompress supports perceptual quality evaluation comparing the original reference video against the compressed output.

## Profiles & Initial Targets

| Profile | Target VMAF | Notes |
| --- | --- | --- |
| Maximum Quality | 97+ | Conservative CRF/CQ, slower preset |
| Balanced | 95+ | Good visual fidelity with meaningful savings |
| Maximum Savings | User-adjustable | Prefers AV1 where supported |

## Fallback Metrics

When FFmpeg is built without `libvmaf`, `quality-engine` automatically falls back to `SSIM` and then `PSNR`, clearly reporting which metric was used.

To avoid expensive full-video analysis on every job, pass `quality_sample_seconds` to score a representative segment.
