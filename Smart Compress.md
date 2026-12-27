**SmartCompress — Complete Product Architecture & Development Roadmap**  
(Product architecture) (Cross-platform) (Offline-first)  
**SmartCompress** will be a cross-platform video optimization application that reduces video file sizes while preserving visual quality and original recording metadata.  
We're going to build one product with three native applications, sharing the same compression and metadata-processing technology.  
**SmartCompress**  
*Compress smarter. Preserve every moment.*  
Android · Windows · Linux  
**1. Product vision**  
The main problem we're solving:  
A user has a 1 GB video recorded several years ago. They want to reduce its size without losing the memory's original identity.  
SmartCompress should:  
1. Reduce video file size.  
2. Retain visually excellent quality.  
3. Preserve original recording date and time.  
4. Preserve GPS coordinates and supported camera metadata.  
5. Maintain resolution, frame rate and HDR where possible.  
6. Provide automatic and manual compression.  
7. Work completely offline.  
8. Return a ready-to-use video file.  
**Core product principles**  
  
|  |  |  
| - | - |  
| **Principle** |  **Implementation** |  
| Privacy |  No mandatory cloud processing |  
| Quality |  Quality-aware encoding |  
| Metadata |  Metadata preservation and verification |  
| Compatibility |  Android, Windows, Linux |  
| Performance |  Hardware acceleration where available |  
| Reliability |  Original files never overwritten |  
| Transparency |  Show compression and quality results |  
  
   
One important distinction: metadata preservation is not identical to Google Photos timeline preservation. We'll build for both, then validate actual Google Photos uploads before claiming guaranteed compatibility.  
  
---  
**2. Overall system architecture**  
My recommendation is a shared Rust processing engine with platform-specific applications.  
**SmartCompress**  
Cross-platform application ecosystem  
**Android**  
Kotlin / Compose  
**Windows**  
Tauri  
**Linux**  
Tauri  
**Shared Rust Core**  
(The heart of SmartCompress)  
Media analyzer  
Smart encoder  
Metadata engine  
Quality evaluator  
Integrity verifier  
Job manager  
**Media processing layer**  
(FFmpeg) (FFprobe) (MediaCodec) (ExifTool) (VMAF)  
**Optimized video output**  
Verified video + original supported metadata  
**Why this architecture?**  
We shouldn't write three separate compression systems.  
Instead:  
- Android gets a native Kotlin application.  
- Windows gets a Tauri desktop application.  
- Linux gets a Tauri desktop application.  
- All three use the same Rust core and compression policies.  
This means a metadata fix in the shared engine benefits all three platforms.  
**3. Technology stack**  
Here is the stack I'd choose.  
  
|  |  |  |  
| - | - | - |  
| **Layer** |  **Technology** |  **Responsibility** |  
| Shared core |  Rust |  Main processing logic |  
| Desktop UI |  React + TypeScript |  Desktop interface |  
| Desktop framework |  Tauri 2 |  Windows and Linux |  
| Android UI |  Kotlin + Jetpack Compose |  Native Android |  
| Video processing |  FFmpeg |  Encoding and decoding |  
| Media inspection |  FFprobe |  Video/audio stream analysis |  
| Metadata |  ExifTool + Rust metadata layer |  Reading and restoring metadata |  
| Quality evaluation |  VMAF |  Perceptual quality comparison |  
| Android acceleration |  MediaCodec |  Hardware encoding/decoding |  
| Desktop acceleration |  FFmpeg hardware backends |  GPU-assisted encoding |  
| Configuration |  JSON/TOML |  Profiles and settings |  
| Testing |  Rust tests + platform tests |  Reliability |  
  
   
**A technical decision:** FFmpeg will be our primary media engine. ExifTool will be used where its metadata coverage is useful, but we shouldn't require a full external ExifTool installation on every platform. We'll package appropriate dependencies and use a native metadata layer for common operations.  
For Android, we'll integrate native media access through Android's Storage Access Framework and MediaCodec where appropriate.  
  
---  
**4. The most important part: Smart compression engine**  
We should not simply convert every video to H.265.  
Different videos need different encoding strategies.  
**Supported codecs**  
**H.265 / HEVC**  
(Default recommendation)  
Good compatibility and compression efficiency. Particularly suitable for the initial product.  
  
---  
**AV1**  
(Advanced compression)  
Excellent compression efficiency, with potentially higher encoding costs.  
  
---  
**H.264 / AVC**  
For compatibility with older devices and applications.  
**Automatic mode**  
The engine analyzes:  
- Resolution.  
- Original bitrate.  
- Frame rate.  
- Video duration.  
- Motion complexity.  
- Noise and grain.  
- HDR and bit depth.  
- Existing codec.  
- Audio codec.  
- Hardware encoder availability.  
Then it selects a compression strategy.  
For example:  
  
|  |  |  
| - | - |  
| **Input** |  **Proposed strategy** |  
| 4K HEVC video |  Test whether further compression is worthwhile |  
| 4K H.264 video |  Consider HEVC conversion |  
| 1080p H.264 |  HEVC or AV1 |  
| HDR video |  Preserve HDR and compatible colour information |  
| Low-motion video |  More efficient compression settings |  
| High-motion video |  Higher bitrate or less aggressive compression |  
  
   
The software must also recognize when a video is already efficiently encoded and avoid unnecessary quality loss.  
**Manual mode**  
Users should be able to control:  
- Codec: H.264 / H.265 / AV1.  
- Quality level.  
- Encoding speed.  
- Resolution.  
- Frame rate.  
- Audio quality.  
- Hardware acceleration.  
- Metadata preservation.  
We should support both CRF/CQ quality-based encoding and optional target-bitrate encoding.  
**My recommendation:** Automatic mode should optimize for perceptual quality first, file size second.  
  
---  
**5. Metadata preservation engine**  
This is the defining feature of SmartCompress.  
A video can have several different timestamps. We need to distinguish them rather than blindly copy one field.  
**Metadata we should preserve**  
  
|  |  |  
| - | - |  
| **Field** |  **Priority** |  
| Original recording date |  Critical |  
| Original recording time |  Critical |  
| Timezone / UTC offset |  Critical when available |  
| GPS coordinates |  High |  
| Camera manufacturer |  High |  
| Camera model |  High |  
| Video orientation |  Critical |  
| Frame rate |  Critical |  
| Resolution |  Critical |  
| HDR / colour profile |  Critical |  
| Audio metadata |  High |  
| Original filename |  High |  
  
   
**Our metadata workflow**  
**Original video**  
moment.mp4  
**Extract metadata**  
FFprobe + ExifTool + container-specific readers  
**Create metadata manifest**  
Save original values, provenance and timestamps in a JSON record.  
**Encode video**  
FFmpeg / hardware encoder  
**Restore metadata**  
Write appropriate fields into the output container.  
**Compare original and output**  
(Verification required)  
We should preserve timestamps in the appropriate container fields, such as QuickTime creation timestamps, rather than relying only on filesystem creation dates.  
For Google Photos compatibility, we need particular attention to:  
- `creation_time`  
- `com.apple.quicktime.creationdate`  
- GPS location metadata  
- Track and media creation timestamps  
- Original timezone information, when available  
The JSON manifest is our backup record. It does not automatically make Google Photos read the metadata: the relevant values must be embedded in the actual video.  
**Metadata preservation levels**  
I'd expose three levels internally:  
1. **Full preservation:** Keep all supported metadata, including recording time and GPS.  
2. **Compatible preservation:** Keep fields that the output format and target platform support.  
3. **Best effort:** Restore available metadata and report fields that cannot be preserved.  
The application should never silently claim that metadata is preserved when it has actually been lost.  
**Google Photos verification mode**  
This deserves its own test suite.  
We should test real uploads and verify:  
- Does the video appear under its original date?  
- Does the time match?  
- Does the location appear?  
- Does the video appear in the correct chronological position?  
We should not promise perfect Google Photos compatibility until these tests pass across different recording devices and formats.  
  
---  
**6. User interface design**  
I suggest a clean, modern interface inspired by professional media applications.  
**Main dashboard**  
**SmartCompress**  
(Offline)  
**Make your videos smaller.**  
Keep the moments. Save the storage.  
**Drop videos here**  
Select one video or batch of videos  
MP4 · MOV · MKV · WebM  
**Compression mode**  
**Smart Auto**  
Automatic quality optimization  
**Manual**  
Advanced controls  
**Preservation settings**  
Original recording date (On)  
GPS metadata (On)  
HDR and colour information (On)  
  
---  
ESTIMATED SAVINGS  
**Calculated after analysis**  
Conceptual interface – final UI will be implemented natively on each platform.  
**Main screens**  
  
|  |  |  
| - | - |  
| **Screen** |  **Function** |  
| Dashboard |  Upload and recent jobs |  
| Video details |  Original metadata and properties |  
| Smart Auto |  Automatic compression |  
| Manual settings |  Advanced encoding controls |  
| Processing |  Progress, speed and estimated time |  
| Comparison |  Before/after quality and file size |  
| Metadata report |  Preserved, modified and missing fields |  
| History |  Previous compression jobs |  
| Settings |  Performance, storage and defaults |  
  
   
**One important UI feature**  
The comparison screen should show:  
- Original video size.  
- Compressed video size.  
- Percentage saved.  
- Original and output resolution.  
- Encoding time.  
- Quality score, where available.  
- Metadata verification status.  
A smaller file is not automatically a better result. SmartCompress should tell the user whether the quality trade-off was worthwhile.  
  
---  
**7. Complete repository structure**  
I'd use a monorepo so that all three applications and the shared engine remain synchronized.  
Proposed repository:  
`SmartCompress`  
```  
SmartCompress/  
 │  
 ├── apps/  
 │   │  
 │   ├── android/  
 │   │   ├── app/  
 │   │   ├── core-bridge/  
 │   │   ├── media/  
 │   │   ├── storage/  
 │   │   └── ui/  
 │   │  
 │   └── desktop/  
 │       ├── src/  
 │       │   ├── components/  
 │       │   ├── pages/  
 │       │   ├── hooks/  
 │       │   ├── services/  
 │       │   ├── store/  
 │       │   └── styles/  
 │       │  
 │       └── src-tauri/  
 │           ├── src/  
 │           ├── capabilities/  
 │           └── binaries/  
 │  
 ├── crates/  
 │   │  
 │   ├── smartcompress-core/  
 │   ├── media-analyzer/  
 │   ├── compression-engine/  
 │   ├── metadata-engine/  
 │   ├── quality-engine/  
 │   ├── job-manager/  
 │   ├── hardware-detection/  
 │   └── verification-engine/  
 │  
 ├── shared/  
 │   ├── schemas/  
 │   ├── compression-profiles/  
 │   └── metadata-specs/  
 │  
 ├── native/  
 │   ├── android/  
 │   ├── windows/  
 │   └── linux/  
 │  
 ├── tests/  
 │   ├── sample-videos/  
 │   ├── metadata-tests/  
 │   ├── quality-tests/  
 │   ├── compatibility-tests/  
 │   └── google-photos-tests/  
 │  
 ├── scripts/  
 │   ├── build-android.sh  
 │   ├── build-linux.sh  
 │   ├── build-windows.ps1  
 │   └── package-media.sh  
 │  
 ├── docs/  
 │   ├── ARCHITECTURE.md  
 │   ├── CODECS.md  
 │   ├── METADATA.md  
 │   ├── QUALITY.md  
 │   └── CONTRIBUTING.md  
 │  
 ├── Cargo.toml  
 ├── README.md  
 ├── LICENSE  
 └── .gitignore  
   
```  
**Responsibilities of each Rust crate**  
  
|  |  |  
| - | - |  
| **Crate** |  **Responsibility** |  
| `smartcompress-core` |  Coordinates the entire process |  
| `media-analyzer` |  Inspects input files |  
| `compression-engine` |  Selects and runs encoders |  
| `metadata-engine` |  Extracts and restores metadata |  
| `quality-engine` |  Evaluates visual quality |  
| `job-manager` |  Handles queues and cancellation |  
| `hardware-detection` |  Detects available acceleration |  
| `verification-engine` |  Validates output and metadata |  
  
   
**How applications communicate with the core**  
- Desktop: Tauri commands call the Rust processing library directly.  
- Android: Kotlin communicates through a JNI bridge or UniFFI-generated Rust bindings.  
- Shared models: Rust defines common job and metadata structures, with platform-specific interfaces.  
We should define stable APIs for operations like:  
```  
analyze_video()  
 extract_metadata()  
 create_manifest()  
 estimate_compression()  
 start_compression()  
 cancel_compression()  
 restore_metadata()  
 verify_output()  
   
```  
The same operations should behave consistently on every platform.  
  
---  
**8. Compression pipeline — actual execution logic**  
This is how the application should process each video internally.  
```  
flowchart TD  
     A[Select video] --> B[Validate file]  
     B --> C[Analyze video and audio]  
     C --> D[Extract metadata]  
     D --> E[Create metadata manifest]  
     E --> F[Detect available encoders]  
     F --> G[Choose compression strategy]  
     G --> H[Encode temporary video]  
     H --> I[Restore supported metadata]  
     I --> J[Verify output]  
     J --> K{Quality and metadata acceptable?}  
     K -->|Yes| L[Return optimized file]  
     K -->|No| M[Try adjusted encoding]  
     M --> H  
   
```  
**Detailed processing stages**  
**Stage A — Input validation**  
- Check the file format.  
- Check file integrity.  
- Identify corrupted or unsupported streams.  
- Check available disk space.  
- Never modify the source.  
**Stage B — Video analysis**  
Extract information such as:  
```  
Resolution: 3840 × 2160  
 Frame rate: 60 FPS  
 Codec: H.264  
 Bitrate: 50 Mbps  
 Duration: 20 seconds  
 HDR: Yes  
 Audio: AAC  
   
```  
These are illustrative values.  
**Stage C — Metadata extraction**  
Save the original metadata in a separate manifest, including its source and confidence.  
**Stage D — Compression selection**  
The automatic engine selects a suitable codec, encoder, quality target and encoding speed.  
**Stage E — Encoding**  
Encode to a temporary file. Preserve audio without unnecessary transcoding when the container and codec allow it.  
**Stage F — Metadata restoration**  
Write the supported original metadata to the correct output fields.  
**Stage G — Verification**  
Compare:  
- Duration.  
- Resolution.  
- Frame rate.  
- Orientation.  
- Colour information.  
- Audio.  
- Recording timestamp.  
- GPS coordinates.  
- File integrity.  
**Stage H — Output**  
Only move the file into the final output folder after successful verification.  
If the output fails, keep the original untouched and report the problem.  
  
---  
**9. Automatic compression algorithm**  
We need an intelligent decision-making system, not just an FFmpeg command.  
I'd introduce a feature called **Smart Quality Engine**.  
**Quality profiles**  
  
|  |  |  
| - | - |  
| **Profile** |  **Behaviour** |  
| Maximum Quality |  Conservative compression |  
| Balanced |  Good quality with meaningful savings |  
| Maximum Savings |  More aggressive compression |  
| Custom |  User-controlled parameters |  
  
   
**Quality evaluation**  
We can use VMAF for comparing the original and compressed videos.  
Initial engineering targets:  
  
|  |  |  
| - | - |  
| **Profile** |  **Initial quality target** |  
| Maximum Quality |  VMAF 97+ |  
| Balanced |  VMAF 95+ |  
| Maximum Savings |  User-adjustable |  
  
   
These are initial targets, not guarantees. VMAF is a useful perceptual metric, but it doesn't fully capture HDR, grain, colour or every visual artifact.  
For example:  
- If the output is too visually different, reduce compression.  
- If the output is visually similar and considerably smaller, accept it.  
- If the original is already efficiently compressed, warn the user rather than forcing another conversion.  
**Important optimization**  
Don't run a full expensive quality comparison on every frame for every video by default.  
Instead:  
1. Analyze representative scenes.  
2. Test candidate encoder settings.  
3. Compare quality and size.  
4. Select the best candidate.  
5. Encode the complete video.  
A full quality analysis can be an optional advanced feature.  
  
---  
**10. Android-specific architecture**  
Android needs special attention because it has different hardware and storage restrictions.  
**Android target**  
   
 Native Kotlin + Jetpack Compose.  
Android APK / AAB distribution  
We should test on modern Snapdragon devices as well as lower-powered Android devices.  
Android architecture:  
```  
Android Application  
        |  
        v  
 Jetpack Compose UI  
        |  
        v  
 ViewModel / Repository  
        |  
        v  
 Media Selection API  
        |  
        v  
 Kotlin Native Bridge  
        |  
        v  
 Rust Compression Core  
        |  
        v  
 MediaCodec / FFmpeg  
        |  
        v  
 Storage Access Framework  
   
```  
**Android features**  
- Select videos from the gallery.  
- Select multiple files.  
- Process videos in the background.  
- Show compression progress.  
- Pause and resume where supported.  
- Cancel jobs.  
- Save to user-selected folders.  
- Share optimized files.  
- Preserve original media without modifying it.  
Use Android WorkManager for persistent scheduled or long-running work where appropriate, with foreground execution and notification support for user-initiated processing.  
**Important:** Don't assume every Android device supports the same hardware encoder or AV1 profile. Runtime capability detection is essential.  
  
---  
**11. Windows and Linux architecture**  
Both desktop applications will share a React interface and Rust backend through Tauri.  
**Linux**  
Package formats:  
- `.deb`  
- AppImage  
- Snap (optional)  
**Windows**  
Package formats:  
- `.exe` installer  
- `.msi`  
**Desktop-specific features**  
- Drag-and-drop video files.  
- Folder selection.  
- Batch processing.  
- Queue management.  
- Hardware acceleration.  
- Custom output directory.  
- System notifications.  
- Persistent processing history.  
For Linux, we should support Intel and AMD hardware acceleration where available, with CPU fallback.  
For Windows, support available Direct3D-based hardware acceleration paths and compatible encoder backends.  
  
---  
**12. Security, privacy and reliability**  
Since videos can contain private memories, this needs to be designed from the beginning.  
  
|  |  |  
| - | - |  
| **Concern** |  **Solution** |  
| Private videos |  Local processing |  
| Temporary files |  Dedicated temporary directory |  
| Crashes |  Job recovery and cleanup |  
| Original file loss |  Never overwrite source |  
| Disk exhaustion |  Check space before encoding |  
| Corrupt output |  Verify before finalizing |  
| Malicious input |  Validate files and sandbox media processing where possible |  
| GPS privacy |  Let users inspect and control location preservation |  
| Metadata loss |  Detailed verification report |  
  
   
**File handling strategy**  
Use this structure:  
```  
SmartCompress/  
     jobs/  
         job_001/  
             input.mp4  
             metadata.json  
             output_temp.mp4  
             verification.json  
   
     completed/  
         optimized_video.mp4  
   
     logs/  
         application.log  
   
```  
The input file should normally remain in its original location; the example represents the job's working references and temporary artifacts.  
Temporary files should be cleaned up safely after completion or cancellation.  
Also, FFmpeg builds and codecs have licensing implications. We need to decide whether to ship LGPL-compatible builds, enable any GPL components, and review patent/licensing considerations for HEVC and other codecs before distribution. AV1 is generally more straightforward from a patent-licensing perspective, but its implementation dependencies still need review.  
  
---  
**13. Development roadmap**  
I recommend eight development phases.  
**SmartCompress development plan**  
Suggested sequence · All three platforms in scope  
1. **Phase 1 — Shared core foundation**  
2. (First priority)  
  - Initialize Rust workspace.  
  - Integrate FFmpeg and FFprobe.  
  - Build video analyzer.  
  - Extract original metadata.  
  - Create metadata manifest.  
  - Build initial compression pipeline.  
3. Deliverable: Working command-line prototype.  
4. **Phase 2 — Metadata preservation**  
  - Restore original recording timestamp.  
  - Preserve GPS and camera information where supported.  
  - Preserve HDR and colour properties.  
  - Build metadata verification.  
  - Test MP4, MOV and MKV.  
5. Deliverable: Metadata-aware compression engine.  
6. **Phase 3 — Smart compression**  
  - H.264, H.265 and AV1.  
  - Automatic codec selection.  
  - Quality profiles.  
  - Compression estimates.  
  - VMAF evaluation.  
  - Hardware encoder detection.  
7. Deliverable: Smart compression engine.  
8. **Phase 4 — Shared desktop application**  
  - React interface.  
  - Tauri integration.  
  - Video upload and drag-and-drop.  
  - Manual and automatic modes.  
  - Progress and history.  
  - Before/after comparison.  
9. Deliverable: Desktop application for Windows and Linux.  
10. **Phase 5 — Android application**  
  - Kotlin + Jetpack Compose.  
  - Rust native bridge.  
  - MediaCodec integration.  
  - Gallery picker.  
  - Background processing.  
  - Export and sharing.  
11. Deliverable: Android APK.  
12. **Phase 6 — Google Photos compatibility**  
  - Test real Google Photos downloads.  
  - Test Takeout JSON sidecars.  
  - Upload compressed videos.  
  - Verify timeline placement.  
  - Test timezones and GPS.  
13. Deliverable: Google Photos compatibility report.  
14. **Phase 7 — Performance and reliability**  
  - Large-file testing.  
  - Memory optimization.  
  - Battery and thermal management.  
  - Crash recovery.  
  - Batch compression.  
  - Cross-platform regression testing.  
15. Deliverable: Release candidate.  
16. **Phase 8 — Release**  
  - Signed Android APK/AAB.  
  - Windows EXE/MSI.  
  - Linux DEB/AppImage.  
  - Documentation.  
  - GitHub releases.  
  - Open-source contribution guidelines.  
17. Deliverable: SmartCompress v1.0.  
**Suggested planning estimate:** Around 10–16 weeks for a focused MVP and initial cross-platform release, assuming active development and a controlled feature scope. Advanced codec optimization and broad compatibility will need further iterations.  
  
---  
**14. Version 1.0 — What we will actually release**  
We should avoid trying to implement every advanced feature in the first release.  
Here's the initial release scope:  
  
|  |  |  
| - | - |  
| **Feature** |  **v1.0** |  
| Single video compression |  (Yes) |  
| Multiple video compression |  (Yes) |  
| H.264 |  (Yes) |  
| H.265 |  (Yes) |  
| AV1 |  (Yes, where supported) |  
| Automatic compression |  (Yes) |  
| Manual compression |  (Yes) |  
| Date/time preservation |  (Yes) |  
| GPS preservation |  (Yes, where supported) |  
| Metadata verification |  (Yes) |  
| Batch processing |  (Yes) |  
| Google Photos testing |  (Yes) |  
| Cloud processing |  (Not required) |  
  
   
**Initial release acceptance criteria**  
Before publishing v1.0, I want these tests to pass:  
- A compressed video plays correctly.  
- The original recording date is retained in the output metadata.  
- GPS and supported metadata are preserved.  
- HDR videos don't silently become SDR.  
- Frame rate and orientation are correct.  
- Original files are untouched.  
- Failed jobs don't produce misleading success messages.  
- Google Photos timeline placement is tested and documented.  
  
---  
**15. How we should organize development**  
I recommend using your Ubuntu laptop as the primary development environment.  
- Build the shared Rust engine on Ubuntu.  
- Develop Android using Android Studio and Kotlin.  
- Develop Windows and Linux using Tauri.  
- Test Android builds on your OnePlus Nord CE 4.  
- Use automated Windows builds in GitHub Actions.  
- Run cross-platform tests against the same sample-video collection.  
This lets us develop all three applications together without requiring three independent teams or codebases.  
**16. Final architectural decisions**  
**SmartCompress v1.0 specification**  
Product **SmartCompress**  
  
---  
Architecture **Shared Rust Core**  
Android **Kotlin / Compose**  
Windows **Tauri / React**  
Linux **Tauri / React**  
Processing **FFmpeg**  
Metadata **ExifTool + Rust**  
Modes **Automatic + Manual**  
Privacy **Local-first / Offline**  
Distribution **APK / EXE / DEB / AppImage**  
  
---  
(Architecture proposed)  
**17. What we build first**  
My strong recommendation is to begin with the **SmartCompress Core Engine**, before building the three user interfaces.  
The first working milestone should be:  
```  
Input:  
     original_video.mp4  
   
 Processing:  
     1. Analyze video  
     2. Extract metadata  
     3. Save metadata manifest  
     4. Choose encoder  
     5. Compress video  
     6. Restore metadata  
     7. Verify output  
   
 Output:  
     optimized_video.mp4  
     optimized_video.metadata.json  
     verification_report.json  
   
```  
Once this works reliably, the Android, Windows and Linux applications become interfaces around the same proven engine.  
**One architectural rule I want us to maintain:** Never sacrifice the original recording date or silently sacrifice visual quality just to achieve a smaller file.  
That's what should distinguish SmartCompress from an ordinary video compressor.  
![](data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAYAAABzenr0AAAABmJLR0QA/wD/AP+gvaeTAAAACXBIWXMAAA7EAAAOxAGVKw4bAAAAxElEQVR4nO1W0Q6AIAiE/v+bpaeaYyYc6NLVvbRm484DL1lEKAIRIWaG1zQ4IgAhsHCMJkc31BXQKmbtvF73iOkKQIvV8LbpFqAJ9Dvac2Z2iQ4N4UiYQ2gJ9G7g6TsupQw7UpHjefTCBCEmwueEaPAMhBzQBVDC+tkit2pOOQWXEx5H0gIy/ScK/Atq0os4k5ihHOilHJyYyyfhTIjIJg48idQ5EME6DrwlZB0HthaQcRG+FbeQuaZ/ewb2ScJfQBSe9p77EZ7a26s/yQAAAABJRU5ErkJggg==)  
![](data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAYAAABzenr0AAAABmJLR0QA/wD/AP+gvaeTAAAACXBIWXMAAA7EAAAOxAGVKw4bAAAAxElEQVR4nO1W0Q6AIAiE/v+bpaeaYyYc6NLVvbRm484DL1lEKAIRIWaG1zQ4IgAhsHCMJkc31BXQKmbtvF73iOkKQIvV8LbpFqAJ9Dvac2Z2iQ4N4UiYQ2gJ9G7g6TsupQw7UpHjefTCBCEmwueEaPAMhBzQBVDC+tkit2pOOQWXEx5H0gIy/ScK/Atq0os4k5ihHOilHJyYyyfhTIjIJg48idQ5EME6DrwlZB0HthaQcRG+FbeQuaZ/ewb2ScJfQBSe9p77EZ7a26s/yQAAAABJRU5ErkJggg==)  
![](data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAYAAABzenr0AAAABmJLR0QA/wD/AP+gvaeTAAAACXBIWXMAAA7EAAAOxAGVKw4bAAAAxElEQVR4nO1W0Q6AIAiE/v+bpaeaYyYc6NLVvbRm484DL1lEKAIRIWaG1zQ4IgAhsHCMJkc31BXQKmbtvF73iOkKQIvV8LbpFqAJ9Dvac2Z2iQ4N4UiYQ2gJ9G7g6TsupQw7UpHjefTCBCEmwueEaPAMhBzQBVDC+tkit2pOOQWXEx5H0gIy/ScK/Atq0os4k5ihHOilHJyYyyfhTIjIJg48idQ5EME6DrwlZB0HthaQcRG+FbeQuaZ/ewb2ScJfQBSe9p77EZ7a26s/yQAAAABJRU5ErkJggg==)  
![](data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAYAAABzenr0AAAABmJLR0QA/wD/AP+gvaeTAAAACXBIWXMAAA7EAAAOxAGVKw4bAAAAxElEQVR4nO1W0Q6AIAiE/v+bpaeaYyYc6NLVvbRm484DL1lEKAIRIWaG1zQ4IgAhsHCMJkc31BXQKmbtvF73iOkKQIvV8LbpFqAJ9Dvac2Z2iQ4N4UiYQ2gJ9G7g6TsupQw7UpHjefTCBCEmwueEaPAMhBzQBVDC+tkit2pOOQWXEx5H0gIy/ScK/Atq0os4k5ihHOilHJyYyyfhTIjIJg48idQ5EME6DrwlZB0HthaQcRG+FbeQuaZ/ewb2ScJfQBSe9p77EZ7a26s/yQAAAABJRU5ErkJggg==)  
![](data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAYAAABzenr0AAAABmJLR0QA/wD/AP+gvaeTAAAACXBIWXMAAA7EAAAOxAGVKw4bAAAAxElEQVR4nO1W0Q6AIAiE/v+bpaeaYyYc6NLVvbRm484DL1lEKAIRIWaG1zQ4IgAhsHCMJkc31BXQKmbtvF73iOkKQIvV8LbpFqAJ9Dvac2Z2iQ4N4UiYQ2gJ9G7g6TsupQw7UpHjefTCBCEmwueEaPAMhBzQBVDC+tkit2pOOQWXEx5H0gIy/ScK/Atq0os4k5ihHOilHJyYyyfhTIjIJg48idQ5EME6DrwlZB0HthaQcRG+FbeQuaZ/ewb2ScJfQBSe9p77EZ7a26s/yQAAAABJRU5ErkJggg==)  
  
---  
Powered by [AI Exporter](https://saveai.net "https://saveai.net")  
