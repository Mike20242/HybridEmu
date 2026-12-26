package com.hybridemu

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RadialGradient
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Shader
import android.graphics.Typeface
import android.view.MotionEvent
import android.view.View
import kotlin.math.hypot
import kotlin.math.min

/**
 * Portrait Cobalt Blue Game Boy Advance SP clamshell layout inspired by the
 * iconic SP hardware: glossy royal-blue upper lid with matte black bezel and
 * "GAME BOY ADVANCE SP" wordmark, cylindrical 3-segment hinge with L/R tabs,
 * centered brightness dot, recessed D-Pad well, angled oval tray holding B/A,
 * 4x4 speaker pinhole matrix, twin edge LEDs, and side-by-side SELECT/START.
 */
class GbaSpShellView(
    context: Context,
    private val displayFilter: Int,
    private val accentColor: Int,
    private val onKeysChanged: (Int) -> Unit
) : View(context) {
    private val topBitmap = Bitmap.createBitmap(DS_W, DS_H, Bitmap.Config.ARGB_8888)
    private val bitmapLock = Any()
    // HybridSystem::new_gba centers the 240x160 GBA frame at (8, 12) inside the top 256x192 screen.
    private val gbaSrcRect = Rect(8, 12, 8 + GBA_W, 12 + GBA_H)

    // Shell geometry
    private val upperShell = RectF()
    private val upperPath = Path()
    private val lowerShell = RectF()
    private val lowerPath = Path()
    private val hingeBar = RectF()
    private val lTab = RectF()
    private val rTab = RectF()
    private val lHit = RectF()
    private val rHit = RectF()
    private val screenBezel = RectF()
    private val screenInner = RectF()
    private val ledCharge = RectF()
    private val ledPower = RectF()
    private val tmpRect = RectF()
    private val abTrayRect = RectF()
    private val dpadPath = Path()

    private var shellCorner = 24f
    private var bezelCorner = 8f
    private var hingeH = 44f
    private var seamLeftX = 0f
    private var seamRightX = 0f

    // Bumpers on upper lid (left corner, top center, right corner)
    private val bumpers = ArrayList<Triple<Float, Float, Float>>(5)

    // Brightness button (decorative)
    private var brightCx = 0f
    private var brightCy = 0f
    private var brightR = 0f

    // D-Pad geometry
    private var dpadCx = 0f
    private var dpadCy = 0f
    private var dpadWellR = 0f
    private var dpadArmLen = 0f
    private var dpadArmThick = 0f
    private var dpadHitR = 0f

    // Buttons
    private class CircleBtn(
        val bit: Int,
        val label: String,
        var cx: Float = 0f,
        var cy: Float = 0f,
        var r: Float = 0f,
        var hitR: Float = 0f
    )
    private val btnB = CircleBtn(BIT_B, "B")
    private val btnA = CircleBtn(BIT_A, "A")
    private val btnSelect = CircleBtn(BIT_SELECT, "SELECT")
    private val btnStart = CircleBtn(BIT_START, "START")
    private var abTrayAngleDeg = -18f

    // 4x4 speaker pinholes
    private val speakerDots = ArrayList<Pair<Float, Float>>(16)
    private var speakerDotR = 2.5f

    // Multi-touch state
    private sealed class PointerTarget {
        object DPad : PointerTarget()
        data class Key(val bit: Int) : PointerTarget()
    }
    private val pointers = HashMap<Int, PointerTarget>()
    private var dpadMask = 0
    private var currentKeyMask = 0

    // Paints — Cobalt Blue metallic palette matching the reference GBA SP
    private val screenPaint = Paint().apply { isFilterBitmap = displayFilter == 1 }
    private val scanPaint = Paint().apply {
        color = Color.argb(65, 0, 0, 0)
        strokeWidth = 1f
    }
    private val upperPaint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val lowerPaint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val hingePaint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val rimHighlightPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        color = Color.argb(90, 122, 168, 255)
        strokeWidth = 2.5f
    }
    private val shellStroke = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        color = Color.rgb(12, 30, 82)
        strokeWidth = 2.5f
    }
    private val seamPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.rgb(10, 26, 72)
        strokeWidth = 2.5f
    }
    private val shoulderPaint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val bezelPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.rgb(26, 28, 33)
    }
    private val bezelStroke = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        color = Color.rgb(10, 18, 44)
        strokeWidth = 2.5f
    }
    private val screenFramePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        color = Color.rgb(12, 13, 16)
        strokeWidth = 2f
    }
    private val bumperPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.rgb(22, 54, 132)
    }
    private val bumperRingPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        color = Color.argb(80, 110, 158, 255)
        strokeWidth = 1.5f
    }
    private val wellPaint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val wellEdgePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        color = Color.argb(95, 110, 158, 255)
        strokeWidth = 1.8f
    }
    private val dpadPaint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val dpadStroke = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        color = Color.rgb(42, 46, 52)
        strokeWidth = 2f
    }
    private val dpadDimplePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.rgb(68, 73, 81)
    }
    private val btnPaint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val btnStroke = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        color = Color.rgb(38, 42, 48)
        strokeWidth = 2f
    }
    private val activeRingPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        color = accentColor
        strokeWidth = 3f
    }
    private val speakerPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.rgb(11, 24, 62)
    }
    private val speakerHiPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.argb(45, 130, 175, 255)
    }
    private val wordmarkPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.rgb(186, 192, 202)
        textAlign = Paint.Align.CENTER
        typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD_ITALIC)
        letterSpacing = 0.04f
    }
    private val btnLetterPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.argb(185, 58, 63, 70)
        textAlign = Paint.Align.CENTER
        typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
    }
    private val embossedLabelPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.argb(165, 160, 194, 255)
        textAlign = Paint.Align.CENTER
        typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
        letterSpacing = 0.06f
    }
    private val ledChargePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.rgb(66, 72, 82)
    }
    private val ledPowerPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.rgb(104, 232, 138)
    }
    private val ledHousingPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.rgb(12, 24, 58)
    }
    private val shoulderLabelPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.rgb(218, 224, 234)
        textAlign = Paint.Align.CENTER
        typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
    }

    private var overlayBitmap: Bitmap? = null

    fun updatePixels(combined: IntArray) {
        synchronized(bitmapLock) {
            topBitmap.setPixels(combined, 0, DS_W, 0, 0, DS_W, DS_H)
        }
        postInvalidate()
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        if (w <= 0 || h <= 0) return

        val topSafe = (h * 0.052f).coerceIn(50f, 92f)
        val padX = (w * 0.018f).coerceAtLeast(8f)
        val padBot = (h * 0.014f).coerceAtLeast(8f)
        val shellW = (w - padX * 2f).coerceAtLeast(160f)
        val shellH = (h - topSafe - padBot).coerceAtLeast(240f)
        val shellLeft = (w - shellW) * 0.5f
        val shellRight = shellLeft + shellW
        val shellTop = topSafe
        val shellBot = shellTop + shellH
        val centerX = (shellLeft + shellRight) * 0.5f

        shellCorner = shellW * 0.062f
        bezelCorner = shellW * 0.018f
        hingeH = (shellH * 0.056f).coerceIn(46f, 76f)

        val upperH = (shellH - hingeH) * 0.455f
        upperShell.set(shellLeft, shellTop, shellRight, shellTop + upperH)
        hingeBar.set(shellLeft, upperShell.bottom - hingeH * 0.14f, shellRight, upperShell.bottom + hingeH * 0.86f)
        lowerShell.set(shellLeft, hingeBar.bottom - hingeH * 0.18f, shellRight, shellBot)

        upperPath.reset()
        upperPath.addRoundRect(
            upperShell,
            floatArrayOf(shellCorner, shellCorner, shellCorner, shellCorner, shellCorner * 0.25f, shellCorner * 0.25f, shellCorner * 0.25f, shellCorner * 0.25f),
            Path.Direction.CW
        )
        lowerPath.reset()
        lowerPath.addRoundRect(
            lowerShell,
            floatArrayOf(shellCorner * 0.4f, shellCorner * 0.4f, shellCorner * 0.4f, shellCorner * 0.4f, shellCorner * 0.9f, shellCorner * 0.9f, shellCorner * 0.9f, shellCorner * 0.9f),
            Path.Direction.CW
        )

        // Peeking L / R shoulder tabs on the left and right edges beside the hinge (matching photo)
        val tabW = shellW * 0.135f
        val tabH = hingeH * 0.96f
        lTab.set(shellLeft - 2f, hingeBar.top + (hingeBar.height() - tabH) * 0.5f, shellLeft + tabW, hingeBar.top + (hingeBar.height() + tabH) * 0.5f)
        rTab.set(shellRight - tabW, lTab.top, shellRight + 2f, lTab.bottom)
        lHit.set(lTab.left - 8f, lTab.top - hingeH * 0.45f, lTab.right + 18f, lTab.bottom + hingeH * 0.45f)
        rHit.set(rTab.left - 18f, rTab.top - hingeH * 0.45f, rTab.right + 8f, rTab.bottom + hingeH * 0.45f)
        seamLeftX = shellLeft + shellW * 0.25f
        seamRightX = shellRight - shellW * 0.25f

        // Matte black bezel framing the 3:2 (240x160) GBA screen + bottom wordmark band
        val bezelW = shellW * 0.84f
        val bezelMaxH = upperShell.height() * 0.78f
        val sideBorder = bezelW * 0.055f
        val topBorder = bezelW * 0.048f
        val botWordmarkBand = bezelW * 0.105f

        var lcdW = bezelW - sideBorder * 2f
        var lcdH = lcdW * (GBA_H.toFloat() / GBA_W.toFloat())
        if (lcdH + topBorder + botWordmarkBand > bezelMaxH) {
            val availLcdH = (bezelMaxH - topBorder - botWordmarkBand).coerceAtLeast(60f)
            lcdH = availLcdH
            lcdW = lcdH * (GBA_W.toFloat() / GBA_H.toFloat())
        }
        val finalBezelW = lcdW + sideBorder * 2f
        val finalBezelH = lcdH + topBorder + botWordmarkBand
        screenBezel.set(
            centerX - finalBezelW * 0.5f,
            upperShell.centerY() - finalBezelH * 0.5f,
            centerX + finalBezelW * 0.5f,
            upperShell.centerY() + finalBezelH * 0.5f
        )
        screenInner.set(
            screenBezel.left + sideBorder,
            screenBezel.top + topBorder,
            screenBezel.left + sideBorder + lcdW,
            screenBezel.top + topBorder + lcdH
        )
        wordmarkPaint.textSize = (botWordmarkBand * 0.42f).coerceIn(12f, 22f)

        // Rubber bumper dots on upper lid (matching reference photo)
        bumpers.clear()
        val br = (shellW * 0.017f).coerceIn(5f, 10f)
        val topMidY = (upperShell.top + screenBezel.top) * 0.5f
        val cornerInsetX = shellW * 0.068f
        val cornerInsetY = (upperShell.top + screenBezel.top) * 0.52f
        bumpers.add(Triple(shellLeft + cornerInsetX, cornerInsetY, br))
        bumpers.add(Triple(centerX, topMidY, br * 0.92f))
        bumpers.add(Triple(shellRight - cornerInsetX, cornerInsetY, br))
        val botBumperY = (screenBezel.bottom + upperShell.bottom) * 0.47f
        bumpers.add(Triple(screenBezel.left + br * 0.6f, botBumperY, br * 0.85f))
        bumpers.add(Triple(screenBezel.right - br * 0.6f, botBumperY, br * 0.85f))

        // Lower deck geometry
        val deckTop = lowerShell.top + hingeH * 0.22f
        val deckH = lowerShell.bottom - deckTop

        // Centered small brightness button near top of lower deck
        brightCx = centerX
        brightCy = deckTop + deckH * 0.14f
        brightR = (shellW * 0.025f).coerceIn(9f, 16f)

        // Recessed circular D-Pad well (left)
        dpadCx = shellLeft + shellW * 0.255f
        dpadCy = deckTop + deckH * 0.38f
        dpadWellR = min(shellW * 0.175f, deckH * 0.205f)
        dpadArmLen = dpadWellR * 0.78f
        dpadArmThick = dpadArmLen * 0.64f
        dpadHitR = dpadWellR * 1.25f

        val cr = dpadArmThick * 0.18f
        dpadPath.reset()
        dpadPath.addRoundRect(
            dpadCx - dpadArmThick * 0.5f, dpadCy - dpadArmLen,
            dpadCx + dpadArmThick * 0.5f, dpadCy + dpadArmLen,
            cr, cr, Path.Direction.CW
        )
        dpadPath.addRoundRect(
            dpadCx - dpadArmLen, dpadCy - dpadArmThick * 0.5f,
            dpadCx + dpadArmLen, dpadCy + dpadArmThick * 0.5f,
            cr, cr, Path.Direction.CW
        )

        // Angled oval tray with grey B & A buttons (right) — iconic GBA SP layout
        val abCx = shellRight - shellW * 0.245f
        val abCy = dpadCy + deckH * 0.015f
        val abR = (dpadWellR * 0.34f).coerceIn(18f, 34f)
        val abGap = abR * 2.55f
        abTrayAngleDeg = -17f
        val rad = Math.toRadians(abTrayAngleDeg.toDouble())
        val dx = (Math.cos(rad) * abGap * 0.5).toFloat()
        val dy = (Math.sin(rad) * abGap * 0.5).toFloat()
        btnB.apply { cx = abCx - dx; cy = abCy - dy; r = abR; hitR = abR * 1.55f }
        btnA.apply { cx = abCx + dx; cy = abCy + dy; r = abR; hitR = abR * 1.55f }
        val trayW = abGap + abR * 2.85f
        val trayH = abR * 2.75f
        abTrayRect.set(abCx - trayW * 0.5f, abCy - trayH * 0.5f, abCx + trayW * 0.5f, abCy + trayH * 0.5f)
        btnLetterPaint.textSize = (abR * 0.92f).coerceIn(14f, 26f)

        // Twin vertical status LEDs along lower right edge
        val ledW = (shellW * 0.014f).coerceIn(4f, 8f)
        val ledH = (deckH * 0.060f).coerceIn(14f, 28f)
        val ledX = shellRight - shellW * 0.036f
        val ledTopY = deckTop + deckH * 0.24f
        ledPower.set(ledX - ledW, ledTopY, ledX, ledTopY + ledH)
        ledCharge.set(ledX - ledW, ledTopY + ledH + ledW * 1.4f, ledX, ledTopY + ledH * 2f + ledW * 1.4f)

        // 4x4 speaker pinhole grid centered between deck controls and SELECT/START
        speakerDots.clear()
        speakerDotR = (shellW * 0.0082f).coerceIn(2.2f, 4.5f)
        val spGap = speakerDotR * 3.85f
        val spCy = deckTop + deckH * 0.635f
        for (r in 0..3) {
            for (c in 0..3) {
                val x = centerX + (c - 1.5f) * spGap
                val y = spCy + (r - 1.5f) * spGap
                speakerDots.add(Pair(x, y))
            }
        }

        // Side-by-side SELECT / START buttons near bottom center
        val ssR = (shellW * 0.036f).coerceIn(13f, 23f)
        val ssGap = ssR * 3.35f
        val ssY = deckTop + deckH * 0.835f
        btnSelect.apply { cx = centerX - ssGap * 0.5f; cy = ssY; r = ssR; hitR = ssR * 1.95f }
        btnStart.apply { cx = centerX + ssGap * 0.5f; cy = ssY; r = ssR; hitR = ssR * 1.95f }
        embossedLabelPaint.textSize = (shellW * 0.025f).coerceIn(10f, 16f)
        shoulderLabelPaint.textSize = (hingeH * 0.34f).coerceIn(11f, 18f)

        // Cobalt Blue metallic shaders matching reference photo
        upperPaint.shader = LinearGradient(
            shellLeft, upperShell.top, shellRight, upperShell.bottom,
            intArrayOf(
                Color.rgb(52, 108, 214),
                Color.rgb(30, 74, 174),
                Color.rgb(20, 52, 134)
            ),
            floatArrayOf(0f, 0.48f, 1f),
            Shader.TileMode.CLAMP
        )
        lowerPaint.shader = LinearGradient(
            shellLeft, lowerShell.top, shellLeft, lowerShell.bottom,
            intArrayOf(
                Color.rgb(42, 92, 196),
                Color.rgb(28, 70, 168),
                Color.rgb(18, 48, 126)
            ),
            floatArrayOf(0f, 0.55f, 1f),
            Shader.TileMode.CLAMP
        )
        hingePaint.shader = LinearGradient(
            0f, hingeBar.top, 0f, hingeBar.bottom,
            intArrayOf(
                Color.rgb(16, 42, 114),
                Color.rgb(66, 122, 228),
                Color.rgb(28, 70, 168),
                Color.rgb(14, 34, 96)
            ),
            floatArrayOf(0f, 0.30f, 0.65f, 1f),
            Shader.TileMode.CLAMP
        )
        wellPaint.shader = RadialGradient(
            dpadCx, dpadCy + dpadWellR * 0.14f, dpadWellR * 1.1f,
            Color.rgb(14, 38, 104),
            Color.rgb(34, 80, 180),
            Shader.TileMode.CLAMP
        )

        // Optional scanlines / LCD grid overlay
        overlayBitmap?.recycle()
        overlayBitmap = if ((displayFilter == 2 || displayFilter == 3) && lcdW >= 2f && lcdH >= 2f) {
            val bmp = Bitmap.createBitmap(
                lcdW.toInt().coerceAtLeast(1),
                lcdH.toInt().coerceAtLeast(1),
                Bitmap.Config.ARGB_8888
            )
            val c = Canvas(bmp)
            val stepY = bmp.height.toFloat() / GBA_H
            if (stepY >= 2f) {
                var y = 0f
                while (y < bmp.height) {
                    c.drawLine(0f, y, bmp.width.toFloat(), y, scanPaint)
                    y += stepY
                }
            }
            if (displayFilter == 3) {
                val stepX = bmp.width.toFloat() / GBA_W
                if (stepX >= 2f) {
                    var x = 0f
                    while (x < bmp.width) {
                        c.drawLine(x, 0f, x, bmp.height.toFloat(), scanPaint)
                        x += stepX
                    }
                }
            }
            bmp
        } else {
            null
        }
    }

    override fun onDraw(canvas: Canvas) {
        super.onDraw(canvas)
        if (upperShell.isEmpty) return

        // Upper lid & lower deck
        canvas.drawPath(upperPath, upperPaint)
        canvas.drawPath(upperPath, rimHighlightPaint)
        canvas.drawPath(upperPath, shellStroke)

        canvas.drawPath(lowerPath, lowerPaint)
        canvas.drawPath(lowerPath, rimHighlightPaint)
        canvas.drawPath(lowerPath, shellStroke)

        // Shoulder tabs tucked behind hinge outer edges
        drawShoulderTab(canvas, lTab, "L", (currentKeyMask and (1 shl BIT_L)) != 0)
        drawShoulderTab(canvas, rTab, "R", (currentKeyMask and (1 shl BIT_R)) != 0)

        // Glossy cylindrical 3-segment hinge barrel
        tmpRect.set(lTab.right - 8f, hingeBar.top, rTab.left + 8f, hingeBar.bottom)
        canvas.drawRoundRect(tmpRect, hingeH * 0.48f, hingeH * 0.48f, hingePaint)
        canvas.drawRoundRect(tmpRect, hingeH * 0.48f, hingeH * 0.48f, shellStroke)
        canvas.drawLine(seamLeftX, hingeBar.top + 2f, seamLeftX, hingeBar.bottom - 2f, seamPaint)
        canvas.drawLine(seamRightX, hingeBar.top + 2f, seamRightX, hingeBar.bottom - 2f, seamPaint)

        // Rubber bumpers on upper lid
        for ((bx, by, br) in bumpers) {
            canvas.drawCircle(bx, by, br, bumperPaint)
            canvas.drawCircle(bx, by, br, bumperRingPaint)
        }

        // Matte black bezel + 240x160 GBA LCD
        canvas.drawRoundRect(screenBezel, bezelCorner, bezelCorner, bezelPaint)
        canvas.drawRoundRect(screenBezel, bezelCorner, bezelCorner, bezelStroke)
        synchronized(bitmapLock) {
            canvas.drawBitmap(topBitmap, gbaSrcRect, screenInner, screenPaint)
        }
        overlayBitmap?.let { ov ->
            canvas.drawBitmap(ov, null, screenInner, null)
        }
        canvas.drawRect(screenInner, screenFramePaint)

        // "GAME BOY ADVANCE SP" wordmark on lower bezel
        val wordY = (screenInner.bottom + screenBezel.bottom) * 0.5f -
            (wordmarkPaint.descent() + wordmarkPaint.ascent()) * 0.5f
        canvas.drawText("GAME BOY ADVANCE SP", screenBezel.centerX(), wordY, wordmarkPaint)

        // Brightness button (decorative recessed circle)
        canvas.drawCircle(brightCx, brightCy, brightR * 1.32f, wellEdgePaint)
        drawGreyCap(canvas, brightCx, brightCy, brightR, pressed = false, label = null)

        // D-Pad recessed well & cross pad
        canvas.drawCircle(dpadCx, dpadCy, dpadWellR, wellPaint)
        canvas.drawCircle(dpadCx, dpadCy, dpadWellR, wellEdgePaint)
        dpadPaint.shader = LinearGradient(
            dpadCx - dpadArmLen, dpadCy - dpadArmLen,
            dpadCx + dpadArmLen, dpadCy + dpadArmLen,
            if (dpadMask != 0) Color.rgb(122, 128, 136) else Color.rgb(112, 118, 126),
            Color.rgb(66, 70, 77),
            Shader.TileMode.CLAMP
        )
        canvas.drawPath(dpadPath, dpadPaint)
        canvas.drawPath(dpadPath, if (dpadMask != 0) activeRingPaint else dpadStroke)
        canvas.drawCircle(dpadCx, dpadCy, dpadArmThick * 0.25f, dpadDimplePaint)

        // Tilted oval tray housing B & A buttons
        canvas.save()
        canvas.rotate(abTrayAngleDeg, abTrayRect.centerX(), abTrayRect.centerY())
        wellPaint.shader = LinearGradient(
            abTrayRect.left, abTrayRect.top, abTrayRect.left, abTrayRect.bottom,
            Color.rgb(16, 42, 114),
            Color.rgb(42, 92, 194),
            Shader.TileMode.CLAMP
        )
        canvas.drawRoundRect(abTrayRect, abTrayRect.height() * 0.5f, abTrayRect.height() * 0.5f, wellPaint)
        canvas.drawRoundRect(abTrayRect, abTrayRect.height() * 0.5f, abTrayRect.height() * 0.5f, wellEdgePaint)
        canvas.restore()

        drawGreyCap(canvas, btnB.cx, btnB.cy, btnB.r, (currentKeyMask and (1 shl btnB.bit)) != 0, btnB.label)
        drawGreyCap(canvas, btnA.cx, btnA.cy, btnA.r, (currentKeyMask and (1 shl btnA.bit)) != 0, btnA.label)

        // Twin vertical LEDs on right outer edge
        tmpRect.set(ledPower.left - 2f, ledPower.top - 2f, ledPower.right + 2f, ledPower.bottom + 2f)
        canvas.drawRoundRect(tmpRect, 3f, 3f, ledHousingPaint)
        canvas.drawRoundRect(ledPower, 2f, 2f, ledPowerPaint)
        tmpRect.set(ledCharge.left - 2f, ledCharge.top - 2f, ledCharge.right + 2f, ledCharge.bottom + 2f)
        canvas.drawRoundRect(tmpRect, 3f, 3f, ledHousingPaint)
        canvas.drawRoundRect(ledCharge, 2f, 2f, ledChargePaint)

        // 4x4 speaker pinhole matrix
        for ((sx, sy) in speakerDots) {
            canvas.drawCircle(sx, sy + 1f, speakerDotR, speakerHiPaint)
            canvas.drawCircle(sx, sy, speakerDotR, speakerPaint)
        }

        // Side-by-side SELECT & START buttons with labels above
        val lblOffset = btnSelect.r * 1.48f
        canvas.drawText("SELECT", btnSelect.cx, btnSelect.cy - lblOffset, embossedLabelPaint)
        canvas.drawText("START", btnStart.cx, btnStart.cy - lblOffset, embossedLabelPaint)
        canvas.drawCircle(btnSelect.cx, btnSelect.cy, btnSelect.r * 1.28f, wellEdgePaint)
        canvas.drawCircle(btnStart.cx, btnStart.cy, btnStart.r * 1.28f, wellEdgePaint)
        drawGreyCap(canvas, btnSelect.cx, btnSelect.cy, btnSelect.r, (currentKeyMask and (1 shl btnSelect.bit)) != 0, null)
        drawGreyCap(canvas, btnStart.cx, btnStart.cy, btnStart.r, (currentKeyMask and (1 shl btnStart.bit)) != 0, null)
    }

    private fun drawShoulderTab(canvas: Canvas, rect: RectF, label: String, pressed: Boolean) {
        shoulderPaint.color = if (pressed) Color.rgb(122, 128, 138) else Color.rgb(86, 91, 99)
        val r = rect.height() * 0.28f
        canvas.drawRoundRect(rect, r, r, shoulderPaint)
        canvas.drawRoundRect(rect, r, r, if (pressed) activeRingPaint else btnStroke)
        val ty = rect.centerY() - (shoulderLabelPaint.descent() + shoulderLabelPaint.ascent()) * 0.5f
        val tx = if (label == "L") rect.left + rect.width() * 0.42f else rect.right - rect.width() * 0.42f
        canvas.drawText(label, tx, ty, shoulderLabelPaint)
    }

    private fun drawGreyCap(canvas: Canvas, cx: Float, cy: Float, r: Float, pressed: Boolean, label: String?) {
        btnPaint.shader = RadialGradient(
            cx - r * 0.26f,
            cy - r * 0.28f,
            r * 1.35f,
            if (pressed) Color.rgb(142, 148, 156) else Color.rgb(120, 126, 134),
            Color.rgb(66, 70, 77),
            Shader.TileMode.CLAMP
        )
        canvas.drawCircle(cx, cy, r, btnPaint)
        canvas.drawCircle(cx, cy, r, if (pressed) activeRingPaint else btnStroke)
        if (label != null) {
            btnLetterPaint.color = if (pressed) accentColor else Color.argb(190, 52, 56, 62)
            val ty = cy - (btnLetterPaint.descent() + btnLetterPaint.ascent()) * 0.5f
            canvas.drawText(label, cx, ty, btnLetterPaint)
        }
    }

    private fun classifyPointer(x: Float, y: Float): PointerTarget? {
        if (lHit.contains(x, y)) return PointerTarget.Key(BIT_L)
        if (rHit.contains(x, y)) return PointerTarget.Key(BIT_R)
        if (hypot(x - dpadCx, y - dpadCy) <= dpadHitR) return PointerTarget.DPad
        if (hypot(x - btnA.cx, y - btnA.cy) <= btnA.hitR) return PointerTarget.Key(btnA.bit)
        if (hypot(x - btnB.cx, y - btnB.cy) <= btnB.hitR) return PointerTarget.Key(btnB.bit)
        if (hypot(x - btnSelect.cx, y - btnSelect.cy) <= btnSelect.hitR) return PointerTarget.Key(btnSelect.bit)
        if (hypot(x - btnStart.cx, y - btnStart.cy) <= btnStart.hitR) return PointerTarget.Key(btnStart.bit)
        return null
    }

    private fun computeDPadMask(x: Float, y: Float): Int {
        val dx = x - dpadCx
        val dy = y - dpadCy
        val dead = dpadArmLen * 0.22f
        var m = 0
        if (dx < -dead) m = m or (1 shl BIT_LEFT)
        if (dx > dead) m = m or (1 shl BIT_RIGHT)
        if (dy < -dead) m = m or (1 shl BIT_UP)
        if (dy > dead) m = m or (1 shl BIT_DOWN)
        return m
    }

    private fun rebuildKeyMask(newDPadMask: Int) {
        dpadMask = newDPadMask
        var mask = newDPadMask
        for (target in pointers.values) {
            if (target is PointerTarget.Key) {
                mask = mask or (1 shl target.bit)
            }
        }
        if (mask != currentKeyMask) {
            currentKeyMask = mask
            onKeysChanged(mask)
            invalidate()
        }
    }

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        var nextDPad = 0
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> {
                val idx = event.actionIndex
                val pid = event.getPointerId(idx)
                classifyPointer(event.getX(idx), event.getY(idx))?.let { pointers[pid] = it }
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> {
                pointers.remove(event.getPointerId(event.actionIndex))
            }
            MotionEvent.ACTION_CANCEL -> {
                pointers.clear()
            }
        }

        for (i in 0 until event.pointerCount) {
            val action = event.actionMasked
            if ((action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_POINTER_UP) && i == event.actionIndex) {
                continue
            }
            val pid = event.getPointerId(i)
            if (pointers[pid] is PointerTarget.DPad) {
                nextDPad = nextDPad or computeDPadMask(event.getX(i), event.getY(i))
            }
        }
        rebuildKeyMask(nextDPad)
        return true
    }

    companion object {
        private const val DS_W = 256
        private const val DS_H = 192
        private const val GBA_W = 240
        private const val GBA_H = 160

        private const val BIT_A = 0
        private const val BIT_B = 1
        private const val BIT_SELECT = 2
        private const val BIT_START = 3
        private const val BIT_RIGHT = 4
        private const val BIT_LEFT = 5
        private const val BIT_UP = 6
        private const val BIT_DOWN = 7
        private const val BIT_R = 8
        private const val BIT_L = 9
    }
}
