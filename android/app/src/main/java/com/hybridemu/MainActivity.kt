package com.hybridemu

import android.app.Activity
import android.app.AlertDialog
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

    // Slot-1 DS Cartridge card
    private lateinit var slot1Card: LinearLayout
    private lateinit var slot1Pill: TextView
    private lateinit var slot1Title: TextView
    private lateinit var slot1PlayBtn: TextView
    private lateinit var slot1EjectBtn: TextView

    // Slot-2 Cartridge card (Empty / GBA Game / Memory Pak / Rumble Pak)
    private lateinit var slot2Card: LinearLayout
    private lateinit var slot2Pill: TextView
    private lateinit var slot2Title: TextView
    private lateinit var slot2ActionBtn: TextView

    private val biosDirectory by lazy { File(filesDir, "HybridEmu") }
    private val slot1File by lazy { File(biosDirectory, "slot1.nds") }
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

        // Top Bar: Title + Settings (Gear)
        val headerRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = UiTheme.dp(this@MainActivity, 20) }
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
        headerRow.addView(titleCol)
        headerRow.addView(makeHeaderIconButton(R.drawable.ic_settings_gear, "Settings") { openSettings() })
        content.addView(headerRow)

        // 1. DS Mode Card
        val dsCard = makeCard(UiTheme.SURFACE, UiTheme.BORDER, 14)
        val dsTopRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        dsStatusPill = UiTheme.makePill(this, "CHECKING", UiTheme.TEXT_SECONDARY, UiTheme.NEUTRAL_BG, UiTheme.NEUTRAL_BORDER)
        dsTopRow.addView(dsStatusPill)
        dsTopRow.addView(View(this).apply { layoutParams = LinearLayout.LayoutParams(0, 1, 1f) })
        dsTopRow.addView(UiTheme.makePill(this, "DS MODE", UiTheme.TEXT_SECONDARY, UiTheme.NEUTRAL_BG, UiTheme.NEUTRAL_BORDER))
        dsCard.addView(dsTopRow)

        val dsMid = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply {
                topMargin = UiTheme.dp(this@MainActivity, 14)
                bottomMargin = UiTheme.dp(this@MainActivity, 16)
            }
        }
        dsBadgeView = DualScreenIconView(this).apply {
            layoutParams = LinearLayout.LayoutParams(
                UiTheme.dp(this@MainActivity, 62),
                UiTheme.dp(this@MainActivity, 62)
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
            text = "Boot into the Nintendo DS firmware menu"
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
            heightDp = 48,
            onClick = { bootIntoDsMode(directSlot1 = false) }
        ).apply {
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            )
        }
        dsCard.addView(bootDsButton)

        setupDsLink = UiTheme.makeActionButton(
            context = this,
            label = "Select HybridEmu folder in Settings →",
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
        val gbaCard = makeCard(gbaCardBg, gbaCardBorder, 14)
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
                topMargin = UiTheme.dp(this@MainActivity, 14)
                bottomMargin = UiTheme.dp(this@MainActivity, 16)
            }
        }
        gbaBadgeView = GbaSpIconView(this).apply {
            layoutParams = LinearLayout.LayoutParams(
                UiTheme.dp(this@MainActivity, 62),
                UiTheme.dp(this@MainActivity, 62)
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
            heightDp = 48,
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
            label = "Select HybridEmu folder in Settings →",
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

        // 3. Slot-1 DS Cartridge Card
        slot1Card = makeSlotCard(bottomMarginDp = 12) { openNdsPicker() }
        val s1TextCol = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
                marginEnd = UiTheme.dp(this@MainActivity, 8)
            }
        }
        s1TextCol.addView(UiTheme.makeMicroLabel(this, "Slot-1 DS Cartridge", UiTheme.ACCENT))
        slot1Title = TextView(this).apply {
            text = "Tap to insert a DS ROM (.nds)"
            textSize = 14f
            setTextColor(UiTheme.TEXT_PRIMARY)
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.MIDDLE
            setPadding(0, UiTheme.dp(this@MainActivity, 2), 0, 0)
        }
        s1TextCol.addView(slot1Title)
        slot1Pill = UiTheme.makePill(this, "EMPTY", UiTheme.TEXT_SECONDARY, UiTheme.NEUTRAL_BG, UiTheme.NEUTRAL_BORDER)
        slot1PlayBtn = makeChipActionButton("Play", UiTheme.ACCENT_BG, UiTheme.ACCENT, UiTheme.ACCENT_BORDER) {
            bootIntoDsMode(directSlot1 = true)
        }
        slot1EjectBtn = makeChipActionButton("Eject", UiTheme.DANGER_BG, UiTheme.DANGER, UiTheme.DANGER_BORDER) {
            ejectSlot1()
        }
        slot1Card.addView(s1TextCol)
        slot1Card.addView(slot1Pill)
        slot1Card.addView(slot1PlayBtn)
        slot1Card.addView(slot1EjectBtn)
        content.addView(slot1Card)

        // 4. Slot-2 Cartridge Card (multi-option selector: Empty / GBA Game / Memory Pak / Rumble Pak)
        slot2Card = makeSlotCard(bottomMarginDp = 0) { showSlot2Selector() }
        val s2TextCol = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f).apply {
                marginEnd = UiTheme.dp(this@MainActivity, 8)
            }
        }
        s2TextCol.addView(UiTheme.makeMicroLabel(this, "Slot-2 Cartridge", UiTheme.TEXT_MUTED))
        slot2Title = TextView(this).apply {
            text = "Empty — tap to choose accessory"
            textSize = 14f
            setTextColor(UiTheme.TEXT_PRIMARY)
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.MIDDLE
            setPadding(0, UiTheme.dp(this@MainActivity, 2), 0, 0)
        }
        s2TextCol.addView(slot2Title)
        slot2Pill = UiTheme.makePill(this, "EMPTY", UiTheme.TEXT_SECONDARY, UiTheme.NEUTRAL_BG, UiTheme.NEUTRAL_BORDER)
        slot2ActionBtn = makeChipActionButton("Eject", UiTheme.DANGER_BG, UiTheme.DANGER, UiTheme.DANGER_BORDER) {
            clearSlot2()
        }
        slot2Card.addView(s2TextCol)
        slot2Card.addView(slot2Pill)
        slot2Card.addView(slot2ActionBtn)
        content.addView(slot2Card)
    }

    private fun makeSlotCard(bottomMarginDp: Int, onClick: () -> Unit): LinearLayout =
        LinearLayout(this).apply {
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
            ).apply { bottomMargin = UiTheme.dp(this@MainActivity, bottomMarginDp) }
            setOnClickListener { onClick() }
        }

    private fun makeChipActionButton(
        label: String,
        fillColor: Int,
        textColor: Int,
        strokeColor: Int,
        onClick: () -> Unit
    ): TextView =
        UiTheme.makeActionButton(
            context = this,
            label = label,
            fillColor = fillColor,
            textColor = textColor,
            strokeColor = strokeColor,
            radiusDp = 999f,
            heightDp = 32,
            onClick = onClick
        ).apply {
            textSize = 11.5f
            setPadding(
                UiTheme.dp(this@MainActivity, 11),
                UiTheme.dp(this@MainActivity, 4),
                UiTheme.dp(this@MainActivity, 11),
                UiTheme.dp(this@MainActivity, 4)
            )
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { marginStart = UiTheme.dp(this@MainActivity, 6) }
            visibility = View.GONE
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
                UiTheme.dp(this@MainActivity, 18)
            )
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { this.bottomMargin = UiTheme.dp(this@MainActivity, bottomMargin) }
        }

    private fun openSettings() {
        startActivity(Intent(this, SettingsActivity::class.java))
    }

    private fun showSlot2Selector() {
        val options = arrayOf(
            "Empty",
            "GBA Game (Insert ROM…)",
            "DS Memory Expansion Pak (8 MiB)",
            "DS Rumble Pak"
        )
        val current = slot2Mode()
        AlertDialog.Builder(this)
            .setTitle("Slot-2 Cartridge")
            .setSingleChoiceItems(options, current) { dialog, which ->
                dialog.dismiss()
                when (which) {
                    SLOT2_EMPTY -> {
                        clearSlot2()
                        Toast.makeText(this, "Slot-2 set to Empty.", Toast.LENGTH_SHORT).show()
                    }
                    SLOT2_GBA -> {
                        // Always let the user manually pick the GBA cartridge ROM.
                        openGbaPicker()
                    }
                    SLOT2_MEMORY_PAK -> {
                        preferences.edit().putInt(KEY_SLOT2_MODE, SLOT2_MEMORY_PAK).apply()
                        refreshUi()
                        Toast.makeText(this, "Inserted 8 MiB Memory Expansion Pak.", Toast.LENGTH_SHORT).show()
                    }
                    SLOT2_RUMBLE_PAK -> {
                        preferences.edit().putInt(KEY_SLOT2_MODE, SLOT2_RUMBLE_PAK).apply()
                        refreshUi()
                        Toast.makeText(this, "Inserted DS Rumble Pak.", Toast.LENGTH_SHORT).show()
                    }
                }
            }
            .setNegativeButton("Cancel", null)
            .show()
    }

    private fun openNdsPicker() {
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "*/*"
        }
        startActivityForResult(intent, REQUEST_SLOT1_NDS)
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
        when (requestCode) {
            REQUEST_SLOT1_NDS -> insertSlot1Async(data.data!!)
            REQUEST_GBA_CART -> insertGbaCartAsync(data.data!!)
        }
    }

    private fun queryDisplayName(uri: Uri, fallback: String): String {
        contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
            if (c.moveToFirst()) {
                val idx = c.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                if (idx >= 0) {
                    val name = c.getString(idx)
                    if (!name.isNullOrBlank()) return name
                }
            }
        }
        return fallback
    }

    private fun insertSlot1Async(uri: Uri) {
        val displayName = queryDisplayName(uri, "slot1.nds")
        slot1Card.isEnabled = false
        slot1Card.alpha = 0.65f
        slot1Title.text = "Inserting $displayName…"

        Thread({
            try {
                if (!biosDirectory.exists() && !biosDirectory.mkdirs()) {
                    throw IOException("Could not create app storage folder.")
                }
                val temp = File(biosDirectory, ".slot1.importing")
                var total = 0L
                try {
                    contentResolver.openInputStream(uri)?.use { input ->
                        temp.outputStream().use { output ->
                            val buf = ByteArray(128 * 1024)
                            while (true) {
                                val count = input.read(buf)
                                if (count < 0) break
                                total += count
                                if (total > MAX_NDS_ROM_BYTES) {
                                    throw IOException("NDS ROM exceeds 512 MiB limit.")
                                }
                                output.write(buf, 0, count)
                            }
                        }
                    } ?: throw IOException("Could not open selected DS ROM.")
                    if (total < 0x200) {
                        throw IOException("Selected file is too small to be an NDS ROM.")
                    }
                    try {
                        Files.move(
                            temp.toPath(),
                            slot1File.toPath(),
                            StandardCopyOption.ATOMIC_MOVE,
                            StandardCopyOption.REPLACE_EXISTING
                        )
                    } catch (_: AtomicMoveNotSupportedException) {
                        Files.move(temp.toPath(), slot1File.toPath(), StandardCopyOption.REPLACE_EXISTING)
                    }
                } finally {
                    if (temp.exists()) temp.delete()
                }
                preferences.edit().putString(KEY_SLOT1_NAME, displayName).apply()
                runOnUiThread {
                    slot1Card.isEnabled = true
                    slot1Card.alpha = 1f
                    refreshUi()
                    val mb = (total / (1024 * 1024)).coerceAtLeast(1)
                    Toast.makeText(this, "Inserted $displayName ($mb MiB) in Slot-1.", Toast.LENGTH_LONG).show()
                }
            } catch (error: Exception) {
                runOnUiThread {
                    slot1Card.isEnabled = true
                    slot1Card.alpha = 1f
                    refreshUi()
                    Toast.makeText(this, "Insert failed: ${error.message ?: "unknown error"}", Toast.LENGTH_LONG).show()
                }
            }
        }, "HybridEmu-InsertSlot1").start()
    }

    private fun ejectSlot1() {
        if (slot1File.exists()) slot1File.delete()
        preferences.edit().remove(KEY_SLOT1_NAME).apply()
        refreshUi()
        Toast.makeText(this, "Slot-1 DS cartridge ejected.", Toast.LENGTH_SHORT).show()
    }

    private fun insertGbaCartAsync(uri: Uri) {
        val displayName = queryDisplayName(uri, "cartridge.gba")
        slot2Card.isEnabled = false
        slot2Card.alpha = 0.65f
        slot2Title.text = "Inserting $displayName…"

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
                preferences.edit()
                    .putInt(KEY_SLOT2_MODE, SLOT2_GBA)
                    .putString(KEY_CART_NAME, displayName)
                    .apply()
                runOnUiThread {
                    slot2Card.isEnabled = true
                    slot2Card.alpha = 1f
                    refreshUi()
                    val mb = (total / (1024 * 1024)).coerceAtLeast(1)
                    Toast.makeText(this, "Inserted $displayName ($mb MiB) in Slot-2.", Toast.LENGTH_LONG).show()
                }
            } catch (error: Exception) {
                runOnUiThread {
                    slot2Card.isEnabled = true
                    slot2Card.alpha = 1f
                    refreshUi()
                    Toast.makeText(this, "Insert failed: ${error.message ?: "unknown error"}", Toast.LENGTH_LONG).show()
                }
            }
        }, "HybridEmu-InsertCart").start()
    }

    private fun clearSlot2() {
        if (slot2File.exists()) slot2File.delete()
        preferences.edit()
            .putInt(KEY_SLOT2_MODE, SLOT2_EMPTY)
            .remove(KEY_CART_NAME)
            .apply()
        refreshUi()
    }

    private fun slot2Mode(): Int {
        val stored = preferences.getInt(KEY_SLOT2_MODE, if (slot2File.isFile) SLOT2_GBA else SLOT2_EMPTY)
        if (stored == SLOT2_GBA && !slot2File.isFile) return SLOT2_EMPTY
        return stored.coerceIn(SLOT2_EMPTY, SLOT2_RUMBLE_PAK)
    }

    private fun isExtractedDsReady(): Boolean =
        File(biosDirectory, "bios7.bin").isFile &&
            File(biosDirectory, "bios9.bin").isFile &&
            File(biosDirectory, "firmware.bin").isFile

    private fun isDsReady(): Boolean =
        isExtractedDsReady() || File(biosDirectory, "DS.zip").isFile

    private fun isGbaBiosReady(): Boolean =
        File(biosDirectory, "gba_bios.bin").isFile

    private fun bootIntoDsMode(directSlot1: Boolean) {
        val skinChoice = preferences.getInt(SettingsActivity.KEY_SKIN, 0).coerceIn(0, 2)
        val filterChoice = preferences.getInt(SettingsActivity.KEY_FILTER, 0).coerceIn(0, 3)
        val utcOffsetSecs = TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 1000

        val dsPath = when {
            isExtractedDsReady() -> biosDirectory.absolutePath
            File(biosDirectory, "DS.zip").isFile -> File(biosDirectory, "DS.zip").absolutePath
            else -> {
                Toast.makeText(this, "Select your HybridEmu folder in Settings first.", Toast.LENGTH_LONG).show()
                return
            }
        }
        val gbaBios = File(biosDirectory, "gba_bios.bin")
        val mode2 = slot2Mode()
        val intent = Intent(this, EmulatorActivity::class.java).apply {
            putExtra(EmulatorActivity.EXTRA_DS_ZIP_PATH, dsPath)
            putExtra(EmulatorActivity.EXTRA_STANDALONE_GBA, false)
            putExtra(EmulatorActivity.EXTRA_HYBRID_DIR, biosDirectory.absolutePath)
            putExtra(
                EmulatorActivity.EXTRA_SLOT1_ROM_PATH,
                if (slot1File.isFile) slot1File.absolutePath else ""
            )
            putExtra(EmulatorActivity.EXTRA_SLOT1_DIRECT_BOOT, directSlot1 && slot1File.isFile)
            putExtra(EmulatorActivity.EXTRA_SLOT2_MODE, mode2)
            putExtra(
                EmulatorActivity.EXTRA_GBA_BIOS_PATH,
                if (gbaBios.isFile) gbaBios.absolutePath else ""
            )
            putExtra(
                EmulatorActivity.EXTRA_GBA_CART_PATH,
                if (mode2 == SLOT2_GBA && slot2File.isFile) slot2File.absolutePath else ""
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
            Toast.makeText(this, "Select your HybridEmu folder containing gba_bios.bin in Settings first.", Toast.LENGTH_LONG).show()
            return
        }
        val skinChoice = preferences.getInt(SettingsActivity.KEY_SKIN, 0).coerceIn(0, 2)
        val filterChoice = preferences.getInt(SettingsActivity.KEY_FILTER, 0).coerceIn(0, 3)
        val hasGba = slot2Mode() == SLOT2_GBA && slot2File.isFile
        val intent = Intent(this, EmulatorActivity::class.java).apply {
            putExtra(EmulatorActivity.EXTRA_STANDALONE_GBA, true)
            putExtra(EmulatorActivity.EXTRA_GBA_BIOS_PATH, gbaBios.absolutePath)
            putExtra(
                EmulatorActivity.EXTRA_GBA_CART_PATH,
                if (hasGba) slot2File.absolutePath else ""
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
            dsSubtitle.text = "Boot into the Nintendo DS firmware menu"
            bootDsButton.isEnabled = true
            bootDsButton.alpha = 1f
            setupDsLink.visibility = View.GONE
        } else {
            UiTheme.stylePill(dsStatusPill, this, "● BIOS REQUIRED", UiTheme.WARN, UiTheme.WARN_BG, UiTheme.WARN_BORDER)
            dsSubtitle.text = "Select the HybridEmu folder in Settings to load DS BIOS files"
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
            gbaSubtitle.text = if (slot2Mode() == SLOT2_GBA && slot2File.isFile) {
                "Boots GBA BIOS into your inserted cartridge"
            } else {
                "Boots into the Cobalt Blue GBA SP BIOS screen"
            }
            bootGbaButton.isEnabled = true
            bootGbaButton.alpha = 1f
            setupGbaLink.visibility = View.GONE
        } else {
            UiTheme.stylePill(gbaStatusPill, this, "● BIOS REQUIRED", UiTheme.WARN, UiTheme.WARN_BG, UiTheme.WARN_BORDER)
            gbaSubtitle.text = "Add gba_bios.bin to your HybridEmu folder in Settings"
            bootGbaButton.isEnabled = false
            bootGbaButton.alpha = 0.42f
            setupGbaLink.visibility = View.VISIBLE
        }

        // Slot-1 DS Cartridge
        if (slot1File.isFile) {
            val mb = (slot1File.length() / (1024 * 1024)).coerceAtLeast(1)
            val name = preferences.getString(KEY_SLOT1_NAME, "slot1.nds").orEmpty()
            slot1Title.text = name
            UiTheme.stylePill(slot1Pill, this, "${mb} MiB", UiTheme.ACCENT, UiTheme.ACCENT_BG, UiTheme.ACCENT_BORDER)
            slot1PlayBtn.visibility = if (dsReady) View.VISIBLE else View.GONE
            slot1EjectBtn.visibility = View.VISIBLE
        } else {
            slot1Title.text = "Tap to insert a DS ROM (.nds)"
            UiTheme.stylePill(slot1Pill, this, "EMPTY", UiTheme.TEXT_SECONDARY, UiTheme.NEUTRAL_BG, UiTheme.NEUTRAL_BORDER)
            slot1PlayBtn.visibility = View.GONE
            slot1EjectBtn.visibility = View.GONE
        }

        // Slot-2 Cartridge
        when (slot2Mode()) {
            SLOT2_GBA -> {
                val mb = (slot2File.length() / (1024 * 1024)).coerceAtLeast(1)
                val name = preferences.getString(KEY_CART_NAME, "slot2.gba").orEmpty()
                slot2Title.text = name
                UiTheme.stylePill(slot2Pill, this, "GBA • ${mb} MiB", UiTheme.ACCENT, UiTheme.ACCENT_BG, UiTheme.ACCENT_BORDER)
                slot2ActionBtn.visibility = View.VISIBLE
            }
            SLOT2_MEMORY_PAK -> {
                slot2Title.text = "DS Memory Expansion Pak"
                UiTheme.stylePill(slot2Pill, this, "8 MiB RAM", UiTheme.ACCENT, UiTheme.ACCENT_BG, UiTheme.ACCENT_BORDER)
                slot2ActionBtn.visibility = View.VISIBLE
            }
            SLOT2_RUMBLE_PAK -> {
                slot2Title.text = "DS Rumble Pak"
                UiTheme.stylePill(slot2Pill, this, "RUMBLE", UiTheme.WARN, UiTheme.WARN_BG, UiTheme.WARN_BORDER)
                slot2ActionBtn.visibility = View.VISIBLE
            }
            else -> {
                slot2Title.text = "Empty — tap to choose accessory"
                UiTheme.stylePill(slot2Pill, this, "EMPTY", UiTheme.TEXT_SECONDARY, UiTheme.NEUTRAL_BG, UiTheme.NEUTRAL_BORDER)
                slot2ActionBtn.visibility = View.GONE
            }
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

            val hy = h * 0.555f
            rect.set(w * 0.14f, hy - 2f, w * 0.86f, hy + 2f)
            canvas.drawRoundRect(rect, 2f, 2f, hingePaint)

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
        const val KEY_SLOT1_NAME = "slot1_rom_name"
        const val KEY_CART_NAME = "slot2_cart_name"
        const val KEY_SLOT2_MODE = "slot2_mode"
        const val SLOT2_EMPTY = 0
        const val SLOT2_GBA = 1
        const val SLOT2_MEMORY_PAK = 2
        const val SLOT2_RUMBLE_PAK = 3
        private const val REQUEST_GBA_CART = 13
        private const val REQUEST_SLOT1_NDS = 14
        private const val MAX_GBA_CART_BYTES = 64L * 1024 * 1024
        private const val MAX_NDS_ROM_BYTES = 512L * 1024 * 1024
    }
}
