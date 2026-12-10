package org.dnevnikd.app

import android.content.Context

/** Rust functions callable without the UI (see src-tauri/src/android.rs). */
object Native {
    init {
        System.loadLibrary("dnevnikd_lib")
    }

    /** JSON array of new grades, or {"error": "..."}. Blocks: call from a worker thread. */
    external fun checkGrades(context: Context, dataDir: String): String
}
