package com.smartcompress.media

import android.media.MediaCodecList

data class HardwareEncoderCapability(
    val mimeType: String,
    val name: String,
    val isHardwareAccelerated: Boolean,
)

/**
 * Runtime MediaCodec encoder discovery.
 * Never assumes every Android device supports the same hardware encoder or AV1 profile.
 */
object MediaCodecCapabilities {
    fun supportedVideoEncoders(): List<HardwareEncoderCapability> {
        val list = MediaCodecList(MediaCodecList.REGULAR_CODECS)
        val wantedMimes = setOf("video/avc", "video/hevc", "video/av01")
        return list.codecInfos
            .filter { it.isEncoder }
            .flatMap { info ->
                info.supportedTypes
                    .filter { it in wantedMimes }
                    .map { mime ->
                        HardwareEncoderCapability(
                            mimeType = mime,
                            name = info.name,
                            isHardwareAccelerated = !info.name.startsWith("OMX.google.") &&
                                !info.name.startsWith("c2.android."),
                        )
                    }
            }
    }
}
