package app.versoreader.shared.core

import uniffi.verso_mobile.App
import uniffi.verso_mobile.MobileException
import uniffi.verso_mobile.fixedPageLimits as rustFixedPageLimits
import uniffi.verso_mobile.textSettingsLimits as rustTextSettingsLimits

/**
 * [Settings] over the UniFFI App, which is only touched on the bridge dispatcher. The App hands
 * each save to the core's workers itself.
 */
internal class AndroidSettings(
    private val dispatcher: BridgeDispatcher,
    private val app: () -> App?,
) : Settings {
    override suspend fun load(): PhoneSettings? = dispatcher.call {
        try {
            app()?.settings()?.toModel()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "settings failed: $e")
            null
        }
    }

    override suspend fun update(settings: PhoneSettings): PhoneSettings? = dispatcher.call {
        try {
            app()?.updateSettings(settings.toRust())?.toModel()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "update_settings failed: $e")
            null
        }
    }

    override suspend fun textLimits(): TextSettingsLimits? = dispatcher.call {
        try {
            rustTextSettingsLimits().toModel()
        } catch (e: Exception) {
            VersoLog.e("VersoCore", "text_settings_limits failed: $e")
            null
        }
    }

    override suspend fun fixedPageLimits(): FixedPageLimits? = dispatcher.call {
        try {
            rustFixedPageLimits().toModel()
        } catch (e: Exception) {
            VersoLog.e("VersoCore", "fixed_page_limits failed: $e")
            null
        }
    }

    override suspend fun resetReading(): ReadingReset? = dispatcher.call {
        try {
            app()?.resetReadingSettings()?.toModel()
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "reset_reading_settings failed: $e")
            null
        }
    }

    override suspend fun undoReadingReset(reset: ReadingReset): Boolean = dispatcher.call {
        try {
            app()?.undoReadingReset(reset.toRust()) ?: false
        } catch (e: MobileException) {
            VersoLog.e("VersoCore", "undo_reading_reset failed: $e")
            false
        }
    } ?: false
}
