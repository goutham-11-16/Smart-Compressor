package com.smartcompress.storage

import android.content.Context
import android.net.Uri
import java.io.File

/**
 * Storage Access Framework (SAF) helper.
 * Copies user-selected URIs into an isolated temporary job directory so original media
 * is never modified or overwritten.
 */
object SafStorageHelper {
    fun stageInputToJobDir(context: Context, uri: Uri, jobDir: File, fileName: String): File {
        if (!jobDir.exists()) {
            jobDir.mkdirs()
        }
        val target = File(jobDir, fileName)
        context.contentResolver.openInputStream(uri)?.use { input ->
            target.outputStream().use { output ->
                input.copyTo(output)
            }
        } ?: error("Unable to open input stream for URI: $uri")
        return target
    }

    fun exportToDestinationUri(context: Context, sourceFile: File, destinationUri: Uri) {
        context.contentResolver.openOutputStream(destinationUri)?.use { output ->
            sourceFile.inputStream().use { input ->
                input.copyTo(output)
            }
        } ?: error("Unable to open output stream for URI: $destinationUri")
    }
}
