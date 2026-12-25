package com.hybridemu

import android.app.Activity
import android.content.Intent
import android.content.SharedPreferences
import android.graphics.Color
import android.graphics.Typeface
import android.net.Uri
import android.os.Bundle
import android.view.Gravity
import android.view.View
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.Spinner
import android.widget.TextView
import android.widget.Toast
import androidx.documentfile.provider.DocumentFile
import java.io.File
import java.io.IOException
import java.nio.file.AtomicMoveNotSupportedException
import java.nio.file.Files
import java.nio.file.StandardCopyOption

class SettingsActivity : Activity() {
    private lateinit var preferences: SharedPreferences
    private lateinit var skin: Spinner
    private lateinit var filter: Spinner

    private lateinit var folderPill: TextView
    private lateinit var folderSummary: TextView
    private lateinit var bios7Pill: TextView
    private lateinit var bios9Pill: TextView
    private lateinit var firmwarePill: TextView
    private lateinit var gbaBiosPill: TextView
    private lateinit var importStatus: TextView
    private lateinit var chooseFolderButton: TextView
    private lateinit var importDsButton: TextView
    private lateinit var importGbaBiosButton: TextView

    private val biosDirectory by lazy { File(filesDir, "HybridEmu") }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        preferences = getSharedPreferences(PREFS_NAME, MODE_PRIVATE)
        buildScreen()
        UiTheme.hideSystemBars(this)
        restoreSettings()
        refreshBiosStatus()
    }

    override fun onResume() {
        super.onResume()
        UiTheme.hideSystemBars(this)
        refreshBiosStatus()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) UiTheme.hideSystemBars(this)
    }

    private fun buildScreen() {
        val pad = UiTheme.dp(this, 20)
        val root = ScrollView(this).apply {
            isFillViewport = true
            overScrollMode = View.OVER_SCROLL_NEVER
            background = UiTheme.backgroundGradient()
        }
        val content = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(pad, UiTheme.dp(this@SettingsActivity, 28), pad, UiTheme.dp(this@SettingsActivity, 32))
        }
        root.addView(content)
        setContentView(root)

        // Header
        val header = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = UiTheme.dp(this@SettingsActivity, 22) }
        }
        val backBtn = TextView(this).apply {
            text = "‹"
            textSize = 26f
            setTextColor(UiTheme.TEXT_PRIMARY)
            gravity = Gravity.CENTER
            includeFontPadding = false
            background = UiTheme.rippleCard(this@SettingsActivity, 999f, UiTheme.SURFACE, UiTheme.BORDER, 1f)
            layoutParams = LinearLayout.LayoutParams(
                UiTheme.dp(this@SettingsActivity, 44),
                UiTheme.dp(this@SettingsActivity, 44)
            )
            contentDescription = "Back"
            setOnClickListener { finish() }
        }
        val titleCol = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
                marginStart = UiTheme.dp(this@SettingsActivity, 14)
            }
        }
        titleCol.addView(TextView(this).apply {
            text = "Settings"
            textSize = 24f
            setTextColor(UiTheme.TEXT_PRIMARY)
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
            letterSpacing = -0.02f
        })
        titleCol.addView(TextView(this).apply {
            text = "BIOS files, storage, and display"
            textSize = 13f
            setTextColor(UiTheme.TEXT_SECONDARY)
        })
        header.addView(backBtn)
        header.addView(titleCol)
        content.addView(header)

        // BIOS & Storage Card
        val biosCard = makeCard()
        val biosHeader = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        biosHeader.addView(
            UiTheme.makeMicroLabel(this, "BIOS Files").apply {
                layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            }
        )
        folderPill = UiTheme.makePill(
            this,
            "NO FOLDER",
            UiTheme.TEXT_SECONDARY,
            UiTheme.NEUTRAL_BG,
            UiTheme.NEUTRAL_BORDER
        )
        biosHeader.addView(folderPill)
        biosCard.addView(biosHeader)

        biosCard.addView(TextView(this).apply {
            text = "Nintendo DS BIOS (Required)"
            textSize = 17f
            setTextColor(UiTheme.TEXT_PRIMARY)
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
            setPadding(0, UiTheme.dp(this@SettingsActivity, 12), 0, UiTheme.dp(this@SettingsActivity, 4))
        })
        biosCard.addView(TextView(this).apply {
            text = "Importing DS.zip immediately extracts bios7.bin, bios9.bin, and firmware.bin " +
                "straight into the HybridEmu folder."
            textSize = 13f
            setTextColor(UiTheme.TEXT_SECONDARY)
            setLineSpacing(UiTheme.dpf(this@SettingsActivity, 2f), 1f)
        })

        // Status chips row
        val chipRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { topMargin = UiTheme.dp(this@SettingsActivity, 14) }
        }
        bios7Pill = statusChip("bios7.bin", false)
        bios9Pill = statusChip("bios9.bin", false)
        firmwarePill = statusChip("firmware.bin", false)
        chipRow.addView(bios7Pill, chipParams(marginEndDp = 6))
        chipRow.addView(bios9Pill, chipParams(marginEndDp = 6))
        chipRow.addView(firmwarePill, chipParams(marginEndDp = 0))
        biosCard.addView(chipRow)

        folderSummary = TextView(this).apply {
            textSize = 12.5f
            setTextColor(UiTheme.TEXT_MUTED)
            setPadding(0, UiTheme.dp(this@SettingsActivity, 14), 0, UiTheme.dp(this@SettingsActivity, 8))
        }
        biosCard.addView(folderSummary)

        chooseFolderButton = UiTheme.makeActionButton(
            context = this,
            label = "Choose phone HybridEmu folder",
            fillColor = UiTheme.SURFACE_ALT,
            textColor = UiTheme.TEXT_PRIMARY,
            strokeColor = UiTheme.BORDER,
            heightDp = 46,
            onClick = ::openFolderPicker
        ).apply {
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = UiTheme.dp(this@SettingsActivity, 10) }
        }
        biosCard.addView(chooseFolderButton)

        importDsButton = UiTheme.makeActionButton(
            context = this,
            label = "Import DS.zip",
            fillColor = UiTheme.ACCENT,
            textColor = UiTheme.ACCENT_DARK,
            heightDp = 48,
            onClick = { openFilePicker(REQUEST_DS_ZIP) }
        ).apply {
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            )
        }
        biosCard.addView(importDsButton)

        // Divider
        biosCard.addView(View(this).apply {
            setBackgroundColor(UiTheme.BORDER)
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                UiTheme.dp(this@SettingsActivity, 1)
            ).apply {
                topMargin = UiTheme.dp(this@SettingsActivity, 18)
                bottomMargin = UiTheme.dp(this@SettingsActivity, 16)
            }
        })

        // GBA BIOS row
        val gbaHeader = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        gbaHeader.addView(TextView(this).apply {
            text = "GBA BIOS (Optional)"
            textSize = 15.5f
            setTextColor(UiTheme.TEXT_PRIMARY)
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
        })
        gbaBiosPill = UiTheme.makePill(
            this,
            "OPTIONAL",
            UiTheme.TEXT_SECONDARY,
            UiTheme.NEUTRAL_BG,
            UiTheme.NEUTRAL_BORDER
        )
        gbaHeader.addView(gbaBiosPill)
        biosCard.addView(gbaHeader)

        biosCard.addView(TextView(this).apply {
            text = "16 KiB gba_bios.bin to play the GBA boot animation before launching a cartridge."
            textSize = 12.5f
            setTextColor(UiTheme.TEXT_SECONDARY)
            setPadding(0, UiTheme.dp(this@SettingsActivity, 4), 0, UiTheme.dp(this@SettingsActivity, 12))
        })

        importGbaBiosButton = UiTheme.makeActionButton(
            context = this,
            label = "Import gba_bios.bin",
            fillColor = UiTheme.SURFACE_ALT,
            textColor = UiTheme.TEXT_PRIMARY,
            strokeColor = UiTheme.BORDER,
            heightDp = 46,
            onClick = { openFilePicker(REQUEST_GBA_BIOS) }
        ).apply {
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            )
        }
        biosCard.addView(importGbaBiosButton)

        importStatus = TextView(this).apply {
            textSize = 12.5f
            setTextColor(UiTheme.ACCENT)
            visibility = View.GONE
            setPadding(0, UiTheme.dp(this@SettingsActivity, 10), 0, 0)
        }
        biosCard.addView(importStatus)

        content.addView(biosCard)

        // Display & Controls Card
        val displayCard = makeCard()
        displayCard.addView(UiTheme.makeMicroLabel(this, "Display & Controls"))

        displayCard.addView(fieldLabel("Touch button skin"))
        skin = darkSpinner(arrayOf("Classic", "Neon", "Minimal"))
        displayCard.addView(skin)

        displayCard.addView(fieldLabel("Display filter"))
        filter = darkSpinner(arrayOf("Nearest neighbor", "Bilinear", "Scanlines", "LCD grid"))
        displayCard.addView(filter)

        content.addView(displayCard)

        // Save button
        content.addView(
            UiTheme.makeActionButton(
                context = this,
                label = "Save settings",
                fillColor = UiTheme.ACCENT,
                textColor = UiTheme.ACCENT_DARK,
                heightDp = 52,
                onClick = ::saveSettings
            ).apply {
                layoutParams = LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT,
                    LinearLayout.LayoutParams.WRAP_CONTENT
                ).apply { topMargin = UiTheme.dp(this@SettingsActivity, 6) }
            }
        )
    }

    private fun makeCard(): LinearLayout =
        LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            background = UiTheme.cardDrawable(this@SettingsActivity, 20f)
            setPadding(
                UiTheme.dp(this@SettingsActivity, 18),
                UiTheme.dp(this@SettingsActivity, 18),
                UiTheme.dp(this@SettingsActivity, 18),
                UiTheme.dp(this@SettingsActivity, 18)
            )
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = UiTheme.dp(this@SettingsActivity, 16) }
        }

    private fun fieldLabel(value: String): TextView =
        TextView(this).apply {
            text = value
            textSize = 14.5f
            setTextColor(UiTheme.TEXT_PRIMARY)
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
            setPadding(0, UiTheme.dp(this@SettingsActivity, 14), 0, UiTheme.dp(this@SettingsActivity, 6))
        }

    private fun darkSpinner(values: Array<String>): Spinner =
        Spinner(this).apply {
            adapter = UiTheme.darkSpinnerAdapter(this@SettingsActivity, values)
            background = UiTheme.cardDrawable(
                this@SettingsActivity,
                12f,
                UiTheme.SURFACE_ALT,
                UiTheme.BORDER,
                1f
            )
            setPopupBackgroundDrawable(
                UiTheme.cardDrawable(
                    this@SettingsActivity,
                    12f,
                    UiTheme.SURFACE_ALT,
                    UiTheme.BORDER,
                    1f
                )
            )
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            )
        }

    private fun statusChip(name: String, ready: Boolean): TextView =
        UiTheme.makePill(
            this,
            name,
            if (ready) UiTheme.ACCENT else UiTheme.WARN,
            if (ready) UiTheme.ACCENT_BG else UiTheme.WARN_BG,
            if (ready) UiTheme.ACCENT_BORDER else UiTheme.WARN_BORDER
        )

    private fun chipParams(marginEndDp: Int): LinearLayout.LayoutParams =
        LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
            if (marginEndDp > 0) marginEnd = UiTheme.dp(this@SettingsActivity, marginEndDp)
        }

    private fun restoreSettings() {
        skin.setSelection(preferences.getInt(KEY_SKIN, 0).coerceIn(0, 2))
        filter.setSelection(preferences.getInt(KEY_FILTER, 0).coerceIn(0, 3))
    }

    private fun saveSettings() {
        preferences.edit()
            .putInt(KEY_SKIN, skin.selectedItemPosition)
            .putInt(KEY_FILTER, filter.selectedItemPosition)
            .apply()
        Toast.makeText(this, "Settings saved.", Toast.LENGTH_SHORT).show()
        finish()
    }

    private fun openFolderPicker() {
        startActivityForResult(
            Intent(Intent.ACTION_OPEN_DOCUMENT_TREE),
            REQUEST_STORAGE_FOLDER
        )
    }

    private fun openFilePicker(requestCode: Int) {
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            if (requestCode == REQUEST_DS_ZIP) {
                type = "*/*"
                putExtra(
                    Intent.EXTRA_MIME_TYPES,
                    arrayOf(
                        "application/zip",
                        "application/x-zip-compressed",
                        "application/octet-stream"
                    )
                )
            } else {
                type = "*/*"
            }
        }
        startActivityForResult(intent, requestCode)
    }

    @Deprecated("Uses the platform document picker for broad Android compatibility.")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (resultCode != RESULT_OK || data?.data == null) return
        val uri = data.data ?: return
        try {
            when (requestCode) {
                REQUEST_STORAGE_FOLDER -> selectStorageFolder(uri, data.flags)
                REQUEST_DS_ZIP -> importDsZipAsync(uri)
                REQUEST_GBA_BIOS -> importGbaBiosAsync(uri)
            }
        } catch (error: Exception) {
            message("Import failed: ${error.message ?: "unknown error"}")
        }
    }

    private fun selectStorageFolder(uri: Uri, grantedFlags: Int) {
        val folder = DocumentFile.fromTreeUri(this, uri)
            ?: throw IOException("The selected storage folder could not be opened.")
        if (!folder.isDirectory || !folder.name.equals("HybridEmu", ignoreCase = true)) {
            throw IOException("Select the folder named HybridEmu in phone internal storage.")
        }
        val persistableFlags = grantedFlags and
            (Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
        contentResolver.takePersistableUriPermission(uri, persistableFlags)
        preferences.edit().putString(KEY_STORAGE_FOLDER, uri.toString()).apply()
        refreshBiosStatus()

        // If BIOS files already exist in app storage, sync them straight into the chosen HybridEmu folder.
        val existingFiles = (DS_BIOS_FILES + "gba_bios.bin").filter { File(biosDirectory, it).isFile }
        if (existingFiles.isNotEmpty()) {
            setStatus("Syncing existing BIOS files into HybridEmu/…", UiTheme.ACCENT)
            Thread({
                try {
                    mirrorFilesToPhoneFolder(existingFiles)
                    runOnUiThread {
                        refreshBiosStatus()
                        setStatus("Synced ${existingFiles.joinToString(", ")} to HybridEmu/.", UiTheme.ACCENT)
                        message("Phone HybridEmu folder selected and synced.")
                    }
                } catch (e: Exception) {
                    runOnUiThread {
                        setStatus("Sync failed: ${e.message ?: "unknown error"}", UiTheme.DANGER)
                        message("Sync failed: ${e.message ?: "unknown error"}")
                    }
                }
            }, "HybridEmu-SyncBios").start()
        } else {
            message("Phone HybridEmu folder selected.")
        }
    }

    private fun importDsZipAsync(uri: Uri) {
        if (!biosDirectory.exists() && !biosDirectory.mkdirs()) {
            throw IOException("Could not create the HybridEmu storage folder.")
        }
        setBusy(true)
        setStatus("Extracting DS.zip straight into HybridEmu/…", UiTheme.ACCENT)

        Thread({
            val tempZip = File(biosDirectory, ".DS.zip.importing")
            try {
                contentResolver.openInputStream(uri)?.use { input ->
                    tempZip.outputStream().use { output ->
                        val buffer = ByteArray(64 * 1024)
                        var total = 0L
                        while (true) {
                            val count = input.read(buffer)
                            if (count < 0) break
                            total += count
                            if (total > MAX_DS_ARCHIVE_BYTES) {
                                throw IOException("DS.zip exceeds allowed size (2 MiB).")
                            }
                            output.write(buffer, 0, count)
                        }
                    }
                } ?: throw IOException("The selected file could not be opened.")

                val err = extractDsZip(tempZip.absolutePath, biosDirectory.absolutePath)
                if (err.isNotEmpty()) throw IOException(err)

                // Immediately export extracted contents straight into phone storage HybridEmu/ (no subfolder).
                val mirrored = storageFolderUri() != null
                if (mirrored) {
                    mirrorFilesToPhoneFolder(DS_BIOS_FILES)
                }

                runOnUiThread {
                    setBusy(false)
                    refreshBiosStatus()
                    val msg = if (mirrored) {
                        "Extracted bios7.bin, bios9.bin, and firmware.bin into HybridEmu/."
                    } else {
                        "Extracted into app HybridEmu/. Pick your phone HybridEmu folder to export there too."
                    }
                    setStatus(msg, if (mirrored) UiTheme.ACCENT else UiTheme.WARN)
                    message(msg)
                }
            } catch (error: Exception) {
                runOnUiThread {
                    setBusy(false)
                    refreshBiosStatus()
                    val msg = "Import failed: ${error.message ?: "unknown error"}"
                    setStatus(msg, UiTheme.DANGER)
                    message(msg)
                }
            } finally {
                if (tempZip.exists()) tempZip.delete()
            }
        }, "HybridEmu-Extract-DS").start()
    }

    private fun importGbaBiosAsync(uri: Uri) {
        if (!biosDirectory.exists() && !biosDirectory.mkdirs()) {
            throw IOException("Could not create the HybridEmu storage folder.")
        }
        setBusy(true)
        setStatus("Importing gba_bios.bin into HybridEmu/…", UiTheme.ACCENT)

        Thread({
            val temporary = File(biosDirectory, ".gba_bios.bin.importing")
            val destination = File(biosDirectory, "gba_bios.bin")
            try {
                contentResolver.openInputStream(uri)?.use { input ->
                    temporary.outputStream().use { output ->
                        val buffer = ByteArray(8192)
                        var total = 0L
                        while (true) {
                            val count = input.read(buffer)
                            if (count < 0) break
                            total += count
                            if (total > MAX_GBA_BIOS_BYTES) {
                                throw IOException("gba_bios.bin must be exactly 16 KiB.")
                            }
                            output.write(buffer, 0, count)
                        }
                    }
                } ?: throw IOException("The selected file could not be opened.")

                val validationError = validateGbaBios(temporary.absolutePath)
                if (validationError.isNotEmpty()) throw IOException(validationError)

                try {
                    Files.move(
                        temporary.toPath(),
                        destination.toPath(),
                        StandardCopyOption.ATOMIC_MOVE,
                        StandardCopyOption.REPLACE_EXISTING
                    )
                } catch (_: AtomicMoveNotSupportedException) {
                    Files.move(temporary.toPath(), destination.toPath(), StandardCopyOption.REPLACE_EXISTING)
                }

                val mirrored = storageFolderUri() != null
                if (mirrored) {
                    mirrorFilesToPhoneFolder(listOf("gba_bios.bin"))
                }

                runOnUiThread {
                    setBusy(false)
                    refreshBiosStatus()
                    val msg = if (mirrored) {
                        "Imported gba_bios.bin into HybridEmu/."
                    } else {
                        "Imported gba_bios.bin into app HybridEmu/."
                    }
                    setStatus(msg, UiTheme.ACCENT)
                    message(msg)
                }
            } catch (error: Exception) {
                runOnUiThread {
                    setBusy(false)
                    refreshBiosStatus()
                    val msg = "Import failed: ${error.message ?: "unknown error"}"
                    setStatus(msg, UiTheme.DANGER)
                    message(msg)
                }
            } finally {
                if (temporary.exists()) temporary.delete()
            }
        }, "HybridEmu-Import-GBA-BIOS").start()
    }

    private fun mirrorFilesToPhoneFolder(fileNames: List<String>) {
        val treeUri = storageFolderUri() ?: return
        val root = DocumentFile.fromTreeUri(this, treeUri)
            ?: throw IOException("The selected HybridEmu folder is no longer available.")

        for (fileName in fileNames) {
            val src = File(biosDirectory, fileName)
            if (!src.isFile) continue
            val existing = root.findFile(fileName)
            val target = if (existing != null && existing.isFile) {
                existing
            } else {
                root.createFile("application/octet-stream", fileName)
                    ?: throw IOException("Could not create $fileName in HybridEmu/.")
            }
            contentResolver.openOutputStream(target.uri, "wt")?.use { out ->
                src.inputStream().use { input -> input.copyTo(out, 64 * 1024) }
            } ?: throw IOException("Could not write $fileName to HybridEmu/.")
        }
    }

    private fun setBusy(busy: Boolean) {
        val alpha = if (busy) 0.55f else 1f
        chooseFolderButton.isEnabled = !busy
        chooseFolderButton.alpha = alpha
        importDsButton.isEnabled = !busy
        importDsButton.alpha = alpha
        importGbaBiosButton.isEnabled = !busy
        importGbaBiosButton.alpha = alpha
    }

    private fun setStatus(text: String, color: Int) {
        importStatus.text = text
        importStatus.setTextColor(color)
        importStatus.visibility = View.VISIBLE
    }

    private fun storageFolderUri(): Uri? =
        preferences.getString(KEY_STORAGE_FOLDER, null)?.let(Uri::parse)

    private fun refreshBiosStatus() {
        val hasBios7 = File(biosDirectory, "bios7.bin").isFile
        val hasBios9 = File(biosDirectory, "bios9.bin").isFile
        val hasFirmware = File(biosDirectory, "firmware.bin").isFile
        val hasGbaBios = File(biosDirectory, "gba_bios.bin").isFile
        val folderReady = storageFolderUri() != null

        updateChip(bios7Pill, "bios7.bin", hasBios7)
        updateChip(bios9Pill, "bios9.bin", hasBios9)
        updateChip(firmwarePill, "firmware.bin", hasFirmware)

        if (hasGbaBios) {
            UiTheme.stylePill(gbaBiosPill, this, "READY", UiTheme.ACCENT, UiTheme.ACCENT_BG, UiTheme.ACCENT_BORDER)
        } else {
            UiTheme.stylePill(gbaBiosPill, this, "OPTIONAL", UiTheme.TEXT_SECONDARY, UiTheme.NEUTRAL_BG, UiTheme.NEUTRAL_BORDER)
        }

        if (folderReady) {
            UiTheme.stylePill(folderPill, this, "FOLDER LINKED", UiTheme.ACCENT, UiTheme.ACCENT_BG, UiTheme.ACCENT_BORDER)
            folderSummary.text = "Phone folder: HybridEmu/ (extracted files are exported straight here)"
            folderSummary.setTextColor(UiTheme.TEXT_SECONDARY)
        } else {
            UiTheme.stylePill(folderPill, this, "NO FOLDER", UiTheme.TEXT_SECONDARY, UiTheme.NEUTRAL_BG, UiTheme.NEUTRAL_BORDER)
            folderSummary.text = "Optional: select your phone's HybridEmu folder to also export BIOS files there."
            folderSummary.setTextColor(UiTheme.TEXT_MUTED)
        }
    }

    private fun updateChip(pill: TextView, label: String, ready: Boolean) {
        if (ready) {
            UiTheme.stylePill(pill, this, "✓ $label", UiTheme.ACCENT, UiTheme.ACCENT_BG, UiTheme.ACCENT_BORDER)
        } else {
            UiTheme.stylePill(pill, this, label, UiTheme.WARN, UiTheme.WARN_BG, UiTheme.WARN_BORDER)
        }
    }

    private fun message(value: String) {
        Toast.makeText(this, value, Toast.LENGTH_LONG).show()
    }

    private external fun validateDsZip(path: String): String
    private external fun extractDsZip(zipPath: String, outDir: String): String
    private external fun validateGbaBios(path: String): String

    companion object {
        const val PREFS_NAME = "settings"
        const val KEY_STORAGE_FOLDER = "storage_folder_uri"
        const val KEY_SKIN = "button_skin"
        const val KEY_FILTER = "display_filter"
        private const val REQUEST_DS_ZIP = 10
        private const val REQUEST_GBA_BIOS = 11
        private const val REQUEST_STORAGE_FOLDER = 12
        private const val MAX_DS_ARCHIVE_BYTES = 2L * 1024 * 1024
        private const val MAX_GBA_BIOS_BYTES = 16L * 1024
        private val DS_BIOS_FILES = listOf("bios7.bin", "bios9.bin", "firmware.bin")

        init {
            System.loadLibrary("hybridemu_core")
        }
    }
}
