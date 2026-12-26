package com.hybridemu

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.SharedPreferences
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Shader
import android.graphics.Typeface
import android.net.Uri
import android.os.Bundle
import android.provider.OpenableColumns
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.widget.ImageButton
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
import java.util.TimeZone

class MainActivity : Activity() {
    private lateinit var preferences: SharedPreferences

    // DS Mode card
    private lateinit var dsStatusPill: TextView
    private lateinit var dsSubtitle: TextView
    private lateinit var bootDsButton: TextView
    private lateinit var setupDsLink: TextView
    private lateinit var dsBadgeView: DualScreenIconView

    // Game Boy Advance (SP) card
    private lateinit var gbaStatusPill: TextView
    private lateinit var gbaSubtitle: TextView
    private lateinit var bootGbaButton: TextView
    private lateinit var setupGbaLink: TextView
    private lateinit var gbaBadgeView: GbaSpIconView

    // Slot-2 Cartridge card (manual GBA ROM insert / eject only)
    private lateinit var cartStrip: LinearLayout
    private lateinit var cartStripPill: TextView
    private lateinit var cartStripTitle: TextView
    private lateinit var ejectCartBtn: TextView

    private val biosDirectory by lazy { File(filesDir, "HybridEmu") }
    private val slot2File by lazy { File(biosDirectory, "slot2.gba") }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        preferences = getSharedPreferences(SettingsActivity.PREFS_NAME, MODE_PRIVATE)
        buildScreen()
        UiTheme.hideSystemBars(this)
        refreshUi()
    }

    override fun onResume() {
        super.onResume()
        UiTheme.hideSystemBars(this)
        refreshUi()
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
            setPadding(pad, UiTheme.dp(this@MainActivity, 28), pad, UiTheme.dp(this@MainActivity, 24))
        }
        root.addView(content)
        setContentView(root)

        // Top Bar: Title + DS Library (Folder) + Settings (Gear)
        val headerRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = UiTheme.dp(this@MainActivity, 22) }
        }
        val titleCol = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
        }
        titleCol.addView(TextView(this).apply {
            text = "HybridEmu"
            textSize = 28f
            setTextColor(UiTheme.TEXT_PRIMARY)
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
            letterSpacing = -0.025f
        })
        titleCol.addView(TextView(this).apply {
            text = "Nintendo DS & Game Boy Advance"
            textSize = 13f
            setTextColor(UiTheme.TEXT_SECONDARY)
        })

        val libraryButton = makeHeaderIconButton(R.drawable.ic_folder, "DS Library") { openLibrary() }
        val settingsButton = makeHeaderIconButton(R.drawable.ic_settings_gear, "Settings") { openSettings() }.apply {
            (layoutParams as LinearLayout.LayoutParams).marginStart = UiTheme.dp(this@MainActivity, 10)
        }
        headerRow.addView(titleCol)
        headerRow.addView(libraryButton)
        headerRow.addView(settingsButton)
        content.addView(headerRow)

        // 1. DS Mode Card (with R4 Slot-1 indicator)
        val dsCard = makeCard(UiTheme.SURFACE, UiTheme.BORDER, 16)
        val dsTopRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        dsStatusPill = UiTheme.makePill(this, "CHECKING", UiTheme.TEXT_SECONDARY, UiTheme.NEUTRAL_BG, UiTheme.NEUTRAL_BORDER)
        dsTopRow.addView(dsStatusPill)
        dsTopRow.addView(View(this).apply { layoutParams = LinearLayout.LayoutParams(0, 1, 1f) })
        dsTopRow.addView(
            UiTheme.makePill(
                this,
                "R4 CARD",
                UiTheme.WARN,
                UiTheme.WARN_BG,
                UiTheme.WARN_BORDER
            ).apply {
                layoutParams = LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.WRAP_CONTENT,
                    LinearLayout.LayoutParams.WRAP_CONTENT
                ).apply { marginEnd = UiTheme.dp(this@MainActivity, 6) }
            }
        )
        dsTopRow.addView(UiTheme.makePill(this, "DS MODE", UiTheme.TEXT_SECONDARY, UiTheme.NEUTRAL_BG, UiTheme.NEUTRAL_BORDER))
        dsCard.addView(dsTopRow)

        val dsMid = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply {
                topMargin = UiTheme.dp(this@MainActivity, 16)
                bottomMargin = UiTheme.dp(this@MainActivity, 18)
            }
        }
        dsBadgeView = DualScreenIconView(this).apply {
            layoutParams = LinearLayout.LayoutParams(
                UiTheme.dp(this@MainActivity, 66),
                UiTheme.dp(this@MainActivity, 66)
            )
        }
        val dsTextCol = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
                marginStart = UiTheme.dp(this@MainActivity, 16)
            }
        }
        dsTextCol.addView(TextView(this).apply {
            text = "DS Mode"
            textSize = 20f
            setTextColor(UiTheme.TEXT_PRIMARY)
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
            letterSpacing = -0.01f
        })
        dsSubtitle = TextView(this).apply {
            text = "Boot into DS Mode with the R4 Card inserted"
            textSize = 13f
            setTextColor(UiTheme.TEXT_SECONDARY)
            setLineSpacing(UiTheme.dpf(this@MainActivity, 2f), 1f)
            setPadding(0, UiTheme.dp(this@MainActivity, 3), 0, 0)
        }
        dsTextCol.addView(dsSubtitle)
        dsMid.addView(dsBadgeView)
        dsMid.addView(dsTextCol)
        dsCard.addView(dsMid)

        bootDsButton = UiTheme.makeActionButton(
            context = this,
            label = "Boot into BIOS",
            fillColor = UiTheme.ACCENT,
            textColor = UiTheme.ACCENT_DARK,
            heightDp = 50,
            onClick = ::bootIntoDsMode
        ).apply {
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            )
        }
        dsCard.addView(bootDsButton)

        setupDsLink = UiTheme.makeActionButton(
            context = this,
            label = "Import DS.zip in Settings →",
            fillColor = UiTheme.WARN_BG,
            textColor = UiTheme.WARN,
            strokeColor = UiTheme.WARN_BORDER,
            heightDp = 42,
            onClick = ::openSettings
        ).apply {
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { topMargin = UiTheme.dp(this@MainActivity, 10) }
            visibility = View.GONE
        }
        dsCard.addView(setupDsLink)
        content.addView(dsCard)

        // 2. Game Boy Advance (SP) Card — Cobalt Blue theme matching the GBA SP photo
        val gbaCardBg = Color.parseColor("#112042")
        val gbaCardBorder = Color.parseColor("#284FA0")
        val gbaCard = makeCard(gbaCardBg, gbaCardBorder, 16)
        val gbaTopRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        gbaStatusPill = UiTheme.makePill(this, "CHECKING", UiTheme.TEXT_SECONDARY, UiTheme.NEUTRAL_BG, UiTheme.NEUTRAL_BORDER)
        gbaTopRow.addView(gbaStatusPill)
        gbaTopRow.addView(View(this).apply { layoutParams = LinearLayout.LayoutParams(0, 1, 1f) })
        gbaTopRow.addView(UiTheme.makePill(
            this,
            "GBA SP",
            Color.parseColor("#9CC0FF"),
            Color.parseColor("#1A3570"),
            Color.parseColor("#3565C7")
        ))
        gbaCard.addView(gbaTopRow)

        val gbaMid = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply {
                topMargin = UiTheme.dp(this@MainActivity, 16)
                bottomMargin = UiTheme.dp(this@MainActivity, 18)
            }
        }
        gbaBadgeView = GbaSpIconView(this).apply {
            layoutParams = LinearLayout.LayoutParams(
                UiTheme.dp(this@MainActivity, 66),
                UiTheme.dp(this@MainActivity, 66)
            )
        }
        val gbaTextCol = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
                marginStart = UiTheme.dp(this@MainActivity, 16)
            }
        }
        gbaTextCol.addView(TextView(this).apply {
            text = "Game Boy Advance"
            textSize = 20f
            setTextColor(UiTheme.TEXT_PRIMARY)
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
            letterSpacing = -0.01f
        })
        gbaSubtitle = TextView(this).apply {
            text = "Boot into the GBA BIOS inside a Cobalt Blue SP shell"
            textSize = 13f
            setTextColor(Color.parseColor("#A8BBE0"))
            setLineSpacing(UiTheme.dpf(this@MainActivity, 2f), 1f)
            setPadding(0, UiTheme.dp(this@MainActivity, 3), 0, 0)
        }
        gbaTextCol.addView(gbaSubtitle)
        gbaMid.addView(gbaBadgeView)
        gbaMid.addView(gbaTextCol)
        gbaCard.addView(gbaMid)

        bootGbaButton = UiTheme.makeActionButton(
            context = this,
            label = "Boot into BIOS",
            fillColor = Color.parseColor("#2B63D9"),
            textColor = Color.WHITE,
            heightDp = 50,
            onClick = ::bootIntoGbaBios
        ).apply {
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            )
        }
        gbaCard.addView(bootGbaButton)

        setupGbaLink = UiTheme.makeActionButton(
            context = this,
            label = "Import gba_bios.bin in Settings →",
            fillColor = UiTheme.WARN_BG,
            textColor = UiTheme.WARN,
            strokeColor = UiTheme.WARN_BORDER,
            heightDp = 42,
            onClick = ::openSettings
        ).apply {
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { topMargin = UiTheme.dp(this@MainActivity, 10) }
            visibility = View.GONE
        }
        gbaCard.addView(setupGbaLink)
        content.addView(gbaCard)

        // 3. Slot-2 Cartridge section — tapping opens the GBA ROM picker directly
        cartStrip = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            isClickable = true
            isFocusable = true
            background = UiTheme.rippleCard(this@MainActivity, 18f, UiTheme.SURFACE, UiTheme.BORDER, 1f)
            setPadding(
                UiTheme.dp(this@MainActivity, 16),
                UiTheme.dp(this@MainActivity, 14),
                UiTheme.dp(this@MainActivity, 14),
                UiTheme.dp(this@MainActivity, 14)
            )
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            )
            setOnClickListener { openGbaPicker() }
        }
        val stripTextCol = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
                marginEnd = UiTheme.dp(this@MainActivity, 10)
            }
        }
        stripTextCol.addView(UiTheme.makeMicroLabel(this, "Slot-2 Cartridge", UiTheme.TEXT_MUTED))
        cartStripTitle = TextView(this).apply {
            text = "Tap to insert a GBA ROM"
            textSize = 14f
            setTextColor(UiTheme.TEXT_PRIMARY)
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.MIDDLE
            setPadding(0, UiTheme.dp(this@MainActivity, 2), 0, 0)
        }
        stripTextCol.addView(cartStripTitle)
        cartStripPill = UiTheme.makePill(this, "EMPTY", UiTheme.TEXT_SECONDARY, UiTheme.NEUTRAL_BG, UiTheme.NEUTRAL_BORDER)
        ejectCartBtn = UiTheme.makeActionButton(
            context = this,
            label = "Eject",
            fillColor = UiTheme.DANGER_BG,
            textColor = UiTheme.DANGER,
            strokeColor = UiTheme.DANGER_BORDER,
            radiusDp = 999f,
            heightDp = 32,
            onClick = ::ejectCartridge
        ).apply {
            textSize = 11.5f
            setPadding(
                UiTheme.dp(this@MainActivity, 12),
                UiTheme.dp(this@MainActivity, 4),
                UiTheme.dp(this@MainActivity, 12),
                UiTheme.dp(this@MainActivity, 4)
            )
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { marginStart = UiTheme.dp(this@MainActivity, 8) }
            visibility = View.GONE
        }
        cartStrip.addView(stripTextCol)
        cartStrip.addView(cartStripPill)
        cartStrip.addView(ejectCartBtn)
        content.addView(cartStrip)

        // Spacer + Footer
        content.addView(View(this).apply { layoutParams = LinearLayout.LayoutParams(1, 0, 1f) })
        content.addView(TextView(this).apply {
            text = "HybridEmu  •  DS Mode & Game Boy Advance"
            textSize = 12f
            setTextColor(UiTheme.TEXT_MUTED)
            gravity = Gravity.CENTER
            setPadding(0, UiTheme.dp(this@MainActivity, 16), 0, 0)
        })
    }

    private fun makeHeaderIconButton(iconRes: Int, description: String, onClick: () -> Unit): ImageButton =
        ImageButton(this).apply {
            setImageResource(iconRes)
            scaleType = ImageView.ScaleType.CENTER_INSIDE
            contentDescription = description
            background = UiTheme.rippleCard(this@MainActivity, 999f, UiTheme.SURFACE, UiTheme.BORDER, 1f)
            layoutParams = LinearLayout.LayoutParams(
                UiTheme.dp(this@MainActivity, 46),
                UiTheme.dp(this@MainActivity, 46)
            )
            val p = UiTheme.dp(this@MainActivity, 11)
            setPadding(p, p, p, p)
            setOnClickListener { onClick() }
        }

    private fun makeCard(fillColor: Int, strokeColor: Int, bottomMargin: Int): LinearLayout =
        LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            background = UiTheme.cardDrawable(this@MainActivity, 22f, fillColor, strokeColor, 1f)
            setPadding(
                UiTheme.dp(this@MainActivity, 20),
                UiTheme.dp(this@MainActivity, 18),
                UiTheme.dp(this@MainActivity, 20),
                UiTheme.dp(this@MainActivity, 20)
            )
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { this.bottomMargin = UiTheme.dp(this@MainActivity, bottomMargin) }
        }

    private fun openLibrary() {
        startActivity(Intent(this, LibraryActivity::class.java))
    }

    private fun openSettings() {
        startActivity(Intent(this, SettingsActivity::class.java))
    }

    private fun openGbaPicker() {
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "*/*"
        }
        startActivityForResult(intent, REQUEST_GBA_CART)
    }

    @Deprecated("Uses the platform document picker for broad Android compatibility.")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (resultCode != RESULT_OK || data?.data == null) return
        if (requestCode == REQUEST_GBA_CART) {
            insertCartridgeAsync(data.data!!)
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
        cartStrip.isEnabled = false
        cartStrip.alpha = 0.65f
        cartStripTitle.text = "Inserting $displayName…"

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
                preferences.edit().putString(LibraryActivity.KEY_CART_NAME, displayName).apply()
                runOnUiThread {
                    cartStrip.isEnabled = true
                    cartStrip.alpha = 1f
                    refreshUi()
                    val mb = (total / (1024 * 1024)).coerceAtLeast(1)
                    Toast.makeText(this, "Inserted $displayName ($mb MiB).", Toast.LENGTH_LONG).show()
                }
            } catch (error: Exception) {
                runOnUiThread {
                    cartStrip.isEnabled = true
                    cartStrip.alpha = 1f
                    refreshUi()
                    Toast.makeText(this, "Insert failed: ${error.message ?: "unknown error"}", Toast.LENGTH_LONG).show()
                }
            }
        }, "HybridEmu-InsertCart").start()
    }

    private fun ejectCartridge() {
        if (slot2File.exists()) slot2File.delete()
        preferences.edit().remove(LibraryActivity.KEY_CART_NAME).apply()
        refreshUi()
        Toast.makeText(this, "GBA cartridge ejected.", Toast.LENGTH_SHORT).show()
    }

    private fun isExtractedDsReady(): Boolean =
        File(biosDirectory, "bios7.bin").isFile &&
            File(biosDirectory, "bios9.bin").isFile &&
            File(biosDirectory, "firmware.bin").isFile

    private fun isDsReady(): Boolean =
        isExtractedDsReady() || File(biosDirectory, "DS.zip").isFile

    private fun isGbaBiosReady(): Boolean =
        File(biosDirectory, "gba_bios.bin").isFile

    private fun bootIntoDsMode() {
        val skinChoice = preferences.getInt(SettingsActivity.KEY_SKIN, 0).coerceIn(0, 2)
        val filterChoice = preferences.getInt(SettingsActivity.KEY_FILTER, 0).coerceIn(0, 3)
        val utcOffsetSecs = TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 1000

        val dsPath = when {
            isExtractedDsReady() -> biosDirectory.absolutePath
            File(biosDirectory, "DS.zip").isFile -> File(biosDirectory, "DS.zip").absolutePath
            else -> {
                Toast.makeText(this, "Import DS.zip in Settings first.", Toast.LENGTH_LONG).show()
                return
            }
        }
        val gbaBios = File(biosDirectory, "gba_bios.bin")
        val intent = Intent(this, EmulatorActivity::class.java).apply {
            putExtra(EmulatorActivity.EXTRA_DS_ZIP_PATH, dsPath)
            putExtra(EmulatorActivity.EXTRA_STANDALONE_GBA, false)
            putExtra(
                EmulatorActivity.EXTRA_GBA_BIOS_PATH,
                if (gbaBios.isFile) gbaBios.absolutePath else ""
            )
            putExtra(
                EmulatorActivity.EXTRA_GBA_CART_PATH,
                if (slot2File.isFile) slot2File.absolutePath else ""
            )
            putExtra(EmulatorActivity.EXTRA_UTC_OFFSET_SECS, utcOffsetSecs)
            putExtra(EmulatorActivity.EXTRA_DISPLAY_FILTER, filterChoice)
            putExtra(EmulatorActivity.EXTRA_BUTTON_SKIN, skinChoice)
        }
        startActivity(intent)
    }

    private fun bootIntoGbaBios() {
        val gbaBios = File(biosDirectory, "gba_bios.bin")
        if (!gbaBios.isFile) {
            Toast.makeText(this, "Import gba_bios.bin in Settings first.", Toast.LENGTH_LONG).show()
            return
        }
        val skinChoice = preferences.getInt(SettingsActivity.KEY_SKIN, 0).coerceIn(0, 2)
        val filterChoice = preferences.getInt(SettingsActivity.KEY_FILTER, 0).coerceIn(0, 3)
        val intent = Intent(this, EmulatorActivity::class.java).apply {
            putExtra(EmulatorActivity.EXTRA_STANDALONE_GBA, true)
            putExtra(EmulatorActivity.EXTRA_GBA_BIOS_PATH, gbaBios.absolutePath)
            putExtra(
                EmulatorActivity.EXTRA_GBA_CART_PATH,
                if (slot2File.isFile) slot2File.absolutePath else ""
            )
            putExtra(EmulatorActivity.EXTRA_DISPLAY_FILTER, filterChoice)
            putExtra(EmulatorActivity.EXTRA_BUTTON_SKIN, skinChoice)
        }
        startActivity(intent)
    }

    private fun refreshUi() {
        val dsReady = isDsReady()
        dsBadgeView.setReady(dsReady)
        if (dsReady) {
            UiTheme.stylePill(dsStatusPill, this, "● READY", UiTheme.ACCENT, UiTheme.ACCENT_BG, UiTheme.ACCENT_BORDER)
            dsSubtitle.text = "Boot into DS Mode with the R4 Card inserted"
            bootDsButton.isEnabled = true
            bootDsButton.alpha = 1f
            setupDsLink.visibility = View.GONE
        } else {
            UiTheme.stylePill(dsStatusPill, this, "● BIOS REQUIRED", UiTheme.WARN, UiTheme.WARN_BG, UiTheme.WARN_BORDER)
            dsSubtitle.text = "Import DS.zip in Settings to extract BIOS files into HybridEmu/"
            bootDsButton.isEnabled = false
            bootDsButton.alpha = 0.42f
            setupDsLink.visibility = View.VISIBLE
        }

        val gbaReady = isGbaBiosReady()
        gbaBadgeView.setReady(gbaReady)
        if (gbaReady) {
            UiTheme.stylePill(
                gbaStatusPill,
                this,
                "● READY",
                Color.parseColor("#9CC0FF"),
                Color.parseColor("#1A3570"),
                Color.parseColor("#3565C7")
            )
            gbaSubtitle.text = if (slot2File.isFile) {
                "Boots GBA BIOS into your inserted cartridge"
            } else {
                "Boots into the Cobalt Blue GBA SP BIOS screen"
            }
            bootGbaButton.isEnabled = true
            bootGbaButton.alpha = 1f
            setupGbaLink.visibility = View.GONE
        } else {
            UiTheme.stylePill(gbaStatusPill, this, "● BIOS REQUIRED", UiTheme.WARN, UiTheme.WARN_BG, UiTheme.WARN_BORDER)
            gbaSubtitle.text = "Import 16 KiB gba_bios.bin in Settings to boot GBA SP"
            bootGbaButton.isEnabled = false
            bootGbaButton.alpha = 0.42f
            setupGbaLink.visibility = View.VISIBLE
        }

        val hasCart = slot2File.isFile
        if (hasCart) {
            val mb = (slot2File.length() / (1024 * 1024)).coerceAtLeast(1)
            val cartName = preferences.getString(LibraryActivity.KEY_CART_NAME, "slot2.gba").orEmpty()
            cartStripTitle.text = cartName
            UiTheme.stylePill(cartStripPill, this, "${mb} MiB", UiTheme.ACCENT, UiTheme.ACCENT_BG, UiTheme.ACCENT_BORDER)
            ejectCartBtn.visibility = View.VISIBLE
        } else {
            cartStripTitle.text = "Tap to insert a GBA ROM"
            UiTheme.stylePill(cartStripPill, this, "EMPTY", UiTheme.TEXT_SECONDARY, UiTheme.NEUTRAL_BG, UiTheme.NEUTRAL_BORDER)
            ejectCartBtn.visibility = View.GONE
        }
    }

    /** Lightweight stylized dual-screen DS icon drawn in code. */
    private class DualScreenIconView(context: Context) : View(context) {
        private var ready = false
        private val bgPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = UiTheme.SURFACE_ALT }
        private val borderPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            color = UiTheme.BORDER
            strokeWidth = UiTheme.dpf(context, 1.5f)
        }
        private val screenPaint = Paint(Paint.ANTI_ALIAS_FLAG)
        private val hingePaint = Paint(Paint.ANTI_ALIAS_FLAG)
        private val screenStroke = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = UiTheme.dpf(context, 1.5f)
        }
        private val rect = RectF()

        fun setReady(isReady: Boolean) {
            if (ready != isReady) {
                ready = isReady
                invalidate()
            }
        }

        override fun onDraw(canvas: Canvas) {
            val w = width.toFloat()
            val h = height.toFloat()
            val r = UiTheme.dpf(context, 16f)
            rect.set(1f, 1f, w - 1f, h - 1f)
            canvas.drawRoundRect(rect, r, r, bgPaint)
            canvas.drawRoundRect(rect, r, r, borderPaint)

            val accent = if (ready) UiTheme.ACCENT else UiTheme.WARN
            val fill = if (ready) UiTheme.ACCENT_BG else UiTheme.WARN_BG
            screenPaint.color = fill
            screenStroke.color = accent
            hingePaint.color = accent

            val scrW = w * 0.50f
            val scrH = h * 0.27f
            val left = (w - scrW) * 0.5f
            val topY = h * 0.18f
            val botY = h * 0.55f
            val sr = UiTheme.dpf(context, 4f)

            rect.set(left, topY, left + scrW, topY + scrH)
            canvas.drawRoundRect(rect, sr, sr, screenPaint)
            canvas.drawRoundRect(rect, sr, sr, screenStroke)

            val hingeH = UiTheme.dpf(context, 2.5f)
            val hingeY = (topY + scrH + botY) * 0.5f
            rect.set(left - w * 0.04f, hingeY - hingeH * 0.5f, left + scrW + w * 0.04f, hingeY + hingeH * 0.5f)
            canvas.drawRoundRect(rect, hingeH, hingeH, hingePaint)

            rect.set(left, botY, left + scrW, botY + scrH)
            canvas.drawRoundRect(rect, sr, sr, screenPaint)
            canvas.drawRoundRect(rect, sr, sr, screenStroke)
        }
    }

    /** Stylized Cobalt Blue Game Boy Advance SP clamshell icon matching the reference photo. */
    private class GbaSpIconView(context: Context) : View(context) {
        private var ready = false
        private val bgPaint = Paint(Paint.ANTI_ALIAS_FLAG)
        private val borderPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            color = Color.parseColor("#3565C7")
            strokeWidth = UiTheme.dpf(context, 1.5f)
        }
        private val bezelPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.rgb(24, 27, 32) }
        private val lcdPaint = Paint(Paint.ANTI_ALIAS_FLAG)
        private val hingePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.rgb(18, 48, 128) }
        private val greyPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.rgb(112, 118, 128) }
        private val rect = RectF()

        fun setReady(isReady: Boolean) {
            if (ready != isReady) {
                ready = isReady
                invalidate()
            }
        }

        override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
            super.onSizeChanged(w, h, oldw, oldh)
            bgPaint.shader = LinearGradient(
                0f, 0f, w.toFloat(), h.toFloat(),
                intArrayOf(Color.rgb(52, 108, 214), Color.rgb(24, 62, 154)),
                null,
                Shader.TileMode.CLAMP
            )
        }

        override fun onDraw(canvas: Canvas) {
            val w = width.toFloat()
            val h = height.toFloat()
            val r = UiTheme.dpf(context, 16f)
            rect.set(1f, 1f, w - 1f, h - 1f)
            canvas.drawRoundRect(rect, r, r, bgPaint)
            canvas.drawRoundRect(rect, r, r, borderPaint)

            // Upper screen bezel + 3:2 inner screen
            val bw = w * 0.62f
            val bh = h * 0.36f
            val bl = (w - bw) * 0.5f
            val bt = h * 0.14f
            rect.set(bl, bt, bl + bw, bt + bh)
            canvas.drawRoundRect(rect, UiTheme.dpf(context, 4f), UiTheme.dpf(context, 4f), bezelPaint)

            lcdPaint.color = if (ready) Color.parseColor("#6EA4FF") else Color.parseColor("#384152")
            val pad = UiTheme.dpf(context, 3f)
            rect.set(bl + pad, bt + pad, bl + bw - pad, bt + bh - pad * 1.4f)
            canvas.drawRect(rect, lcdPaint)

            // Hinge line
            val hy = h * 0.555f
            rect.set(w * 0.14f, hy - 2f, w * 0.86f, hy + 2f)
            canvas.drawRoundRect(rect, 2f, 2f, hingePaint)

            // Lower deck D-Pad (left), brightness dot (top center), B/A dots (right)
            val dpadCx = w * 0.30f
            val dpadCy = h * 0.72f
            val arm = w * 0.085f
            val th = w * 0.052f
            rect.set(dpadCx - th * 0.5f, dpadCy - arm, dpadCx + th * 0.5f, dpadCy + arm)
            canvas.drawRoundRect(rect, 2f, 2f, greyPaint)
            rect.set(dpadCx - arm, dpadCy - th * 0.5f, dpadCx + arm, dpadCy + th * 0.5f)
            canvas.drawRoundRect(rect, 2f, 2f, greyPaint)

            canvas.drawCircle(w * 0.50f, h * 0.64f, w * 0.028f, greyPaint)
            canvas.drawCircle(w * 0.65f, h * 0.74f, w * 0.044f, greyPaint)
            canvas.drawCircle(w * 0.76f, h * 0.69f, w * 0.044f, greyPaint)
        }
    }

    companion object {
        private const val REQUEST_GBA_CART = 13
        private const val MAX_GBA_CART_BYTES = 64L * 1024 * 1024
    }
}
