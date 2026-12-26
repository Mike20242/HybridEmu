package com.hybridemu

import android.app.Activity
import android.content.Intent
import android.content.SharedPreferences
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
    private lateinit var sdCardPill: TextView
    private lateinit var scanStatus: TextView
    private lateinit var chooseFolderButton: TextView
    private lateinit var rescanButton: TextView

    private val biosDirectory by lazy { File(filesDir, "HybridEmu") }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        preferences = getSharedPreferences(PREFS_NAME, MODE_PRIVATE)
        buildScreen()
        UiTheme.hideSystemBars(this)
        restoreSettings()
        refreshStatus()
        storageFolderUri()?.let { uri -> scanFolderAsync(uri, showToast = false) }
    }

    override fun onResume() {
        super.onResume()
        UiTheme.hideSystemBars(this)
        refreshStatus()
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
            text = "HybridEmu folder, BIOS status, and display"
            textSize = 13f
            setTextColor(UiTheme.TEXT_SECONDARY)
        })
        header.addView(backBtn)
        header.addView(titleCol)
        content.addView(header)

        // BIOS & HybridEmu Folder Card
        val biosCard = makeCard()
        val biosHeader = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        biosHeader.addView(
            UiTheme.makeMicroLabel(this, "HybridEmu Folder").apply {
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
            text = "BIOS Files"
            textSize = 17f
            setTextColor(UiTheme.TEXT_PRIMARY)
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
            setPadding(0, UiTheme.dp(this@SettingsActivity, 12), 0, UiTheme.dp(this@SettingsActivity, 4))
        })
        biosCard.addView(TextView(this).apply {
            text = "Select the HybridEmu folder containing bios7.bin, bios9.bin, firmware.bin, " +
                "and gba_bios.bin. Valid files are detected automatically."
            textSize = 13f
            setTextColor(UiTheme.TEXT_SECONDARY)
            setLineSpacing(UiTheme.dpf(this@SettingsActivity, 2f), 1f)
        })

        // DS BIOS chips row
        val dsChipRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { topMargin = UiTheme.dp(this@SettingsActivity, 14) }
        }
        bios7Pill = statusChip("bios7.bin", false)
        bios9Pill = statusChip("bios9.bin", false)
        firmwarePill = statusChip("firmware.bin", false)
        dsChipRow.addView(bios7Pill, chipParams(marginEndDp = 6))
        dsChipRow.addView(bios9Pill, chipParams(marginEndDp = 6))
        dsChipRow.addView(firmwarePill, chipParams(marginEndDp = 0))
        biosCard.addView(dsChipRow)

        // GBA BIOS & SD Card chips row
        val extraChipRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { topMargin = UiTheme.dp(this@SettingsActivity, 8) }
        }
        gbaBiosPill = statusChip("gba_bios.bin", false)
        sdCardPill = UiTheme.makePill(
            this,
            "SD Card (Soon)",
            UiTheme.TEXT_MUTED,
            UiTheme.NEUTRAL_BG,
            UiTheme.BORDER
        )
        extraChipRow.addView(gbaBiosPill, chipParams(marginEndDp = 6))
        extraChipRow.addView(sdCardPill, chipParams(marginEndDp = 0))
        biosCard.addView(extraChipRow)

        folderSummary = TextView(this).apply {
            textSize = 12.5f
            setTextColor(UiTheme.TEXT_MUTED)
            setPadding(0, UiTheme.dp(this@SettingsActivity, 14), 0, UiTheme.dp(this@SettingsActivity, 10))
        }
        biosCard.addView(folderSummary)

        chooseFolderButton = UiTheme.makeActionButton(
            context = this,
            label = "Choose HybridEmu folder",
            fillColor = UiTheme.ACCENT,
            textColor = UiTheme.ACCENT_DARK,
            heightDp = 48,
            onClick = ::openFolderPicker
        ).apply {
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            )
        }
        biosCard.addView(chooseFolderButton)

        rescanButton = UiTheme.makeActionButton(
            context = this,
            label = "Rescan folder",
            fillColor = UiTheme.SURFACE_ALT,
            textColor = UiTheme.TEXT_PRIMARY,
            strokeColor = UiTheme.BORDER,
            heightDp = 44,
            onClick = {
                val uri = storageFolderUri()
                if (uri != null) {
                    scanFolderAsync(uri, showToast = true)
                } else {
                    openFolderPicker()
                }
            }
        ).apply {
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { topMargin = UiTheme.dp(this@SettingsActivity, 10) }
            visibility = View.GONE
        }
        biosCard.addView(rescanButton)

        scanStatus = TextView(this).apply {
            textSize = 12.5f
            setTextColor(UiTheme.ACCENT)
            visibility = View.GONE
            setPadding(0, UiTheme.dp(this@SettingsActivity, 10), 0, 0)
        }
        biosCard.addView(scanStatus)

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

    @Deprecated("Uses the platform document picker for broad Android compatibility.")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (resultCode != RESULT_OK || data?.data == null) return
        if (requestCode == REQUEST_STORAGE_FOLDER) {
            try {
                selectStorageFolder(data.data!!, data.flags)
            } catch (error: Exception) {
                Toast.makeText(this, error.message ?: "Could not open folder.", Toast.LENGTH_LONG).show()
            }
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
        refreshStatus()
        scanFolderAsync(uri, showToast = true)
    }

    private fun copyDocFileIfValid(doc: DocumentFile, destName: String, validSizes: LongArray?, maxBytes: Long): Boolean {
        val size = doc.length()
        if (size <= 0L || size > maxBytes) return false
        if (validSizes != null && validSizes.none { it == size }) return false

        if (!biosDirectory.exists() && !biosDirectory.mkdirs()) {
            throw IOException("Could not create app storage folder.")
        }
        val tmp = File(biosDirectory, ".$destName.importing")
        val dst = File(biosDirectory, destName)
        try {
            var total = 0L
            contentResolver.openInputStream(doc.uri)?.use { input ->
                tmp.outputStream().use { out ->
                    val buf = ByteArray(64 * 1024)
                    while (true) {
                        val n = input.read(buf)
                        if (n < 0) break
                        total += n
                        if (total > maxBytes) {
                            throw IOException("$destName exceeds maximum allowed size.")
                        }
                        out.write(buf, 0, n)
                    }
                }
            } ?: return false

            if (validSizes != null && validSizes.none { it == total }) return false

            try {
                Files.move(
                    tmp.toPath(),
                    dst.toPath(),
                    StandardCopyOption.ATOMIC_MOVE,
                    StandardCopyOption.REPLACE_EXISTING
                )
            } catch (_: AtomicMoveNotSupportedException) {
                Files.move(tmp.toPath(), dst.toPath(), StandardCopyOption.REPLACE_EXISTING)
            }
            return true
        } finally {
            if (tmp.exists()) tmp.delete()
        }
    }

    private fun scanFolderAsync(treeUri: Uri, showToast: Boolean) {
        setBusy(true)
        setStatus("Scanning HybridEmu folder for BIOS files…", UiTheme.ACCENT)

        Thread({
            try {
                val root = DocumentFile.fromTreeUri(this, treeUri)
                    ?: throw IOException("Selected HybridEmu folder is no longer accessible.")
                val children = root.listFiles().filter { it.isFile }
                val byLowerName = children.associateBy { (it.name ?: "").lowercase() }

                val synced = mutableListOf<String>()

                byLowerName["bios7.bin"]?.let {
                    if (copyDocFileIfValid(it, "bios7.bin", longArrayOf(16L * 1024), 16L * 1024)) {
                        synced.add("bios7.bin")
                    }
                }
                byLowerName["bios9.bin"]?.let {
                    if (copyDocFileIfValid(it, "bios9.bin", longArrayOf(4L * 1024), 4L * 1024)) {
                        synced.add("bios9.bin")
                    }
                }
                byLowerName["firmware.bin"]?.let {
                    if (copyDocFileIfValid(it, "firmware.bin", longArrayOf(128L * 1024, 256L * 1024), 256L * 1024)) {
                        synced.add("firmware.bin")
                    }
                }
                byLowerName["gba_bios.bin"]?.let {
                    if (copyDocFileIfValid(it, "gba_bios.bin", longArrayOf(16L * 1024), 16L * 1024)) {
                        synced.add("gba_bios.bin")
                    }
                }

                runOnUiThread {
                    setBusy(false)
                    refreshStatus()
                    val dsReady = isDsReady()
                    val gbaReady = isGbaReady()
                    val msg = when {
                        dsReady && gbaReady -> "All BIOS files ready (${synced.joinToString(", ")})."
                        synced.isNotEmpty() -> "Detected: ${synced.joinToString(", ")}."
                        else -> "No matching BIOS files found in HybridEmu folder."
                    }
                    setStatus(msg, if (dsReady || gbaReady) UiTheme.ACCENT else UiTheme.WARN)
                    if (showToast) {
                        Toast.makeText(this, msg, Toast.LENGTH_LONG).show()
                    }
                }
            } catch (error: Exception) {
                runOnUiThread {
                    setBusy(false)
                    refreshStatus()
                    val msg = "Scan failed: ${error.message ?: "unknown error"}"
                    setStatus(msg, UiTheme.DANGER)
                    if (showToast) {
                        Toast.makeText(this, msg, Toast.LENGTH_LONG).show()
                    }
                }
            }
        }, "HybridEmu-ScanFolder").start()
    }

    private fun setBusy(busy: Boolean) {
        val alpha = if (busy) 0.55f else 1f
        chooseFolderButton.isEnabled = !busy
        chooseFolderButton.alpha = alpha
        rescanButton.isEnabled = !busy
        rescanButton.alpha = alpha
    }

    private fun setStatus(text: String, color: Int) {
        scanStatus.text = text
        scanStatus.setTextColor(color)
        scanStatus.visibility = View.VISIBLE
    }

    private fun storageFolderUri(): Uri? =
        preferences.getString(KEY_STORAGE_FOLDER, null)?.let(Uri::parse)

    private fun isDsReady(): Boolean =
        File(biosDirectory, "bios7.bin").isFile &&
            File(biosDirectory, "bios9.bin").isFile &&
            File(biosDirectory, "firmware.bin").isFile

    private fun isGbaReady(): Boolean =
        File(biosDirectory, "gba_bios.bin").isFile

    private fun refreshStatus() {
        val hasBios7 = File(biosDirectory, "bios7.bin").isFile
        val hasBios9 = File(biosDirectory, "bios9.bin").isFile
        val hasFirmware = File(biosDirectory, "firmware.bin").isFile
        val hasGbaBios = isGbaReady()
        val folderReady = storageFolderUri() != null

        updateChip(bios7Pill, "bios7.bin", hasBios7)
        updateChip(bios9Pill, "bios9.bin", hasBios9)
        updateChip(firmwarePill, "firmware.bin", hasFirmware)
        updateChip(gbaBiosPill, "gba_bios.bin", hasGbaBios)
        UiTheme.stylePill(sdCardPill, this, "SD Card (Soon)", UiTheme.TEXT_MUTED, UiTheme.NEUTRAL_BG, UiTheme.BORDER)

        if (folderReady) {
            UiTheme.stylePill(folderPill, this, "FOLDER LINKED", UiTheme.ACCENT, UiTheme.ACCENT_BG, UiTheme.ACCENT_BORDER)
            folderSummary.text = "Linked to phone HybridEmu/ folder. Drop BIOS files there anytime and tap Rescan."
            folderSummary.setTextColor(UiTheme.TEXT_SECONDARY)
            rescanButton.visibility = View.VISIBLE
        } else {
            UiTheme.stylePill(folderPill, this, "NO FOLDER", UiTheme.TEXT_SECONDARY, UiTheme.NEUTRAL_BG, UiTheme.NEUTRAL_BORDER)
            folderSummary.text = "Pick your phone's HybridEmu folder containing the BIOS files."
            folderSummary.setTextColor(UiTheme.TEXT_MUTED)
            rescanButton.visibility = View.GONE
        }
    }

    private fun updateChip(pill: TextView, label: String, ready: Boolean) {
        if (ready) {
            UiTheme.stylePill(pill, this, "✓ $label", UiTheme.ACCENT, UiTheme.ACCENT_BG, UiTheme.ACCENT_BORDER)
        } else {
            UiTheme.stylePill(pill, this, label, UiTheme.WARN, UiTheme.WARN_BG, UiTheme.WARN_BORDER)
        }
    }

    companion object {
        const val PREFS_NAME = "settings"
        const val KEY_STORAGE_FOLDER = "storage_folder_uri"
        const val KEY_SKIN = "button_skin"
        const val KEY_FILTER = "display_filter"
        private const val REQUEST_STORAGE_FOLDER = 12
    }
}
