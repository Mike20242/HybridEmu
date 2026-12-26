package com.hybridemu

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Typeface
import android.graphics.drawable.BitmapDrawable
import android.net.Uri
import android.os.Bundle
import android.provider.OpenableColumns
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import java.io.File
import java.io.IOException
import java.nio.file.AtomicMoveNotSupportedException
import java.nio.file.Files
import java.nio.file.StandardCopyOption

/** Pure Nintendo DS Library screen — displays only DS-imported ROMs with cover icons and titles. */
class LibraryActivity : Activity() {
    private lateinit var libraryCountText: TextView
    private lateinit var importRomHeaderBtn: TextView
    private lateinit var galleryContainer: LinearLayout

    private val biosDirectory by lazy { File(filesDir, "HybridEmu") }
    private val romsDirectory by lazy { File(biosDirectory, "roms") }

    private data class GameEntry(
        val file: File,
        val title: String,
        val code: String,
        val icon: Bitmap?
    )

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        buildScreen()
        UiTheme.hideSystemBars(this)
        loadGalleryAsync()
    }

    override fun onResume() {
        super.onResume()
        UiTheme.hideSystemBars(this)
        loadGalleryAsync()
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
            setPadding(pad, UiTheme.dp(this@LibraryActivity, 28), pad, UiTheme.dp(this@LibraryActivity, 32))
        }
        root.addView(content)
        setContentView(root)

        // Header: Back + DS Library title + "+ Import" button
        val header = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = UiTheme.dp(this@LibraryActivity, 20) }
        }
        val backBtn = TextView(this).apply {
            text = "‹"
            textSize = 26f
            setTextColor(UiTheme.TEXT_PRIMARY)
            gravity = Gravity.CENTER
            includeFontPadding = false
            background = UiTheme.rippleCard(this@LibraryActivity, 999f, UiTheme.SURFACE, UiTheme.BORDER, 1f)
            layoutParams = LinearLayout.LayoutParams(
                UiTheme.dp(this@LibraryActivity, 44),
                UiTheme.dp(this@LibraryActivity, 44)
            )
            contentDescription = "Back"
            setOnClickListener { finish() }
        }
        val titleCol = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
                marginStart = UiTheme.dp(this@LibraryActivity, 14)
            }
        }
        titleCol.addView(TextView(this).apply {
            text = "DS Library"
            textSize = 24f
            setTextColor(UiTheme.TEXT_PRIMARY)
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
            letterSpacing = -0.02f
        })
        libraryCountText = TextView(this).apply {
            text = "Nintendo DS ROMs"
            textSize = 13f
            setTextColor(UiTheme.TEXT_SECONDARY)
        }
        titleCol.addView(libraryCountText)

        importRomHeaderBtn = UiTheme.makeActionButton(
            context = this,
            label = "+ Import",
            fillColor = UiTheme.ACCENT,
            textColor = UiTheme.ACCENT_DARK,
            radiusDp = 999f,
            heightDp = 38,
            onClick = ::openNdsPicker
        ).apply {
            textSize = 13f
            setPadding(
                UiTheme.dp(this@LibraryActivity, 14),
                UiTheme.dp(this@LibraryActivity, 8),
                UiTheme.dp(this@LibraryActivity, 14),
                UiTheme.dp(this@LibraryActivity, 8)
            )
        }
        header.addView(backBtn)
        header.addView(titleCol)
        header.addView(importRomHeaderBtn)
        content.addView(header)

        // DS Game Gallery Grid container
        galleryContainer = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            )
        }
        content.addView(galleryContainer)
    }

    private fun openNdsPicker() {
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "*/*"
        }
        startActivityForResult(intent, REQUEST_NDS_ROM)
    }

    @Deprecated("Uses the platform document picker for broad Android compatibility.")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (resultCode != RESULT_OK || data?.data == null) return
        if (requestCode == REQUEST_NDS_ROM) {
            importNdsRomAsync(data.data!!)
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
        return "game.nds"
    }

    private fun sanitizeFileName(raw: String): String {
        val cleaned = raw.replace(Regex("[\\\\/:*?\"<>|]"), "_").trim()
        return when {
            cleaned.isEmpty() -> "game_${System.currentTimeMillis()}.nds"
            cleaned.endsWith(".nds", ignoreCase = true) -> cleaned
            else -> "$cleaned.nds"
        }
    }

    private fun importNdsRomAsync(uri: Uri) {
        val displayName = sanitizeFileName(queryDisplayName(uri))
        importRomHeaderBtn.isEnabled = false
        importRomHeaderBtn.alpha = 0.5f
        libraryCountText.text = "Importing $displayName…"

        Thread({
            try {
                if (!romsDirectory.exists() && !romsDirectory.mkdirs()) {
                    throw IOException("Could not create HybridEmu/roms/ directory.")
                }
                val temp = File(romsDirectory, ".$displayName.importing")
                val target = File(romsDirectory, displayName)
                try {
                    var total = 0L
                    contentResolver.openInputStream(uri)?.use { input ->
                        temp.outputStream().use { output ->
                            val buf = ByteArray(128 * 1024)
                            while (true) {
                                val count = input.read(buf)
                                if (count < 0) break
                                total += count
                                if (total > MAX_NDS_ROM_BYTES) {
                                    throw IOException("DS ROM exceeds 512 MiB limit.")
                                }
                                output.write(buf, 0, count)
                            }
                        }
                    } ?: throw IOException("Could not open selected DS ROM.")

                    val err = validateNdsRom(temp.absolutePath)
                    if (err.isNotEmpty()) throw IOException(err)

                    try {
                        Files.move(
                            temp.toPath(),
                            target.toPath(),
                            StandardCopyOption.ATOMIC_MOVE,
                            StandardCopyOption.REPLACE_EXISTING
                        )
                    } catch (_: AtomicMoveNotSupportedException) {
                        Files.move(temp.toPath(), target.toPath(), StandardCopyOption.REPLACE_EXISTING)
                    }
                } finally {
                    if (temp.exists()) temp.delete()
                }
                runOnUiThread {
                    importRomHeaderBtn.isEnabled = true
                    importRomHeaderBtn.alpha = 1f
                    loadGalleryAsync()
                    Toast.makeText(this, "Added $displayName to DS Library.", Toast.LENGTH_SHORT).show()
                }
            } catch (error: Exception) {
                runOnUiThread {
                    importRomHeaderBtn.isEnabled = true
                    importRomHeaderBtn.alpha = 1f
                    loadGalleryAsync()
                    Toast.makeText(this, "Import failed: ${error.message ?: "unknown error"}", Toast.LENGTH_LONG).show()
                }
            }
        }, "HybridEmu-ImportNDS").start()
    }

    private fun loadGalleryAsync() {
        Thread({
            val files = romsDirectory.listFiles()
                ?.filter { it.isFile && it.name.endsWith(".nds", ignoreCase = true) }
                ?.sortedBy { it.name.lowercase() }
                .orEmpty()

            val entries = files.map { file ->
                val pixels = IntArray(1024)
                val metaRaw = readNdsRomMeta(file.absolutePath, pixels)
                val parts = metaRaw.split('\t')
                val title = parts.getOrNull(0)?.takeIf { it.isNotBlank() } ?: file.nameWithoutExtension
                val code = parts.getOrNull(1).orEmpty()
                val hasIcon = parts.getOrNull(2) == "1"
                val icon = if (hasIcon) {
                    Bitmap.createBitmap(pixels, 32, 32, Bitmap.Config.ARGB_8888)
                } else {
                    null
                }
                GameEntry(file = file, title = title, code = code, icon = icon)
            }

            runOnUiThread {
                renderGallery(entries)
            }
        }, "HybridEmu-ScanGallery").start()
    }

    private fun renderGallery(entries: List<GameEntry>) {
        galleryContainer.removeAllViews()
        libraryCountText.text = when (entries.size) {
            0 -> "No DS games imported"
            1 -> "1 DS game"
            else -> "${entries.size} DS games"
        }

        if (entries.isEmpty()) {
            val emptyCard = LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                gravity = Gravity.CENTER
                background = UiTheme.cardDrawable(this@LibraryActivity, 22f)
                setPadding(
                    UiTheme.dp(this@LibraryActivity, 24),
                    UiTheme.dp(this@LibraryActivity, 40),
                    UiTheme.dp(this@LibraryActivity, 24),
                    UiTheme.dp(this@LibraryActivity, 36)
                )
            }
            emptyCard.addView(TextView(this).apply {
                text = "No DS Games Yet"
                textSize = 18f
                setTextColor(UiTheme.TEXT_PRIMARY)
                typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
                gravity = Gravity.CENTER
            })
            emptyCard.addView(TextView(this).apply {
                text = "Import a Nintendo DS ROM (.nds) to display its cover icon and title here."
                textSize = 13.5f
                setTextColor(UiTheme.TEXT_SECONDARY)
                gravity = Gravity.CENTER
                setLineSpacing(UiTheme.dpf(this@LibraryActivity, 2f), 1f)
                setPadding(0, UiTheme.dp(this@LibraryActivity, 8), 0, UiTheme.dp(this@LibraryActivity, 22))
            })
            emptyCard.addView(
                UiTheme.makeActionButton(
                    context = this,
                    label = "Import DS ROM (.nds)",
                    fillColor = UiTheme.ACCENT,
                    textColor = UiTheme.ACCENT_DARK,
                    heightDp = 48,
                    onClick = ::openNdsPicker
                ).apply {
                    layoutParams = LinearLayout.LayoutParams(
                        LinearLayout.LayoutParams.MATCH_PARENT,
                        LinearLayout.LayoutParams.WRAP_CONTENT
                    )
                }
            )
            galleryContainer.addView(emptyCard)
            return
        }

        val gap = UiTheme.dp(this, 12)
        for (i in entries.indices step 2) {
            val row = LinearLayout(this).apply {
                orientation = LinearLayout.HORIZONTAL
                layoutParams = LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT,
                    LinearLayout.LayoutParams.WRAP_CONTENT
                ).apply { bottomMargin = gap }
            }
            row.addView(makeGameCard(entries[i]).apply {
                layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.MATCH_PARENT, 1f).apply {
                    marginEnd = gap / 2
                }
            })
            if (i + 1 < entries.size) {
                row.addView(makeGameCard(entries[i + 1]).apply {
                    layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.MATCH_PARENT, 1f).apply {
                        marginStart = gap / 2
                    }
                })
            } else {
                row.addView(View(this).apply {
                    layoutParams = LinearLayout.LayoutParams(0, 1, 1f).apply {
                        marginStart = gap / 2
                    }
                })
            }
            galleryContainer.addView(row)
        }
    }

    private fun makeGameCard(entry: GameEntry): LinearLayout =
        LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER_HORIZONTAL
            isClickable = true
            isFocusable = true
            background = UiTheme.rippleCard(this@LibraryActivity, 20f, UiTheme.SURFACE, UiTheme.BORDER, 1f)
            setPadding(
                UiTheme.dp(this@LibraryActivity, 14),
                UiTheme.dp(this@LibraryActivity, 14),
                UiTheme.dp(this@LibraryActivity, 14),
                UiTheme.dp(this@LibraryActivity, 14)
            )
            setOnClickListener {
                Toast.makeText(
                    this@LibraryActivity,
                    "${entry.title.replace('\n', ' ')} — DS ROM booting is coming soon.",
                    Toast.LENGTH_SHORT
                ).show()
            }
            setOnLongClickListener {
                AlertDialog.Builder(this@LibraryActivity)
                    .setTitle("Remove game?")
                    .setMessage("Remove ${entry.file.name} from DS Library?")
                    .setPositiveButton("Remove") { _, _ ->
                        entry.file.delete()
                        loadGalleryAsync()
                    }
                    .setNegativeButton("Cancel", null)
                    .show()
                true
            }

            // Cover art container
            val coverBox = LinearLayout(this@LibraryActivity).apply {
                gravity = Gravity.CENTER
                background = UiTheme.cardDrawable(
                    this@LibraryActivity,
                    14f,
                    UiTheme.SURFACE_ALT,
                    UiTheme.BORDER,
                    1f
                )
                layoutParams = LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.MATCH_PARENT,
                    UiTheme.dp(this@LibraryActivity, 118)
                ).apply { bottomMargin = UiTheme.dp(this@LibraryActivity, 10) }
            }
            if (entry.icon != null) {
                val drawable = BitmapDrawable(resources, entry.icon).apply {
                    isFilterBitmap = false
                    setAntiAlias(false)
                }
                val img = ImageView(this@LibraryActivity).apply {
                    setImageDrawable(drawable)
                    scaleType = ImageView.ScaleType.FIT_CENTER
                    layoutParams = LinearLayout.LayoutParams(
                        UiTheme.dp(this@LibraryActivity, 76),
                        UiTheme.dp(this@LibraryActivity, 76)
                    )
                }
                coverBox.addView(img)
            } else {
                coverBox.addView(TextView(this@LibraryActivity).apply {
                    text = "NDS"
                    textSize = 20f
                    setTextColor(UiTheme.ACCENT)
                    typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
                    letterSpacing = 0.08f
                })
            }
            addView(coverBox)

            val cleanTitle = entry.title.lines().firstOrNull()?.trim().orEmpty()
                .ifEmpty { entry.file.nameWithoutExtension }
            addView(TextView(this@LibraryActivity).apply {
                text = cleanTitle
                textSize = 14f
                setTextColor(UiTheme.TEXT_PRIMARY)
                typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
                gravity = Gravity.CENTER
                maxLines = 2
                ellipsize = TextUtils.TruncateAt.END
            })

            if (entry.code.isNotBlank()) {
                addView(UiTheme.makePill(
                    this@LibraryActivity,
                    entry.code,
                    UiTheme.TEXT_SECONDARY,
                    UiTheme.NEUTRAL_BG,
                    UiTheme.NEUTRAL_BORDER
                ).apply {
                    textSize = 10f
                    layoutParams = LinearLayout.LayoutParams(
                        LinearLayout.LayoutParams.WRAP_CONTENT,
                        LinearLayout.LayoutParams.WRAP_CONTENT
                    ).apply { topMargin = UiTheme.dp(this@LibraryActivity, 6) }
                })
            }
        }

    private external fun validateNdsRom(path: String): String
    private external fun readNdsRomMeta(path: String, iconOut: IntArray): String

    companion object {
        const val KEY_CART_NAME = "slot2_cart_name"
        private const val REQUEST_NDS_ROM = 14
        private const val MAX_NDS_ROM_BYTES = 512L * 1024 * 1024

        init {
            System.loadLibrary("hybridemu_core")
        }
    }
}
