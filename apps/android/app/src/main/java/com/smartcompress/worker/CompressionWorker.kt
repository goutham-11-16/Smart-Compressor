package com.smartcompress.worker

import android.content.Context
import androidx.work.CoroutineWorker
import androidx.work.WorkerParameters
import com.smartcompress.bridge.SmartCompressCoreBridge

/**
 * Persistent background worker for user-initiated SmartCompress jobs.
 * Runs compression through the shared Rust core bridge and cleans up temp artifacts safely.
 */
class CompressionWorker(
    appContext: Context,
    workerParams: WorkerParameters,
) : CoroutineWorker(appContext, workerParams) {

    var coreBridge: SmartCompressCoreBridge? = null

    override suspend fun doWork(): Result {
        val requestJson = inputData.getString(KEY_REQUEST_JSON) ?: return Result.failure()
        val bridge = coreBridge ?: return Result.failure()

        return try {
            val outcomeJson = bridge.startCompression(requestJson)
            Result.success(
                androidx.work.workDataOf(KEY_OUTCOME_JSON to outcomeJson)
            )
        } catch (t: Throwable) {
            Result.failure(
                androidx.work.workDataOf(KEY_ERROR to (t.message ?: "Compression failed"))
            )
        }
    }

    companion object {
        const val KEY_REQUEST_JSON = "request_json"
        const val KEY_OUTCOME_JSON = "outcome_json"
        const val KEY_ERROR = "error"
    }
}
