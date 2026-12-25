package com.hybridemu

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.SharedPreferences
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.RectF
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

    private lateinit var heroStatusPill: TextView
    private lateinit var heroSubtitle: TextView
    private lateinit var bootBiosButton: TextView
    private lateinit var setupBiosLink: TextView
    private lateinit var heroBadgeView: DualScreenIconView

    private lateinit var cartPill: TextView
    private lateinit var cartNameText: TextView
    private lateinit var insertCartButton: TextView
    private lateinit var ejectCartButton: TextView

    private lateinit var settingsSummaryText: TextView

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
            setPadding(pad, UiTheme.dp(this@MainActivity, 28), pad, UiTheme.dp(this@MainActivity, 28))
        }
        root.addView(content)
        setContentView(root)

        // Top Bar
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
            text = "Nintendo DS & GBA Emulator"
            textSize = 13.5f
            setTextColor(UiTheme.TEXT_SECONDARY)
        })
        val settingsButton = ImageButton(this).apply {
            setImageResource(R.drawable.ic_settings_gear)
            scaleType = ImageView.ScaleType.CENTER_INSIDE
            contentDescription = "Settings"
            background = UiTheme.rippleCard(
                this@MainActivity,
                999f,
                UiTheme.SURFACE,
                UiTheme.BORDER,
                1f
            )
            layoutParams = LinearLayout.LayoutParams(
                UiTheme.dp(this@MainActivity, 46),
                UiTheme.dp(this@MainActivity, 46)
            )
            setPadding(
                UiTheme.dp(this@MainActivity, 11),
                UiTheme.dp(this@MainActivity, 11),
                UiTheme.dp(this@MainActivity, 11),
                UiTheme.dp(this@MainActivity, 11)
            )
            setOnClickListener { openSettings() }
        }
        headerRow.addView(titleCol)
        headerRow.addView(settingsButton)
        content.addView(headerRow)

        // Hero Console Card
        val heroCard = makeCard(
            paddingH = 20,
            paddingV = 20,
            bottomMargin = 16
        )
        val heroTopRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        heroStatusPill = UiTheme.makePill(
            this,
            "CHECKING",
            UiTheme.TEXT_SECONDARY,
            UiTheme.NEUTRAL_BG,
            UiTheme.NEUTRAL_BORDER
        )
        heroTopRow.addView(heroStatusPill)
        heroTopRow.addView(View(this).apply {
            layoutParams = LinearLayout.LayoutParams(0, 1, 1f)
        })
        heroTopRow.addView(UiTheme.makePill(
            this,
            "DS • GBA",
            UiTheme.TEXT_SECONDARY,
            UiTheme.NEUTRAL_BG,
            UiTheme.NEUTRAL_BORDER
        ))
        heroCard.addView(heroTopRow)

        val heroMiddle = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply {
                topMargin = UiTheme.dp(this@MainActivity, 18)
                bottomMargin = UiTheme.dp(this@MainActivity, 20)
            }
        }
        heroBadgeView = DualScreenIconView(this).apply {
            layoutParams = LinearLayout.LayoutParams(
                UiTheme.dp(this@MainActivity, 68),
                UiTheme.dp(this@MainActivity, 68)
            )
        }
        val heroTextCol = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
                marginStart = UiTheme.dp(this@MainActivity, 16)
            }
        }
        heroTextCol.addView(TextView(this).apply {
            text = "Nintendo DS"
            textSize = 21f
            setTextColor(UiTheme.TEXT_PRIMARY)
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
            letterSpacing = -0.01f
        })
        heroSubtitle = TextView(this).apply {
            text = "Boot into the DS firmware menu"
            textSize = 13.5f
            setTextColor(UiTheme.TEXT_SECONDARY)
            setLineSpacing(UiTheme.dpf(this@MainActivity, 2f), 1f)
            setPadding(0, UiTheme.dp(this@MainActivity, 3), 0, 0)
        }
        heroTextCol.addView(heroSubtitle)
        heroMiddle.addView(heroBadgeView)
        heroMiddle.addView(heroTextCol)
        heroCard.addView(heroMiddle)

        bootBiosButton = UiTheme.makeActionButton(
            context = this,
            label = "Boot into BIOS",
            fillColor = UiTheme.ACCENT,
            textColor = UiTheme.ACCENT_DARK,
            heightDp = 52,
            onClick = ::bootIntoBios
        ).apply {
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            )
        }
        heroCard.addView(bootBiosButton)

        setupBiosLink = UiTheme.makeActionButton(
            context = this,
            label = "Import BIOS in Settings →",
            fillColor = UiTheme.WARN_BG,
            textColor = UiTheme.WARN,
            strokeColor = UiTheme.WARN_BORDER,
            heightDp = 44,
            onClick = ::openSettings
        ).apply {
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { topMargin = UiTheme.dp(this@MainActivity, 10) }
            visibility = View.GONE
        }
        heroCard.addView(setupBiosLink)
        content.addView(heroCard)

        // Slot-2 Cartridge Card
        val cartCard = makeCard(paddingH = 18, paddingV = 18, bottomMargin = 16)
        val cartHeader = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        cartHeader.addView(UiTheme.makeMicroLabel(this, "Slot-2 Cartridge").apply {
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
        })
        cartPill = UiTheme.makePill(
            this,
            "EMPTY",
            UiTheme.TEXT_SECONDARY,
            UiTheme.NEUTRAL_BG,
            UiTheme.NEUTRAL_BORDER
        )
        cartHeader.addView(cartPill)
        cartCard.addView(cartHeader)

        cartNameText = TextView(this).apply {
            text = "No GBA cartridge inserted"
            textSize = 16f
            setTextColor(UiTheme.TEXT_PRIMARY)
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.MIDDLE
            setPadding(0, UiTheme.dp(this@MainActivity, 10), 0, UiTheme.dp(this@MainActivity, 4))
        }
        cartCard.addView(cartNameText)

        cartCard.addView(TextView(this).apply {
            text = "Supports GBA ROMs up to 64 MiB & GBA Video. Tap \"Start GBA game.\" inside the DS menu."
            textSize = 12.5f
            setTextColor(UiTheme.TEXT_SECONDARY)
            setLineSpacing(UiTheme.dpf(this@MainActivity, 2f), 1f)
            setPadding(0, 0, 0, UiTheme.dp(this@MainActivity, 14))
        })

        val cartBtnRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        insertCartButton = UiTheme.makeActionButton(
            context = this,
            label = "Insert GBA",
            fillColor = UiTheme.ACCENT_BG,
            textColor = UiTheme.ACCENT,
            strokeColor = UiTheme.ACCENT_BORDER,
            heightDp = 46,
            onClick = { openFilePicker(REQUEST_GBA_CART) }
        ).apply {
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
        }
        ejectCartButton = UiTheme.makeActionButton(
            context = this,
            label = "Eject",
            fillColor = UiTheme.DANGER_BG,
            textColor = UiTheme.DANGER,
            strokeColor = UiTheme.DANGER_BORDER,
            heightDp = 46,
            onClick = ::ejectCartridge
        ).apply {
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { marginStart = UiTheme.dp(this@MainActivity, 10) }
            visibility = View.GONE
        }
        cartBtnRow.addView(insertCartButton)
        cartBtnRow.addView(ejectCartButton)
        cartCard.addView(cartBtnRow)
        content.addView(cartCard)

        // Library & Configuration Card
        val moreCard = makeCard(paddingH = 18, paddingV = 14, bottomMargin = 16)
        moreCard.addView(UiTheme.makeMicroLabel(this, "Library & Setup", UiTheme.TEXT_MUTED).apply {
            setPadding(0, UiTheme.dp(this@MainActivity, 4), 0, UiTheme.dp(this@MainActivity, 10))
        })

        // Import DS ROM tile (disabled / coming soon)
        val romRow = makeListRow(
            title = "Import DS ROM",
            subtitle = "DS game loading is in development",
            trailingPill = UiTheme.makePill(
                this,
                "SOON",
                UiTheme.TEXT_MUTED,
                UiTheme.NEUTRAL_BG,
                UiTheme.BORDER
            ),
            enabled = false,
            onClick = { message("ROM importing is not available yet.") }
        )
        moreCard.addView(romRow)

        moreCard.addView(View(this).apply {
            setBackgroundColor(UiTheme.BORDER)
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                UiTheme.dp(this@MainActivity, 1)
            ).apply {
                topMargin = UiTheme.dp(this@MainActivity, 10)
                bottomMargin = UiTheme.dp(this@MainActivity, 10)
            }
        })

        // Settings & BIOS tile
        val settingsRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            isClickable = true
            isFocusable = true
            background = UiTheme.rippleCard(
                this@MainActivity,
                14f,
                Color.TRANSPARENT,
                Color.TRANSPARENT,
                0f
            )
            setPadding(
                UiTheme.dp(this@MainActivity, 4),
                UiTheme.dp(this@MainActivity, 8),
                UiTheme.dp(this@MainActivity, 4),
                UiTheme.dp(this@MainActivity, 8)
            )
            setOnClickListener { openSettings() }
        }
        val settingsTextCol = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
        }
        settingsTextCol.addView(TextView(this).apply {
            text = "BIOS & Display Settings"
            textSize = 15f
            setTextColor(UiTheme.TEXT_PRIMARY)
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
        })
        settingsSummaryText = TextView(this).apply {
            text = ""
            textSize = 12.5f
            setTextColor(UiTheme.TEXT_SECONDARY)
            setPadding(0, UiTheme.dp(this@MainActivity, 2), 0, 0)
        }
        settingsTextCol.addView(settingsSummaryText)
        settingsRow.addView(settingsTextCol)
        settingsRow.addView(TextView(this).apply {
            text = "›"
            textSize = 24f
            setTextColor(UiTheme.TEXT_SECONDARY)
            setPadding(UiTheme.dp(this@MainActivity, 10), 0, UiTheme.dp(this@MainActivity, 4), 0)
        })
        moreCard.addView(settingsRow)
        content.addView(moreCard)

        // Spacer + Subtle Footer
        content.addView(View(this).apply {
            layoutParams = LinearLayout.LayoutParams(1, 0, 1f)
        })
        content.addView(TextView(this).apply {
            text = "HybridEmu  •  Nintendo DS & GBA"
            textSize = 12f
            setTextColor(UiTheme.TEXT_MUTED)
            gravity = Gravity.CENTER
            setPadding(0, UiTheme.dp(this@MainActivity, 12), 0, 0)
        })
    }

    private fun makeCard(paddingH: Int, paddingV: Int, bottomMargin: Int): LinearLayout =
        LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            background = UiTheme.cardDrawable(this@MainActivity, 22f)
            setPadding(
                UiTheme.dp(this@MainActivity, paddingH),
                UiTheme.dp(this@MainActivity, paddingV),
                UiTheme.dp(this@MainActivity, paddingH),
                UiTheme.dp(this@MainActivity, paddingV)
            )
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { this.bottomMargin = UiTheme.dp(this@MainActivity, bottomMargin) }
        }

    private fun makeListRow(
        title: String,
        subtitle: String,
        trailingPill: TextView,
        enabled: Boolean,
        onClick: () -> Unit
    ): LinearLayout =
        LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            alpha = if (enabled) 1f else 0.52f
            setPadding(
                UiTheme.dp(this@MainActivity, 4),
                UiTheme.dp(this@MainActivity, 6),
                UiTheme.dp(this@MainActivity, 4),
                UiTheme.dp(this@MainActivity, 6)
            )
            if (enabled) {
                setOnClickListener { onClick() }
            }
            val col = LinearLayout(this@MainActivity).apply {
                orientation = LinearLayout.VERTICAL
                layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
            }
            col.addView(TextView(this@MainActivity).apply {
                text = title
                textSize = 15f
                setTextColor(UiTheme.TEXT_PRIMARY)
                typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
            })
            col.addView(TextView(this@MainActivity).apply {
                text = subtitle
                textSize = 12.5f
                setTextColor(UiTheme.TEXT_SECONDARY)
                setPadding(0, UiTheme.dp(this@MainActivity, 2), 0, 0)
            })
            addView(col)
            addView(trailingPill)
        }

    private fun openSettings() {
        startActivity(Intent(this, SettingsActivity::class.java))
    }

    private fun isExtractedDsReady(): Boolean =
        File(biosDirectory, "bios7.bin").isFile &&
            File(biosDirectory, "bios9.bin").isFile &&
            File(biosDirectory, "firmware.bin").isFile

    private fun isDsReady(): Boolean =
        isExtractedDsReady() || File(biosDirectory, "DS.zip").isFile

    private fun bootIntoBios() {
        val skinChoice = preferences.getInt(SettingsActivity.KEY_SKIN, 0).coerceIn(0, 2)
        val filterChoice = preferences.getInt(SettingsActivity.KEY_FILTER, 0).coerceIn(0, 3)
        val utcOffsetSecs = TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 1000

        val dsPath = when {
            isExtractedDsReady() -> biosDirectory.absolutePath
            File(biosDirectory, "DS.zip").isFile -> File(biosDirectory, "DS.zip").absolutePath
            else -> {
                message("Import DS.zip in Settings first.")
                return
            }
        }
        val gbaBios = File(biosDirectory, "gba_bios.bin")
        val intent = Intent(this, EmulatorActivity::class.java).apply {
            putExtra(EmulatorActivity.EXTRA_DS_ZIP_PATH, dsPath)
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

    private fun ejectCartridge() {
        if (slot2File.exists()) {
            slot2File.delete()
        }
        preferences.edit().remove(KEY_CART_NAME).apply()
        refreshUi()
        message("GBA cartridge ejected.")
    }

    private fun openFilePicker(requestCode: Int) {
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "*/*"
        }
        startActivityForResult(intent, requestCode)
    }

    @Deprecated("Uses the platform document picker for broad Android compatibility.")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (resultCode != RESULT_OK || data?.data == null) return
        val uri = data.data ?: return
        try {
            if (requestCode == REQUEST_GBA_CART) {
                insertCartridgeAsync(uri)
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
        insertCartButton.alpha = 0.55f
        cartNameText.text = "Inserting $displayName…"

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
                    insertCartButton.alpha = 1f
                    refreshUi()
                    val mb = (total / (1024 * 1024)).coerceAtLeast(1)
                    message("Inserted $displayName ($mb MiB).")
                }
            } catch (error: Exception) {
                runOnUiThread {
                    insertCartButton.isEnabled = true
                    insertCartButton.alpha = 1f
                    refreshUi()
                    message("Insert failed: ${error.message ?: "unknown error"}")
                }
            }
        }, "HybridEmu-InsertCart").start()
    }

    private fun refreshUi() {
        val dsReady = isDsReady()
        val gbaBiosReady = File(biosDirectory, "gba_bios.bin").isFile

        heroBadgeView.setReady(dsReady)
        if (dsReady) {
            UiTheme.stylePill(heroStatusPill, this, "● READY", UiTheme.ACCENT, UiTheme.ACCENT_BG, UiTheme.ACCENT_BORDER)
            heroSubtitle.text = "Boot straight into the real DS firmware menu"
            bootBiosButton.isEnabled = true
            bootBiosButton.alpha = 1f
            setupBiosLink.visibility = View.GONE
        } else {
            UiTheme.stylePill(heroStatusPill, this, "● BIOS REQUIRED", UiTheme.WARN, UiTheme.WARN_BG, UiTheme.WARN_BORDER)
            heroSubtitle.text = "Import DS.zip in Settings to extract BIOS files into HybridEmu/"
            bootBiosButton.isEnabled = false
            bootBiosButton.alpha = 0.42f
            setupBiosLink.visibility = View.VISIBLE
        }

        val hasCart = slot2File.isFile
        val cartName = preferences.getString(KEY_CART_NAME, "slot2.gba").orEmpty()
        if (hasCart) {
            val mb = (slot2File.length() / (1024 * 1024)).coerceAtLeast(1)
            UiTheme.stylePill(cartPill, this, "INSERTED • ${mb} MiB", UiTheme.ACCENT, UiTheme.ACCENT_BG, UiTheme.ACCENT_BORDER)
            cartNameText.text = cartName
            ejectCartButton.visibility = View.VISIBLE
        } else {
            UiTheme.stylePill(cartPill, this, "EMPTY", UiTheme.TEXT_SECONDARY, UiTheme.NEUTRAL_BG, UiTheme.NEUTRAL_BORDER)
            cartNameText.text = "No GBA cartridge inserted"
            ejectCartButton.visibility = View.GONE
        }

        val skinLabel = when (preferences.getInt(SettingsActivity.KEY_SKIN, 0)) {
            1 -> "Neon"
            2 -> "Minimal"
            else -> "Classic"
        }
        val filterLabel = when (preferences.getInt(SettingsActivity.KEY_FILTER, 0)) {
            1 -> "Bilinear"
            2 -> "Scanlines"
            3 -> "LCD grid"
            else -> "Nearest"
        }
        val dsLabel = if (dsReady) "Ready" else "Missing"
        val gbaLabel = if (gbaBiosReady) "Ready" else "Optional"
        settingsSummaryText.text = "DS BIOS: $dsLabel  •  GBA BIOS: $gbaLabel  •  $skinLabel / $filterLabel"
    }

    private fun message(value: String) {
        Toast.makeText(this, value, Toast.LENGTH_LONG).show()
    }

    /** Lightweight stylized dual-screen DS icon drawn in code with zero bitmap assets. */
    private class DualScreenIconView(context: Context) : View(context) {
        private var ready = false
        private val bgPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = UiTheme.SURFACE_ALT }
        private val borderPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            color = UiTheme.BORDER
            strokeWidth = UiTheme.dpf(context, 1.5f)
        }
        private val screenPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = UiTheme.ACCENT_BG }
        private val hingePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = UiTheme.ACCENT }
        private val screenStroke = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = UiTheme.dpf(context, 1.5f)
            color = UiTheme.ACCENT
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

    companion object {
        private const val REQUEST_GBA_CART = 13
        private const val MAX_GBA_CART_BYTES = 64L * 1024 * 1024
        private const val KEY_CART_NAME = "slot2_cart_name"
    }
}
