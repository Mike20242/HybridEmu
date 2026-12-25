package com.hybridemu

import android.app.Activity
import android.content.Intent
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.OpenableColumns
import android.view.Gravity
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.widget.ArrayAdapter
import android.widget.Button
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
import java.util.TimeZone

class MainActivity : Activity() {
    private lateinit var preferences: android.content.SharedPreferences
    private lateinit var status: TextView
    private lateinit var cartStatus: TextView
    private lateinit var bootBiosButton: Button
    private lateinit var bootDsiButton: Button
    private lateinit var insertCartButton: Button
    private lateinit var ejectCartButton: Button
    private lateinit var importRomButton: Button
    private lateinit var importDsButton: Button
    private lateinit var importDsiButton: Button
    private lateinit var skin: Spinner
    private lateinit var filter: Spinner
    private val biosDirectory by lazy { File(filesDir, "HybridEmu") }
    private val dsDir by lazy { File(biosDirectory, "DS") }
    private val dsiDir by lazy { File(biosDirectory, "DSi") }
    private val slot2File by lazy { File(biosDirectory, "slot2.gba") }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        preferences = getSharedPreferences("settings", MODE_PRIVATE)
        buildScreen()
        hideSystemBars()
        restoreSettings()
        refreshBiosStatus()
    }

    override fun onResume() {
        super.onResume()
        hideSystemBars()
        refreshBiosStatus()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) hideSystemBars()
    }

    @Suppress("DEPRECATION")
    private fun hideSystemBars() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            window.insetsController?.let { controller ->
                controller.hide(WindowInsets.Type.navigationBars() or WindowInsets.Type.statusBars())
                controller.systemBarsBehavior =
                    WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            }
        } else {
            window.decorView.systemUiVisibility =
                View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY or
                    View.SYSTEM_UI_FLAG_HIDE_NAVIGATION or
                    View.SYSTEM_UI_FLAG_FULLSCREEN or
                    View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION or
                    View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN or
                    View.SYSTEM_UI_FLAG_LAYOUT_STABLE
        }
    }

    private fun buildScreen() {
        val content = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(28, 32, 28, 32)
            setBackgroundColor(Color.rgb(17, 21, 28))
        }
        val scrollView = ScrollView(this).apply { addView(content) }
        setContentView(scrollView)

        content.addView(text("HybridEmu", 30f, Color.WHITE))
        content.addView(text("Nintendo DS Emulator with GBA support", 15f, 0xFFB7C2D0.toInt()))

        content.addView(section("Launch"))
        bootBiosButton = button("Boot into BIOS") { bootIntoBios() }
        content.addView(bootBiosButton)
        bootDsiButton = button("Boot into DSi BIOS (Experimental)") { bootIntoDsiBios() }
        content.addView(bootDsiButton)
        insertCartButton = button("Insert Cartridge (GBA)") { openFilePicker(REQUEST_GBA_CART) }
        content.addView(insertCartButton)
        ejectCartButton = button("Eject Cartridge") { ejectCartridge() }
        content.addView(ejectCartButton)
        cartStatus = text("", 13f, 0xFF6FE7C8.toInt())
        content.addView(cartStatus)

        importRomButton = button("Import ROM") {
            message("ROM importing is not available yet.")
        }.apply {
            isEnabled = false
            alpha = 0.45f
        }
        content.addView(importRomButton)
        content.addView(text(
            "Supports GBA ROMs up to 64 MiB (including Matrix-mapped GBA Video cartridges). " +
                "Tap \"Start GBA game.\" inside the DS menu to run GBA BIOS followed by the ROM.",
            13f,
            0xFFB7C2D0.toInt()
        ))

        content.addView(section("BIOS files"))
        content.addView(text("Import DS BIOS files (Required)", 18f, Color.WHITE))
        content.addView(text(
            "Choose your own DS.zip (bios7.bin, bios9.bin, firmware.bin). " +
                "Contents are extracted directly into HybridEmu/DS/ in both the selected phone folder and app storage.",
            14f,
            0xFFB7C2D0.toInt()
        ))
        content.addView(button("Choose phone storage /HybridEmu folder") { openFolderPicker() })
        importDsButton = button("Import DS.zip") { openFilePicker(REQUEST_DS_ZIP) }
        content.addView(importDsButton)

        content.addView(text("Import DSi BIOS files (Experimental)", 18f, Color.WHITE))
        content.addView(text(
            "Choose your own DSi.zip (64 KiB bios7.bin, 64 KiB bios9.bin, 128 KiB firmware.bin, optional nand.bin). " +
                "Contents are extracted directly into HybridEmu/DSi/.",
            14f,
            0xFFB7C2D0.toInt()
        ))
        importDsiButton = button("Import DSi.zip") { openFilePicker(REQUEST_DSI_ZIP) }
        content.addView(importDsiButton)

        content.addView(text("Import GBA BIOS (optional)", 18f, Color.WHITE))
        content.addView(text("Select your own 16 KiB gba_bios.bin to play the GBA boot animation.", 14f, 0xFFB7C2D0.toInt()))
        content.addView(button("Import GBA BIOS") { openFilePicker(REQUEST_GBA_BIOS) })
        status = text("", 14f, 0xFF6FE7C8.toInt())
        content.addView(status)

        content.addView(section("Display & Controls"))
        content.addView(label("Touch button skin"))
        skin = spinner(arrayOf("Classic", "Neon", "Minimal"))
        content.addView(skin)
        content.addView(label("Display filter"))
        filter = spinner(arrayOf("Nearest neighbor", "Bilinear", "Scanlines", "LCD grid"))
        content.addView(filter)
        content.addView(button("Save settings") { saveSettings() })
    }

    private fun isDsReady(): Boolean {
        val extracted = File(dsDir, "bios7.bin").isFile &&
            File(dsDir, "bios9.bin").isFile &&
            File(dsDir, "firmware.bin").isFile
        return extracted || File(biosDirectory, "DS.zip").isFile
    }

    private fun isDsiReady(): Boolean =
        File(dsiDir, "bios7.bin").isFile &&
            File(dsiDir, "bios9.bin").isFile &&
            File(dsiDir, "firmware.bin").isFile

    private fun bootIntoBios() {
        val dsPath = when {
            File(dsDir, "bios7.bin").isFile &&
                File(dsDir, "bios9.bin").isFile &&
                File(dsDir, "firmware.bin").isFile -> dsDir.absolutePath
            File(biosDirectory, "DS.zip").isFile -> File(biosDirectory, "DS.zip").absolutePath
            else -> {
                message("Import a valid DS.zip first.")
                return
            }
        }
        saveSettings(silent = true)
        val gbaBios = File(biosDirectory, "gba_bios.bin")
        val utcOffsetSecs = TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 1000
        val intent = Intent(this, EmulatorActivity::class.java).apply {
            putExtra(EmulatorActivity.EXTRA_DS_ZIP_PATH, dsPath)
            putExtra(EmulatorActivity.EXTRA_IS_DSI, false)
            putExtra(
                EmulatorActivity.EXTRA_GBA_BIOS_PATH,
                if (gbaBios.isFile) gbaBios.absolutePath else ""
            )
            putExtra(
                EmulatorActivity.EXTRA_GBA_CART_PATH,
                if (slot2File.isFile) slot2File.absolutePath else ""
            )
            putExtra(EmulatorActivity.EXTRA_UTC_OFFSET_SECS, utcOffsetSecs)
            putExtra(EmulatorActivity.EXTRA_DISPLAY_FILTER, filter.selectedItemPosition)
            putExtra(EmulatorActivity.EXTRA_BUTTON_SKIN, skin.selectedItemPosition)
        }
        startActivity(intent)
    }

    private fun bootIntoDsiBios() {
        if (!isDsiReady()) {
            message("Import a valid DSi.zip first.")
            return
        }
        saveSettings(silent = true)
        val utcOffsetSecs = TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 1000
        val intent = Intent(this, EmulatorActivity::class.java).apply {
            putExtra(EmulatorActivity.EXTRA_DS_ZIP_PATH, dsiDir.absolutePath)
            putExtra(EmulatorActivity.EXTRA_IS_DSI, true)
            putExtra(EmulatorActivity.EXTRA_UTC_OFFSET_SECS, utcOffsetSecs)
            putExtra(EmulatorActivity.EXTRA_DISPLAY_FILTER, filter.selectedItemPosition)
            putExtra(EmulatorActivity.EXTRA_BUTTON_SKIN, skin.selectedItemPosition)
        }
        startActivity(intent)
    }

    private fun ejectCartridge() {
        if (slot2File.exists()) {
            slot2File.delete()
        }
        preferences.edit().remove(KEY_CART_NAME).apply()
        refreshBiosStatus()
        message("GBA cartridge ejected.")
    }

    private fun restoreSettings() {
        skin.setSelection(preferences.getInt(KEY_SKIN, 0).coerceIn(0, 2))
        filter.setSelection(preferences.getInt(KEY_FILTER, 0).coerceIn(0, 3))
    }

    private fun saveSettings(silent: Boolean = false) {
        preferences.edit()
            .putInt(KEY_SKIN, skin.selectedItemPosition)
            .putInt(KEY_FILTER, filter.selectedItemPosition)
            .apply()
        if (!silent) message("Settings saved.")
    }

    private fun openFilePicker(requestCode: Int) {
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = when (requestCode) {
                REQUEST_DS_ZIP, REQUEST_DSI_ZIP -> "application/zip"
                REQUEST_GBA_CART -> "*/*"
                else -> "application/octet-stream"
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
                REQUEST_DS_ZIP -> importSystemArchiveAsync(uri, "DS", dsDir, MAX_DS_ARCHIVE_BYTES, ::extractDsZip, importDsButton)
                REQUEST_DSI_ZIP -> importSystemArchiveAsync(uri, "DSi", dsiDir, MAX_DSI_ARCHIVE_BYTES, ::extractDsiZip, importDsiButton)
                REQUEST_GBA_BIOS -> importFile(uri, "gba_bios.bin", ::validateGbaBios)
                REQUEST_GBA_CART -> insertCartridgeAsync(uri)
                REQUEST_STORAGE_FOLDER -> selectStorageFolder(uri, data.flags)
            }
        } catch (error: Exception) {
            message("Import failed: ${error.message ?: "unknown error"}")
        }
    }

    private fun queryDisplayName(uri: Uri): String {
        contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
            if (c.moveToFirst()) {
                val idx = c.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                if (idx >= 0) {
                    val name = c.getString(idx)
                    if (!name.isNullOrBlank()) return name
                }
            }
        }
        return "cartridge.gba"
    }

    private fun insertCartridgeAsync(uri: Uri) {
        val displayName = queryDisplayName(uri)
        insertCartButton.isEnabled = false
        cartStatus.text = "Inserting $displayName…"

        Thread({
            try {
                if (!biosDirectory.exists() && !biosDirectory.mkdirs()) {
                    throw IOException("Could not create app storage folder.")
                }
                val temp = File(biosDirectory, ".slot2.importing")
                var total = 0L
                try {
                    contentResolver.openInputStream(uri)?.use { input ->
                        temp.outputStream().use { output ->
                            val buf = ByteArray(64 * 1024)
                            while (true) {
                                val count = input.read(buf)
                                if (count < 0) break
                                total += count
                                if (total > MAX_GBA_CART_BYTES) {
                                    throw IOException("GBA ROM exceeds 64 MiB limit.")
                                }
                                output.write(buf, 0, count)
                            }
                        }
                    } ?: throw IOException("Could not open selected GBA ROM.")

                    if (total < 0xC0) {
                        throw IOException("Selected file is too small to be a GBA ROM.")
                    }
                    try {
                        Files.move(
                            temp.toPath(),
                            slot2File.toPath(),
                            StandardCopyOption.ATOMIC_MOVE,
                            StandardCopyOption.REPLACE_EXISTING
                        )
                    } catch (_: AtomicMoveNotSupportedException) {
                        Files.move(temp.toPath(), slot2File.toPath(), StandardCopyOption.REPLACE_EXISTING)
                    }
                } finally {
                    if (temp.exists()) temp.delete()
                }
                preferences.edit().putString(KEY_CART_NAME, displayName).apply()
                runOnUiThread {
                    insertCartButton.isEnabled = true
                    refreshBiosStatus()
                    message("Inserted $displayName (${total / (1024 * 1024)} MiB).")
                }
            } catch (error: Exception) {
                runOnUiThread {
                    insertCartButton.isEnabled = true
                    refreshBiosStatus()
                    message("Insert failed: ${error.message ?: "unknown error"}")
                }
            }
        }, "HybridEmu-InsertCart").start()
    }

    private fun openFolderPicker() {
        startActivityForResult(
            Intent(Intent.ACTION_OPEN_DOCUMENT_TREE),
            REQUEST_STORAGE_FOLDER
        )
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
        message("Phone storage folder selected.")
    }

    private fun importSystemArchiveAsync(
        uri: Uri,
        systemFolder: String,
        targetDir: File,
        maxArchiveBytes: Long,
        extract: (String, String) -> String,
        triggerBtn: Button
    ) {
        if (!biosDirectory.exists() && !biosDirectory.mkdirs()) {
            throw IOException("Could not create the HybridEmu storage folder.")
        }
        if (storageFolderUri() == null) {
            throw IOException("Choose the phone's HybridEmu folder before importing $systemFolder.zip.")
        }
        triggerBtn.isEnabled = false
        status.text = "Extracting $systemFolder.zip into HybridEmu/$systemFolder/…"

        Thread({
            val tempZip = File(biosDirectory, ".$systemFolder.zip.importing")
            try {
                contentResolver.openInputStream(uri)?.use { input ->
                    tempZip.outputStream().use { output ->
                        val buffer = ByteArray(64 * 1024)
                        var total = 0L
                        while (true) {
                            val count = input.read(buffer)
                            if (count < 0) break
                            total += count
                            if (total > maxArchiveBytes) {
                                throw IOException("$systemFolder.zip exceeds allowed size.")
                            }
                            output.write(buffer, 0, count)
                        }
                    }
                } ?: throw IOException("The selected file could not be opened.")

                val err = extract(tempZip.absolutePath, targetDir.absolutePath)
                if (err.isNotEmpty()) throw IOException(err)

                // Mirror every extracted file into phone storage /HybridEmu/<system>/
                mirrorDirToPhoneFolder(targetDir, systemFolder)

                runOnUiThread {
                    triggerBtn.isEnabled = true
                    refreshBiosStatus()
                    message("Extracted $systemFolder.zip into HybridEmu/$systemFolder/.")
                }
            } catch (error: Exception) {
                runOnUiThread {
                    triggerBtn.isEnabled = true
                    refreshBiosStatus()
                    message("Import failed: ${error.message ?: "unknown error"}")
                }
            } finally {
                if (tempZip.exists()) tempZip.delete()
            }
        }, "HybridEmu-Extract-$systemFolder").start()
    }

    private fun mirrorDirToPhoneFolder(localDir: File, subFolderName: String) {
        val treeUri = storageFolderUri() ?: return
        val root = DocumentFile.fromTreeUri(this, treeUri)
            ?: throw IOException("The selected HybridEmu folder is no longer available.")
        val sub = root.findFile(subFolderName)?.takeIf { it.isDirectory }
            ?: root.createDirectory(subFolderName)
            ?: throw IOException("Could not create HybridEmu/$subFolderName/ in phone storage.")
        val files = localDir.listFiles()?.filter { it.isFile && !it.name.endsWith(".importing") }.orEmpty()
        for (src in files) {
            val existing = sub.findFile(src.name)
            val target = sub.createFile("application/octet-stream", src.name)
                ?: throw IOException("Could not create ${src.name} in HybridEmu/$subFolderName/.")
            try {
                contentResolver.openOutputStream(target.uri, "w")?.use { out ->
                    src.inputStream().use { input -> input.copyTo(out, 64 * 1024) }
                } ?: throw IOException("Could not write ${src.name} to HybridEmu/$subFolderName/.")
                if (existing != null && existing.uri != target.uri) {
                    existing.delete()
                }
            } catch (e: Exception) {
                target.delete()
                throw e
            }
        }
    }

    private fun importFile(uri: Uri, destinationName: String, validate: (String) -> String) {
        if (!biosDirectory.exists() && !biosDirectory.mkdirs()) {
            throw IOException("Could not create the HybridEmu storage folder.")
        }
        if (destinationName == "DS.zip" && storageFolderUri() == null) {
            throw IOException("Choose the phone's HybridEmu folder before importing DS.zip.")
        }

        val temporary = File(biosDirectory, ".$destinationName.importing")
        val destination = File(biosDirectory, destinationName)
        try {
            contentResolver.openInputStream(uri)?.use { input ->
                temporary.outputStream().use { output ->
                    val maxBytes = if (destinationName == "DS.zip") MAX_DS_ARCHIVE_BYTES else MAX_GBA_BIOS_BYTES
                    val buffer = ByteArray(8192)
                    var total = 0L
                    while (true) {
                        val count = input.read(buffer)
                        if (count < 0) break
                        total += count
                        if (total > maxBytes) throw IOException("$destinationName is too large.")
                        output.write(buffer, 0, count)
                    }
                }
            } ?: throw IOException("The selected file could not be opened.")

            val validationError = validate(temporary.absolutePath)
            if (validationError.isNotEmpty()) throw IOException(validationError)
            copyToPhoneFolder(temporary, destinationName)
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
        } finally {
            if (temporary.exists()) temporary.delete()
        }
        refreshBiosStatus()
        message("$destinationName imported.")
    }

    private fun copyToPhoneFolder(source: File, fileName: String) {
        val treeUri = storageFolderUri() ?: return
        val folder = DocumentFile.fromTreeUri(this, treeUri)
            ?: throw IOException("The selected HybridEmu folder is no longer available.")
        val existing = folder.findFile(fileName)
        val mimeType = if (fileName.endsWith(".zip")) "application/zip" else "application/octet-stream"
        val target = folder.createFile(mimeType, fileName)
            ?: throw IOException("Could not create $fileName in the selected phone folder.")
        if (target.name != fileName) {
            target.delete()
            throw IOException("The selected provider could not create $fileName with its exact name.")
        }
        try {
            contentResolver.openOutputStream(target.uri, "w")?.use { output ->
                source.inputStream().use { input -> input.copyTo(output) }
            } ?: throw IOException("Could not write $fileName to the selected phone folder.")
            if (existing != null && !existing.delete()) {
                target.delete()
                throw IOException("Could not replace the previous $fileName in the phone folder.")
            }
        } catch (error: Exception) {
            target.delete()
            throw error
        }
    }

    private fun storageFolderUri(): Uri? =
        preferences.getString(KEY_STORAGE_FOLDER, null)?.let(Uri::parse)

    private fun refreshBiosStatus() {
        val dsReady = isDsReady()
        val dsiReady = isDsiReady()
        val gbaReady = File(biosDirectory, "gba_bios.bin").isFile
        val folderReady = storageFolderUri() != null
        status.text = "DS: ${if (dsReady) "ready" else "required"}  •  " +
            "DSi: ${if (dsiReady) "ready" else "optional"}  •  " +
            "GBA BIOS: ${if (gbaReady) "ready" else "optional"}  •  " +
            "Folder: ${if (folderReady) "selected" else "choose HybridEmu"}"
        bootBiosButton.isEnabled = dsReady
        bootBiosButton.alpha = if (dsReady) 1.0f else 0.45f
        bootDsiButton.isEnabled = dsiReady
        bootDsiButton.alpha = if (dsiReady) 1.0f else 0.45f

        val hasCart = slot2File.isFile
        val cartName = preferences.getString(KEY_CART_NAME, "slot2.gba").orEmpty()
        cartStatus.text = if (hasCart) {
            val mb = (slot2File.length() / (1024 * 1024)).coerceAtLeast(1)
            "Slot-2 GBA Cartridge: $cartName (${mb} MiB)"
        } else {
            "Slot-2 GBA Cartridge: empty"
        }
        ejectCartButton.visibility = if (hasCart) View.VISIBLE else View.GONE
    }

    private fun text(value: String, size: Float, color: Int) =
        TextView(this).apply {
            text = value
            textSize = size
            setTextColor(color)
            setPadding(0, 8, 0, 8)
        }

    private fun section(value: String) =
        text(value, 20f, 0xFF6FE7C8.toInt()).apply { setPadding(0, 28, 0, 8) }

    private fun label(value: String) =
        text(value, 15f, Color.WHITE).apply { setPadding(0, 14, 0, 4) }

    private fun spinner(values: Array<String>) =
        Spinner(this).apply {
            adapter = ArrayAdapter(this@MainActivity, android.R.layout.simple_spinner_dropdown_item, values)
        }

    private fun button(value: String, action: () -> Unit) =
        Button(this).apply {
            text = value
            gravity = Gravity.CENTER
            setOnClickListener { action() }
        }

    private fun message(value: String) {
        Toast.makeText(this, value, Toast.LENGTH_LONG).show()
    }

    private external fun validateDsZip(path: String): String
    private external fun validateDsiZip(path: String): String
    private external fun extractDsZip(zipPath: String, outDir: String): String
    private external fun extractDsiZip(zipPath: String, outDir: String): String
    private external fun validateGbaBios(path: String): String

    companion object {
        private const val REQUEST_DS_ZIP = 10
        private const val REQUEST_GBA_BIOS = 11
        private const val REQUEST_STORAGE_FOLDER = 12
        private const val REQUEST_GBA_CART = 13
        private const val REQUEST_DSI_ZIP = 14
        private const val MAX_DS_ARCHIVE_BYTES = 2L * 1024 * 1024
        private const val MAX_DSI_ARCHIVE_BYTES = 350L * 1024 * 1024
        private const val MAX_GBA_BIOS_BYTES = 16L * 1024
        private const val MAX_GBA_CART_BYTES = 64L * 1024 * 1024
        private const val KEY_SKIN = "button_skin"
        private const val KEY_FILTER = "display_filter"
        private const val KEY_STORAGE_FOLDER = "storage_folder_uri"
        private const val KEY_CART_NAME = "slot2_cart_name"

        init {
            System.loadLibrary("hybridemu_core")
        }
    }
}
