package com.smartcompress.bridge

/**
 * Kotlin interface matching the stable Rust core API from Smart Compress.md Section 7.
 * Backed by JNI / UniFFI bindings built from `crates/smartcompress-core`.
 */
interface SmartCompressCoreBridge {
    fun analyzeVideo(inputPath: String): String
    fun extractMetadata(inputPath: String, preservationLevel: String): String
    fun createManifest(inputPath: String, manifestOutputPath: String, preservationLevel: String): String
    fun estimateCompression(inputPath: String, profile: String, allowHardware: Boolean): String
    fun startCompression(requestJson: String): String
    fun cancelCompression(jobId: String)
    fun restoreMetadata(outputPath: String, manifestPath: String, includeGps: Boolean): String
    fun verifyOutput(jobId: String, sourcePath: String, outputPath: String, manifestPath: String): String
}
