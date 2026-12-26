package com.hybridemu

import android.annotation.SuppressLint
import android.app.Activity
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
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTrack
import android.os.Build
import android.os.Bundle
import android.os.VibrationEffect
import android.os.Vibrator
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast
import java.util.TimeZone
import kotlin.math.hypot
import kotlin.math.min

class EmulatorActivity : Activity() {
    private var nativeHandle: Long = 0L
    @Volatile private var running = false
    private var emuThread: Thread? = null
    private var audioTrack: AudioTrack? = null
    private var dsShellView: DsLiteShellView? = null
    private var gbaShellView: GbaSpShellView? = null
    private lateinit var fpsLabel: TextView
    private var displayFilter: Int = 0
    private var buttonSkin: Int = 0
    private var standaloneGba: Boolean = false
    private var slot1RomPath: String = ""
    private var slot1DirectBoot: Boolean = false
    private var slot2Mode: Int = 0
    private var hybridDir: String = ""
    private var gbaCartPath: String = ""
    private var lastRumbleActive: Boolean = false
    private var vibrator: Vibrator? = null
    @Volatile private var keyMask: Int = 0
    @Volatile private var touchDown: Boolean = false
    @Volatile private var touchX: Int = 0
    @Volatile private var touchY: Int = 0
    private val frameLock = Any()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val dsZipPath = intent.getStringExtra(EXTRA_DS_ZIP_PATH).orEmpty()
        val gbaBiosPath = intent.getStringExtra(EXTRA_GBA_BIOS_PATH).orEmpty()
        gbaCartPath = intent.getStringExtra(EXTRA_GBA_CART_PATH).orEmpty()
        val utcOffsetSecs = intent.getIntExtra(
            EXTRA_UTC_OFFSET_SECS,
            TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 1000
        )
        displayFilter = intent.getIntExtra(EXTRA_DISPLAY_FILTER, 0)
        buttonSkin = intent.getIntExtra(EXTRA_BUTTON_SKIN, 0)
        standaloneGba = intent.getBooleanExtra(EXTRA_STANDALONE_GBA, false)
        slot1RomPath = intent.getStringExtra(EXTRA_SLOT1_ROM_PATH).orEmpty()
        slot1DirectBoot = intent.getBooleanExtra(EXTRA_SLOT1_DIRECT_BOOT, false)
        slot2Mode = intent.getIntExtra(EXTRA_SLOT2_MODE, 0)
        hybridDir = intent.getStringExtra(EXTRA_HYBRID_DIR).orEmpty()
        @Suppress("DEPRECATION")
        vibrator = getSystemService(VIBRATOR_SERVICE) as? Vibrator

        buildUi()
        hideSystemBars()

        nativeHandle = if (standaloneGba) {
            nativeCreateGba(gbaBiosPath, gbaCartPath)
        } else {
            nativeCreate(dsZipPath, gbaBiosPath, utcOffsetSecs)
        }
        if (nativeHandle == 0L) {
            val err = nativeLastError().ifEmpty { "Failed to load BIOS files." }
            Toast.makeText(this, err, Toast.LENGTH_LONG).show()
            finish()
            return
        }

        if (BuildConfig.DEBUG) {
            fpsLabel.text = if (standaloneGba) "GBA Mode • -- FPS" else "DS Mode • -- FPS"
        } else if (gbaCartPath.isNotEmpty() && !standaloneGba) {
            Toast.makeText(this, "Loading GBA cartridge…", Toast.LENGTH_SHORT).show()
        }
        audioTrack = createAudioTrack()
    }

    override fun onResume() {
        super.onResume()
        hideSystemBars()
        if (nativeHandle != 0L && !running) {
            try {
                audioTrack?.play()
            } catch (_: IllegalStateException) {
            }
            running = true
            emuThread = Thread(::emulationLoop, "HybridEmu-Core").also { it.start() }
        }
    }

    override fun onPause() {
        stopEmulation()
        try {
            audioTrack?.pause()
            audioTrack?.flush()
        } catch (_: IllegalStateException) {
        }
        super.onPause()
    }

    override fun onDestroy() {
        stopEmulation()
        audioTrack?.let {
            try {
                it.release()
            } catch (_: Exception) {
            }
        }
        audioTrack = null
        synchronized(frameLock) {
            if (nativeHandle != 0L) {
                nativeDestroy(nativeHandle)
                nativeHandle = 0L
            }
        }
        super.onDestroy()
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

    private fun createAudioTrack(): AudioTrack? {
        return try {
            val minBytes = AudioTrack.getMinBufferSize(
                SAMPLE_RATE,
                AudioFormat.CHANNEL_OUT_STEREO,
                AudioFormat.ENCODING_PCM_16BIT
            )
            // Keep ~8 frames of buffer headroom so brief FPS dips stay smooth.
            val targetBytes = maxOf(minBytes, 8 * 548 * 2 * 2)
            AudioTrack.Builder()
                .setAudioAttributes(
                    AudioAttributes.Builder()
                        .setUsage(AudioAttributes.USAGE_GAME)
                        .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                        .build()
                )
                .setAudioFormat(
                    AudioFormat.Builder()
                        .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                        .setSampleRate(SAMPLE_RATE)
                        .setChannelMask(AudioFormat.CHANNEL_OUT_STEREO)
                        .build()
                )
                .setTransferMode(AudioTrack.MODE_STREAM)
                .setBufferSizeInBytes(targetBytes)
                .setPerformanceMode(AudioTrack.PERFORMANCE_MODE_LOW_LATENCY)
                .build()
        } catch (_: Exception) {
            null
        }
    }

    private fun stopEmulation() {
        running = false
        emuThread?.let { thread ->
            try {
                thread.join(500)
            } catch (_: InterruptedException) {
            }
        }
        emuThread = null
    }

    private fun accentColor(): Int = when (buttonSkin) {
        1 -> 0xFFFF5FD2.toInt() // Neon
        2 -> 0xFFB7C2D0.toInt() // Minimal
        else -> 0xFF6FE7C8.toInt() // Classic
    }

    private fun buildUi() {
        val accent = accentColor()
        val root = FrameLayout(this).apply {
            setBackgroundColor(if (standaloneGba) Color.rgb(12, 22, 48) else Color.rgb(17, 21, 28))
        }

        if (standaloneGba) {
            val view = GbaSpShellView(
                context = this,
                displayFilter = displayFilter,
                accentColor = accent,
                onKeysChanged = { mask -> keyMask = mask }
            ).apply {
                layoutParams = FrameLayout.LayoutParams(
                    FrameLayout.LayoutParams.MATCH_PARENT,
                    FrameLayout.LayoutParams.MATCH_PARENT
                )
            }
            gbaShellView = view
            root.addView(view)
        } else {
            val view = DsLiteShellView(
                context = this,
                displayFilter = displayFilter,
                accentColor = accent,
                onTouchScreen = { down, x, y ->
                    touchDown = down
                    touchX = x
                    touchY = y
                },
                onKeysChanged = { mask ->
                    keyMask = mask
                }
            ).apply {
                layoutParams = FrameLayout.LayoutParams(
                    FrameLayout.LayoutParams.MATCH_PARENT,
                    FrameLayout.LayoutParams.MATCH_PARENT
                )
            }
            dsShellView = view
            root.addView(view)
        }

        val header = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(20, 20, 20, 8)
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.TOP
            )
        }

        val backBtn = TextView(this).apply {
            text = "‹ Back"
            setTextColor(0xFFE4E8EE.toInt())
            textSize = 13f
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
            setBackgroundColor(Color.argb(170, 42, 46, 52))
            setPadding(22, 10, 24, 10)
            setOnClickListener { finish() }
        }
        fpsLabel = TextView(this).apply {
            text = if (standaloneGba) "GBA Mode • -- FPS" else "DS Mode • -- FPS"
            setTextColor(accent)
            textSize = 12f
            typeface = Typeface.create(Typeface.MONOSPACE, Typeface.BOLD)
            fontFeatureSettings = "tnum"
            gravity = Gravity.CENTER
            background = UiTheme.cardDrawable(
                this@EmulatorActivity,
                999f,
                Color.argb(185, 16, 22, 34),
                Color.argb(160, 72, 88, 114),
                1f
            )
            setPadding(
                UiTheme.dp(this@EmulatorActivity, 12),
                UiTheme.dp(this@EmulatorActivity, 5),
                UiTheme.dp(this@EmulatorActivity, 12),
                UiTheme.dp(this@EmulatorActivity, 5)
            )
            visibility = if (BuildConfig.DEBUG) View.VISIBLE else View.GONE
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            )
        }
        val spacer = View(this).apply {
            layoutParams = LinearLayout.LayoutParams(0, 1, 1f)
        }
        header.addView(backBtn)
        header.addView(spacer)
        header.addView(fpsLabel)
        root.addView(header)

        setContentView(root)
    }

    private fun emulationLoop() {
        if (!standaloneGba) {
            // Configure Slot-2 peripheral (Empty=0, GBA=1, MemoryPak=2, RumblePak=3)
            synchronized(frameLock) {
                if (nativeHandle != 0L) {
                    nativeSetSlot2Mode(nativeHandle, slot2Mode)
                }
            }
            if (slot2Mode == 1 && gbaCartPath.isNotEmpty()) {
                val pendingCart = gbaCartPath
                gbaCartPath = ""
                val err = synchronized(frameLock) {
                    if (nativeHandle != 0L) nativeInsertGbaCart(nativeHandle, pendingCart) else ""
                }
                if (err.isNotEmpty()) {
                    runOnUiThread { Toast.makeText(this, err, Toast.LENGTH_LONG).show() }
                }
            }
            if (slot1RomPath.isNotEmpty()) {
                val pendingSlot1 = slot1RomPath
                slot1RomPath = ""
                val err = synchronized(frameLock) {
                    if (nativeHandle != 0L) {
                        if (slot1DirectBoot) {
                            nativeBootSlot1(nativeHandle, pendingSlot1)
                        } else {
                            nativeInsertSlot1(nativeHandle, pendingSlot1)
                        }
                    } else ""
                }
                if (err.isNotEmpty()) {
                    runOnUiThread { Toast.makeText(this, err, Toast.LENGTH_LONG).show() }
                }
            }
        }

        val pixels = IntArray(SCREEN_W * SCREEN_H * 2)
        val audioBuf = ShortArray(4096)
        val targetFrameNs = 16_715_000L // ~59.826 Hz
        val showTelemetry = BuildConfig.DEBUG
        var frames = 0
        var workNsAcc = 0L
        var smoothedFps = 0.0
        var lastFpsTime = System.nanoTime()
        var nextDeadline = lastFpsTime

        while (running) {
            if (nativeHandle == 0L) break

            var audioSamples = 0
            var isGba = standaloneGba
            var rumbleNow = false
            val frameStartNs = if (showTelemetry) System.nanoTime() else 0L
            synchronized(frameLock) {
                if (nativeHandle != 0L) {
                    if (!standaloneGba) {
                        nativeSetTouch(nativeHandle, touchDown, touchX, touchY)
                    }
                    nativeSetKeys(nativeHandle, keyMask)
                    nativeStepFrame(nativeHandle, pixels)
                    audioSamples = nativeDrainAudio(nativeHandle, audioBuf)
                    isGba = nativeIsGbaMode(nativeHandle)
                    if (slot2Mode == 3 && !isGba) {
                        rumbleNow = nativeIsRumbleActive(nativeHandle)
                    }
                }
            }
            if (slot2Mode == 3 && rumbleNow != lastRumbleActive) {
                lastRumbleActive = rumbleNow
                if (rumbleNow) {
                    try {
                        vibrator?.vibrate(VibrationEffect.createOneShot(45, VibrationEffect.DEFAULT_AMPLITUDE))
                    } catch (_: Exception) {
                    }
                }
            }
            if (showTelemetry) {
                workNsAcc += System.nanoTime() - frameStartNs
            }

            if (standaloneGba) {
                gbaShellView?.updatePixels(pixels)
            } else {
                dsShellView?.updatePixels(pixels)
            }
            if (audioSamples > 0) {
                try {
                    audioTrack?.write(audioBuf, 0, audioSamples, AudioTrack.WRITE_NON_BLOCKING)
                } catch (_: Exception) {
                }
            }
            frames++

            if (showTelemetry) {
                val now = System.nanoTime()
                val elapsedNs = now - lastFpsTime
                if (elapsedNs >= 500_000_000L) {
                    val instantFps = frames * 1_000_000_000.0 / elapsedNs
                    smoothedFps = if (smoothedFps == 0.0) instantFps else (smoothedFps * 0.6 + instantFps * 0.4)
                    val avgMs = (workNsAcc / frames.coerceAtLeast(1)) / 1_000_000.0
                    frames = 0
                    workNsAcc = 0L
                    lastFpsTime = now
                    val label = if (isGba) "GBA Mode" else "DS Mode"
                    val formatted = String.format(java.util.Locale.US, "%s • %.1f FPS • %.1f ms", label, smoothedFps, avgMs)
                    val color = when {
                        smoothedFps >= 55.0 -> UiTheme.ACCENT
                        smoothedFps >= 40.0 -> UiTheme.WARN
                        else -> UiTheme.DANGER
                    }
                    runOnUiThread {
                        fpsLabel.text = formatted
                        fpsLabel.setTextColor(color)
                    }
                }
            }

            nextDeadline += targetFrameNs
            val sleepNs = nextDeadline - System.nanoTime()
            if (sleepNs > 1_000_000L) {
                try {
                    Thread.sleep(sleepNs / 1_000_000L, (sleepNs % 1_000_000L).toInt())
                } catch (_: InterruptedException) {
                }
            } else if (sleepNs < -targetFrameNs * 2) {
                nextDeadline = System.nanoTime()
            }
        }
    }

    /**
     * Authentic charcoal Nintendo DS Lite clamshell layout:
     * - Upper half: centered LCD in rounded grey bezel + flanking 6-dot speaker grilles
     * - Hinge bar: tappable L/R shoulder caps + twin vertical status LEDs on R cap
     * - Lower half: bottom touch LCD, plus-shaped D-Pad with directional ticks,
     *   diamond ABXY glossy buttons, and stacked circular START / SELECT buttons.
     */
    private class DsLiteShellView(
        context: Context,
        private val displayFilter: Int,
        private val accentColor: Int,
        private val onTouchScreen: (Boolean, Int, Int) -> Unit,
        private val onKeysChanged: (Int) -> Unit
    ) : View(context) {
        private val topBitmap = Bitmap.createBitmap(SCREEN_W, SCREEN_H, Bitmap.Config.ARGB_8888)
        private val botBitmap = Bitmap.createBitmap(SCREEN_W, SCREEN_H, Bitmap.Config.ARGB_8888)
        private val bitmapLock = Any()
        private val srcRect = Rect(0, 0, SCREEN_W, SCREEN_H)

        // Layout rectangles (recomputed in onSizeChanged)
        private val upperShell = RectF()
        private val upperPath = Path()
        private val lowerShell = RectF()
        private val lowerPath = Path()
        private val topBezel = RectF()
        private val botBezel = RectF()
        private val topDst = RectF()
        private val botDst = RectF()
        private val hingeBar = RectF()
        private val lRect = RectF()
        private val rRect = RectF()
        private val lHit = RectF()
        private val rHit = RectF()
        private val lPath = Path()
        private val rPath = Path()
        private val ledCharge = RectF()
        private val ledPower = RectF()
        private val tmpRect = RectF()

        private var shellCorner = 24f
        private var bezelCorner = 8f
        private var wingW = 120f

        // D-Pad geometry
        private var dpadCx = 0f
        private var dpadCy = 0f
        private var dpadArmLen = 0f
        private var dpadArmThick = 0f
        private var dpadHitR = 0f
        private val dpadPath = Path()

        // ABXY & START/SELECT geometry
        private class CircleBtn(val bit: Int, val label: String, var cx: Float = 0f, var cy: Float = 0f, var r: Float = 0f, var hitR: Float = 0f)
        private val abxyBtns = arrayOf(
            CircleBtn(BIT_X, "X"),
            CircleBtn(BIT_Y, "Y"),
            CircleBtn(BIT_A, "A"),
            CircleBtn(BIT_B, "B")
        )
        private val startBtn = CircleBtn(BIT_START, "START")
        private val selectBtn = CircleBtn(BIT_SELECT, "SELECT")

        // Speaker grille dots (2 rows x 3 cols each side)
        private val speakerDots = ArrayList<Pair<Float, Float>>(12)
        private var speakerDotR = 3f

        // Multi-touch state
        private sealed class PointerTarget {
            object TouchScreen : PointerTarget()
            object DPad : PointerTarget()
            data class Key(val bit: Int) : PointerTarget()
        }
        private val pointers = HashMap<Int, PointerTarget>()
        private var dpadMask = 0
        private var currentKeyMask = 0

        // Paints
        private val screenPaint = Paint().apply { isFilterBitmap = displayFilter == 1 }
        private val scanPaint = Paint().apply {
            color = Color.argb(65, 0, 0, 0)
            strokeWidth = 1f
        }
        private val shellPaint = Paint(Paint.ANTI_ALIAS_FLAG)
        private val shellStroke = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            color = Color.rgb(32, 35, 39)
            strokeWidth = 2f
        }
        private val hingePaint = Paint(Paint.ANTI_ALIAS_FLAG)
        private val shoulderPaint = Paint(Paint.ANTI_ALIAS_FLAG)
        private val bezelPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.rgb(79, 84, 89)
        }
        private val bezelStroke = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            color = Color.rgb(38, 41, 45)
            strokeWidth = 2f
        }
        private val screenFramePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            color = Color.rgb(24, 26, 29)
            strokeWidth = 2f
        }
        private val speakerPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.rgb(12, 13, 15)
        }
        private val speakerHighlight = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.argb(40, 255, 255, 255)
        }
        private val dpadPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.rgb(18, 20, 23)
        }
        private val dpadPressedPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.rgb(38, 42, 48)
        }
        private val dpadWellPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.rgb(10, 11, 13)
        }
        private val dpadTickPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.rgb(218, 222, 228)
        }
        private val btnPaint = Paint(Paint.ANTI_ALIAS_FLAG)
        private val btnRimPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            color = Color.rgb(10, 11, 13)
            strokeWidth = 2f
        }
        private val activeRingPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            color = accentColor
            strokeWidth = 3f
        }
        private val labelPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.argb(210, 226, 230, 236)
            textAlign = Paint.Align.CENTER
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
        }
        private val smallLabelPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.argb(195, 210, 215, 222)
            textAlign = Paint.Align.LEFT
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
        }
        private val ledFramePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.rgb(26, 28, 32)
        }
        private val ledChargePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.rgb(149, 153, 157)
        }
        private val ledPowerPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.rgb(138, 155, 100)
        }
        private val seamPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.rgb(24, 26, 30)
            strokeWidth = 2f
        }
        private var overlayBitmap: Bitmap? = null

        fun updatePixels(combined: IntArray) {
            synchronized(bitmapLock) {
                topBitmap.setPixels(combined, 0, SCREEN_W, 0, 0, SCREEN_W, SCREEN_H)
                botBitmap.setPixels(combined, SCREEN_W * SCREEN_H, SCREEN_W, 0, 0, SCREEN_W, SCREEN_H)
            }
            postInvalidate()
        }

        override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
            super.onSizeChanged(w, h, oldw, oldh)
            if (w <= 0 || h <= 0) return

            // Reserve slim margin at top for Back + mode/FPS overlay.
            val topSafe = (h * 0.048f).coerceIn(48f, 84f)
            val padX = (w * 0.012f).coerceAtLeast(6f)
            val padBot = (h * 0.010f).coerceAtLeast(6f)
            val availW = (w - padX * 2f).coerceAtLeast(100f)
            val availH = (h - topSafe - padBot).coerceAtLeast(100f)

            val isPortrait = h > w
            val shellW: Float
            val shellH: Float
            if (isPortrait) {
                // Full-resolution portrait fit: fills the phone height & width seamlessly.
                shellW = availW
                shellH = availH
            } else {
                // Classic clamshell aspect ratio in landscape.
                val ratioHToW = 1.24f
                shellW = min(availW, availH / ratioHToW)
                shellH = shellW * ratioHToW
            }
            val shellLeft = (w - shellW) * 0.5f
            val shellTop = topSafe + (availH - shellH) * 0.5f
            val shellRight = shellLeft + shellW

            shellCorner = shellW * 0.045f
            bezelCorner = shellW * 0.016f

            val hingeGap = (shellH * 0.006f).coerceIn(4f, 10f)
            val hingeH = if (isPortrait) (shellH * 0.048f).coerceIn(52f, 80f) else shellH * 0.064f
            val upperH = if (isPortrait) {
                (shellH - hingeGap - hingeH) * 0.405f
            } else {
                (shellH - hingeGap - hingeH) * 0.485f
            }
            val lowerBodyH = shellH - hingeGap - hingeH - upperH

            upperShell.set(shellLeft, shellTop, shellRight, shellTop + upperH)
            val hingeTop = upperShell.bottom + hingeGap
            hingeBar.set(shellLeft, hingeTop, shellRight, hingeTop + hingeH)
            lowerShell.set(shellLeft, hingeTop, shellRight, hingeTop + hingeH + lowerBodyH)

            upperPath.reset()
            upperPath.addRoundRect(
                upperShell,
                floatArrayOf(shellCorner, shellCorner, shellCorner, shellCorner, 4f, 4f, 4f, 4f),
                Path.Direction.CW
            )
            lowerPath.reset()
            lowerPath.addRoundRect(
                lowerShell,
                floatArrayOf(shellCorner * 0.72f, shellCorner * 0.72f, shellCorner * 0.72f, shellCorner * 0.72f, shellCorner, shellCorner, shellCorner, shellCorner),
                Path.Direction.CW
            )

            val centerX = (shellLeft + shellRight) * 0.5f
            val fLcdW: Float
            val fLcdH: Float
            val bezelPadX: Float
            val bezelPadY: Float
            val fBezelW: Float
            val fBezelH: Float

            if (isPortrait) {
                // Maximize crisp DS screens to match tall modern phone aspect ratios.
                val maxByW = shellW * 0.80f
                val maxByH = (upperShell.height() * 0.82f) * (SCREEN_W.toFloat() / SCREEN_H.toFloat())
                fLcdW = min(maxByW, maxByH)
                fLcdH = fLcdW * (SCREEN_H.toFloat() / SCREEN_W.toFloat())
                bezelPadX = shellW * 0.020f
                bezelPadY = shellW * 0.020f
                fBezelW = fLcdW + bezelPadX * 2f
                fBezelH = fLcdH + bezelPadY * 2f

                topBezel.set(
                    centerX - fBezelW * 0.5f,
                    upperShell.centerY() - fBezelH * 0.5f,
                    centerX + fBezelW * 0.5f,
                    upperShell.centerY() + fBezelH * 0.5f
                )
                topDst.set(
                    topBezel.centerX() - fLcdW * 0.5f,
                    topBezel.centerY() - fLcdH * 0.5f,
                    topBezel.centerX() + fLcdW * 0.5f,
                    topBezel.centerY() + fLcdH * 0.5f
                )

                val botScreenTop = hingeBar.bottom + (lowerShell.height() - hingeH) * 0.045f
                botBezel.set(
                    centerX - fBezelW * 0.5f,
                    botScreenTop,
                    centerX + fBezelW * 0.5f,
                    botScreenTop + fBezelH
                )
                botDst.set(
                    botBezel.centerX() - fLcdW * 0.5f,
                    botBezel.centerY() - fLcdH * 0.5f,
                    botBezel.centerX() + fLcdW * 0.5f,
                    botBezel.centerY() + fLcdH * 0.5f
                )

                wingW = (topBezel.left - shellLeft).coerceAtLeast(36f)
            } else {
                val lcdW = shellW * 0.575f
                val lcdH = lcdW * (SCREEN_H.toFloat() / SCREEN_W.toFloat())
                val rawPad = shellW * 0.022f
                val rawBezelH = lcdH + rawPad * 2f
                val maxBezelHUpper = upperShell.height() * 0.84f
                val finalScale = if (rawBezelH > maxBezelHUpper) maxBezelHUpper / rawBezelH else 1f
                fLcdW = lcdW * finalScale
                fLcdH = lcdH * finalScale
                bezelPadX = rawPad * finalScale
                bezelPadY = rawPad * finalScale
                fBezelW = fLcdW + bezelPadX * 2f
                fBezelH = fLcdH + bezelPadY * 2f

                topBezel.set(
                    centerX - fBezelW * 0.5f,
                    upperShell.centerY() - fBezelH * 0.5f + upperShell.height() * 0.015f,
                    centerX + fBezelW * 0.5f,
                    upperShell.centerY() + fBezelH * 0.5f + upperShell.height() * 0.015f
                )
                topDst.set(
                    topBezel.centerX() - fLcdW * 0.5f,
                    topBezel.centerY() - fLcdH * 0.5f,
                    topBezel.centerX() + fLcdW * 0.5f,
                    topBezel.centerY() + fLcdH * 0.5f
                )
                val lowerControlsCenterY = hingeBar.bottom + (lowerShell.bottom - hingeBar.bottom) * 0.5f
                botBezel.set(
                    centerX - fBezelW * 0.5f,
                    lowerControlsCenterY - fBezelH * 0.5f,
                    centerX + fBezelW * 0.5f,
                    lowerControlsCenterY + fBezelH * 0.5f
                )
                botDst.set(
                    botBezel.centerX() - fLcdW * 0.5f,
                    botBezel.centerY() - fLcdH * 0.5f,
                    botBezel.centerX() + fLcdW * 0.5f,
                    botBezel.centerY() + fLcdH * 0.5f
                )
                wingW = (topBezel.left - shellLeft).coerceAtLeast(40f)
            }

            // Shoulder caps (L on left, R on right of hinge bar)
            val capW = if (isPortrait) (shellW * 0.22f) else (wingW * 0.96f).coerceAtLeast(60f)
            lRect.set(shellLeft, hingeBar.top, shellLeft + capW, hingeBar.bottom)
            rRect.set(shellRight - capW, hingeBar.top, shellRight, hingeBar.bottom)
            lHit.set(lRect.left - 8f, lRect.top - hingeH * 0.45f, lRect.right + 14f, lRect.bottom + hingeH * 0.35f)
            rHit.set(rRect.left - 14f, rRect.top - hingeH * 0.45f, rRect.right + 8f, rRect.bottom + hingeH * 0.35f)

            lPath.reset()
            lPath.addRoundRect(
                lRect,
                floatArrayOf(shellCorner * 0.72f, shellCorner * 0.72f, 0f, 0f, 0f, 0f, 0f, 0f),
                Path.Direction.CW
            )
            rPath.reset()
            rPath.addRoundRect(
                rRect,
                floatArrayOf(0f, 0f, shellCorner * 0.72f, shellCorner * 0.72f, 0f, 0f, 0f, 0f),
                Path.Direction.CW
            )

            // Twin vertical status LEDs on R shoulder cap
            val ledW = (capW * 0.080f).coerceIn(6f, 13f)
            val ledH = (hingeH * 0.58f).coerceIn(16f, 40f)
            val ledGap = ledW * 0.55f
            val ledCx = rRect.centerX() - capW * 0.04f
            val ledCy = rRect.centerY()
            ledCharge.set(ledCx - ledGap * 0.5f - ledW, ledCy - ledH * 0.5f, ledCx - ledGap * 0.5f, ledCy + ledH * 0.5f)
            ledPower.set(ledCx + ledGap * 0.5f, ledCy - ledH * 0.5f, ledCx + ledGap * 0.5f + ledW, ledCy + ledH * 0.5f)

            // 6-dot speaker grilles flanking upper screen (2 rows x 3 cols)
            speakerDots.clear()
            speakerDotR = (wingW * 0.062f).coerceIn(3f, 6.5f)
            val spColGap = speakerDotR * 3.4f
            val spRowGap = speakerDotR * 3.6f
            val spLeftCx = shellLeft + wingW * 0.5f
            val spRightCx = shellRight - wingW * 0.5f
            val spCy = topBezel.centerY()
            for (sideCx in floatArrayOf(spLeftCx, spRightCx)) {
                for (row in -1..1 step 2) {
                    for (col in -1..1) {
                        speakerDots.add(Pair(sideCx + col * spColGap, spCy + row * spRowGap * 0.5f))
                    }
                }
            }

            if (isPortrait) {
                // Spacious ergonomic thumb deck directly beneath the large bottom touch LCD.
                val deckTop = botBezel.bottom + shellH * 0.012f
                val deckBot = lowerShell.bottom - shellH * 0.016f
                val deckH = (deckBot - deckTop).coerceAtLeast(120f)
                val deckCy = (deckTop + deckBot) * 0.5f

                // Large plus-shaped D-Pad on lower left
                val dpadOuter = min(shellW * 0.28f, deckH * 0.72f)
                dpadCx = shellLeft + shellW * 0.22f
                dpadCy = deckCy
                dpadArmLen = dpadOuter * 0.5f
                dpadArmThick = dpadOuter * 0.32f
                dpadHitR = dpadArmLen * 1.38f

                // Large glossy diamond ABXY on lower right
                val abxySpread = min(shellW * 0.095f, deckH * 0.24f)
                val abxyR = (abxySpread * 0.52f).coerceIn(18f, 36f)
                val abxyHitR = abxySpread * 0.74f
                val rightCx = shellRight - shellW * 0.22f
                abxyBtns[0].apply { cx = rightCx; cy = deckCy - abxySpread; r = abxyR; hitR = abxyHitR } // X
                abxyBtns[1].apply { cx = rightCx - abxySpread; cy = deckCy; r = abxyR; hitR = abxyHitR } // Y
                abxyBtns[2].apply { cx = rightCx + abxySpread; cy = deckCy; r = abxyR; hitR = abxyHitR } // A
                abxyBtns[3].apply { cx = rightCx; cy = deckCy + abxySpread; r = abxyR; hitR = abxyHitR } // B

                // Stacked circular START / SELECT neatly centered between D-Pad & ABXY
                val ssR = (shellW * 0.024f).coerceIn(10f, 18f)
                val ssHitR = ssR * 2.15f
                val ssX = centerX - ssR * 1.6f
                startBtn.apply { cx = ssX; cy = deckCy - ssR * 2.1f; r = ssR; hitR = ssHitR }
                selectBtn.apply { cx = ssX; cy = deckCy + ssR * 2.1f; r = ssR; hitR = ssHitR }

                labelPaint.textSize = (abxyR * 0.88f).coerceIn(14f, 26f)
                smallLabelPaint.textSize = (shellW * 0.025f).coerceIn(11f, 18f)
            } else {
                // Classic flanking DS Lite controls for landscape orientation
                dpadCx = shellLeft + wingW * 0.5f
                dpadCy = botBezel.centerY() - botBezel.height() * 0.04f
                val dpadOuter = (wingW * 0.78f).coerceAtLeast(60f)
                dpadArmLen = dpadOuter * 0.5f
                dpadArmThick = dpadOuter * 0.32f
                dpadHitR = dpadArmLen * 1.4f

                val rightCx = shellRight - wingW * 0.5f
                val abxyCy = botBezel.centerY() - botBezel.height() * 0.08f
                val abxySpread = (wingW * 0.27f).coerceAtLeast(20f)
                val abxyR = (wingW * 0.132f).coerceIn(11f, 26f)
                val abxyHitR = abxySpread * 0.76f
                abxyBtns[0].apply { cx = rightCx; cy = abxyCy - abxySpread; r = abxyR; hitR = abxyHitR } // X
                abxyBtns[1].apply { cx = rightCx - abxySpread; cy = abxyCy; r = abxyR; hitR = abxyHitR } // Y
                abxyBtns[2].apply { cx = rightCx + abxySpread; cy = abxyCy; r = abxyR; hitR = abxyHitR } // A
                abxyBtns[3].apply { cx = rightCx; cy = abxyCy + abxySpread; r = abxyR; hitR = abxyHitR } // B

                val ssR = (wingW * 0.072f).coerceIn(6f, 15f)
                val ssHitR = ssR * 2.15f
                val ssX = rightCx - wingW * 0.24f
                val startY = abxyCy + abxySpread + abxyR + (lowerShell.bottom - (abxyCy + abxySpread + abxyR)) * 0.34f
                val selectY = startY + (ssR * 3.1f).coerceAtLeast(24f)
                startBtn.apply { cx = ssX; cy = startY; r = ssR; hitR = ssHitR }
                selectBtn.apply { cx = ssX; cy = selectY.coerceAtMost(lowerShell.bottom - ssR - 8f); r = ssR; hitR = ssHitR }

                labelPaint.textSize = (abxyR * 0.92f).coerceIn(10f, 22f)
                smallLabelPaint.textSize = (wingW * 0.095f).coerceIn(8f, 16f)
            }

            val cr = dpadArmThick * 0.16f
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

            // Shaders tuned to photo's charcoal DS Lite tones
            shellPaint.shader = LinearGradient(
                0f, shellTop, 0f, lowerShell.bottom,
                intArrayOf(Color.rgb(67, 71, 76), Color.rgb(60, 64, 68), Color.rgb(54, 57, 61)),
                floatArrayOf(0f, 0.5f, 1f),
                Shader.TileMode.CLAMP
            )
            hingePaint.shader = LinearGradient(
                0f, hingeBar.top, 0f, hingeBar.bottom,
                intArrayOf(Color.rgb(74, 78, 83), Color.rgb(57, 61, 65), Color.rgb(42, 45, 49)),
                floatArrayOf(0f, 0.45f, 1f),
                Shader.TileMode.CLAMP
            )

            // Build cached Scanlines / LCD Grid overlay for both screens
            overlayBitmap?.recycle()
            overlayBitmap = if ((displayFilter == 2 || displayFilter == 3) && fLcdW >= 2f && fLcdH >= 2f) {
                val bmp = Bitmap.createBitmap(
                    fLcdW.toInt().coerceAtLeast(1),
                    fLcdH.toInt().coerceAtLeast(1),
                    Bitmap.Config.ARGB_8888
                )
                val c = Canvas(bmp)
                val stepY = bmp.height.toFloat() / SCREEN_H
                if (stepY >= 2f) {
                    var y = 0f
                    while (y < bmp.height) {
                        c.drawLine(0f, y, bmp.width.toFloat(), y, scanPaint)
                        y += stepY
                    }
                }
                if (displayFilter == 3) {
                    val stepX = bmp.width.toFloat() / SCREEN_W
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

            // Upper & lower charcoal shell halves
            canvas.drawPath(upperPath, shellPaint)
            canvas.drawPath(upperPath, shellStroke)
            canvas.drawPath(lowerPath, shellPaint)
            canvas.drawPath(lowerPath, shellStroke)

            // Hinge barrel & L / R shoulder caps
            canvas.drawRect(lRect.right, hingeBar.top, rRect.left, hingeBar.bottom, hingePaint)
            drawShoulderCap(canvas, lPath, lRect, "L", (currentKeyMask and (1 shl BIT_L)) != 0)
            drawShoulderCap(canvas, rPath, rRect, "R", (currentKeyMask and (1 shl BIT_R)) != 0)
            canvas.drawLine(lRect.right, hingeBar.top, lRect.right, hingeBar.bottom, seamPaint)
            canvas.drawLine(rRect.left, hingeBar.top, rRect.left, hingeBar.bottom, seamPaint)
            canvas.drawLine(hingeBar.left, hingeBar.bottom, hingeBar.right, hingeBar.bottom, seamPaint)

            // Twin vertical LEDs on R shoulder cap
            drawLed(canvas, ledCharge, ledChargePaint)
            drawLed(canvas, ledPower, ledPowerPaint)

            // Screen bezels
            canvas.drawRoundRect(topBezel, bezelCorner, bezelCorner, bezelPaint)
            canvas.drawRoundRect(topBezel, bezelCorner, bezelCorner, bezelStroke)
            canvas.drawRoundRect(botBezel, bezelCorner, bezelCorner, bezelPaint)
            canvas.drawRoundRect(botBezel, bezelCorner, bezelCorner, bezelStroke)

            // Live DS / GBA LCD framebuffers
            synchronized(bitmapLock) {
                canvas.drawBitmap(topBitmap, srcRect, topDst, screenPaint)
                canvas.drawBitmap(botBitmap, srcRect, botDst, screenPaint)
            }
            overlayBitmap?.let { ov ->
                canvas.drawBitmap(ov, null, topDst, null)
                canvas.drawBitmap(ov, null, botDst, null)
            }
            canvas.drawRect(topDst, screenFramePaint)
            canvas.drawRect(botDst, screenFramePaint)

            // 6-dot speaker grilles flanking upper screen
            for ((dx, dy) in speakerDots) {
                canvas.drawCircle(dx, dy + 1f, speakerDotR, speakerHighlight)
                canvas.drawCircle(dx, dy, speakerDotR, speakerPaint)
            }

            // Plus-shaped D-Pad with directional notch tick marks
            drawDPad(canvas)

            // Glossy diamond ABXY buttons
            for (btn in abxyBtns) {
                drawCircleButton(canvas, btn, showCenterLabel = true)
            }

            // Stacked START / SELECT circular buttons with crisp side labels
            drawCircleButton(canvas, startBtn, showCenterLabel = false)
            drawCircleButton(canvas, selectBtn, showCenterLabel = false)
            val labelOffsetY = (smallLabelPaint.descent() + smallLabelPaint.ascent()) * 0.5f
            val labelGap = (startBtn.r * 0.55f).coerceIn(6f, 14f)
            canvas.drawText(
                "START",
                startBtn.cx + startBtn.r + labelGap,
                startBtn.cy - labelOffsetY,
                smallLabelPaint
            )
            canvas.drawText(
                "SELECT",
                selectBtn.cx + selectBtn.r + labelGap,
                selectBtn.cy - labelOffsetY,
                smallLabelPaint
            )
        }

        private fun drawShoulderCap(canvas: Canvas, path: Path, rect: RectF, text: String, pressed: Boolean) {
            shoulderPaint.color = if (pressed) Color.rgb(92, 98, 106) else Color.rgb(68, 72, 77)
            canvas.drawPath(path, shoulderPaint)
            if (pressed) {
                canvas.drawPath(path, activeRingPaint)
            }
            val oldAlign = labelPaint.textAlign
            val oldSize = labelPaint.textSize
            val oldColor = labelPaint.color
            labelPaint.textSize = (rect.height() * 0.34f).coerceIn(10f, 18f)
            labelPaint.color = if (pressed) accentColor else Color.argb(175, 215, 220, 228)
            val cy = rect.centerY() - (labelPaint.descent() + labelPaint.ascent()) * 0.5f
            val tx = if (text == "L") rect.centerX() else rect.left + rect.width() * 0.22f
            canvas.drawText(text, tx, cy, labelPaint)
            labelPaint.textAlign = oldAlign
            labelPaint.textSize = oldSize
            labelPaint.color = oldColor
        }

        private fun drawLed(canvas: Canvas, rect: RectF, fill: Paint) {
            tmpRect.set(rect.left - 1.5f, rect.top - 1.5f, rect.right + 1.5f, rect.bottom + 1.5f)
            canvas.drawRoundRect(tmpRect, 2f, 2f, ledFramePaint)
            canvas.drawRoundRect(rect, 1.5f, 1.5f, fill)
        }

        private fun drawDPad(canvas: Canvas) {
            canvas.drawPath(dpadPath, if (dpadMask != 0) dpadPressedPaint else dpadPaint)
            // Subtle center pivot dimple
            canvas.drawCircle(dpadCx, dpadCy, dpadArmThick * 0.26f, dpadWellPaint)

            // Crisp directional notch ticks matching the reference photo
            val tw = (dpadArmThick * 0.14f).coerceIn(2f, 5f)
            val tl = (dpadArmLen * 0.34f).coerceIn(8f, 22f)
            val offset = dpadArmLen * 0.58f

            // Up
            drawTick(canvas, dpadCx - tw * 0.5f, dpadCy - offset - tl * 0.5f, dpadCx + tw * 0.5f, dpadCy - offset + tl * 0.5f, (dpadMask and (1 shl BIT_UP)) != 0)
            // Down
            drawTick(canvas, dpadCx - tw * 0.5f, dpadCy + offset - tl * 0.5f, dpadCx + tw * 0.5f, dpadCy + offset + tl * 0.5f, (dpadMask and (1 shl BIT_DOWN)) != 0)
            // Left
            drawTick(canvas, dpadCx - offset - tl * 0.5f, dpadCy - tw * 0.5f, dpadCx - offset + tl * 0.5f, dpadCy + tw * 0.5f, (dpadMask and (1 shl BIT_LEFT)) != 0)
            // Right
            drawTick(canvas, dpadCx + offset - tl * 0.5f, dpadCy - tw * 0.5f, dpadCx + offset + tl * 0.5f, dpadCy + tw * 0.5f, (dpadMask and (1 shl BIT_RIGHT)) != 0)
        }

        private fun drawTick(canvas: Canvas, l: Float, t: Float, r: Float, b: Float, pressed: Boolean) {
            dpadTickPaint.color = if (pressed) accentColor else Color.rgb(218, 222, 228)
            tmpRect.set(l, t, r, b)
            canvas.drawRoundRect(tmpRect, 1.5f, 1.5f, dpadTickPaint)
        }

        private fun drawCircleButton(canvas: Canvas, btn: CircleBtn, showCenterLabel: Boolean) {
            val pressed = (currentKeyMask and (1 shl btn.bit)) != 0
            btnPaint.shader = RadialGradient(
                btn.cx - btn.r * 0.28f,
                btn.cy - btn.r * 0.30f,
                btn.r * 1.25f,
                if (pressed) Color.rgb(74, 79, 86) else Color.rgb(48, 52, 57),
                Color.rgb(12, 13, 16),
                Shader.TileMode.CLAMP
            )
            canvas.drawCircle(btn.cx, btn.cy, btn.r, btnPaint)
            canvas.drawCircle(btn.cx, btn.cy, btn.r, if (pressed) activeRingPaint else btnRimPaint)
            if (showCenterLabel) {
                labelPaint.color = if (pressed) accentColor else Color.argb(185, 226, 230, 236)
                val ty = btn.cy - (labelPaint.descent() + labelPaint.ascent()) * 0.5f
                canvas.drawText(btn.label, btn.cx, ty, labelPaint)
            }
        }

        private fun classifyPointer(x: Float, y: Float): PointerTarget? {
            if (x >= botDst.left && x < botDst.right && y >= botDst.top && y < botDst.bottom) {
                return PointerTarget.TouchScreen
            }
            if (lHit.contains(x, y)) return PointerTarget.Key(BIT_L)
            if (rHit.contains(x, y)) return PointerTarget.Key(BIT_R)
            if (hypot(x - dpadCx, y - dpadCy) <= dpadHitR) return PointerTarget.DPad
            var bestBtn: CircleBtn? = null
            var bestDist = Float.MAX_VALUE
            for (btn in abxyBtns) {
                val d = hypot(x - btn.cx, y - btn.cy)
                if (d <= btn.hitR && d < bestDist) {
                    bestDist = d
                    bestBtn = btn
                }
            }
            if (bestBtn != null) return PointerTarget.Key(bestBtn.bit)
            if (hypot(x - startBtn.cx, y - startBtn.cy) <= startBtn.hitR) {
                return PointerTarget.Key(BIT_START)
            }
            if (hypot(x - selectBtn.cx, y - selectBtn.cy) <= selectBtn.hitR) {
                return PointerTarget.Key(BIT_SELECT)
            }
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

        private fun sendTouch(x: Float, y: Float) {
            val tx = (((x - botDst.left) / botDst.width()) * SCREEN_W).toInt().coerceIn(0, SCREEN_W - 1)
            val ty = (((y - botDst.top) / botDst.height()) * SCREEN_H).toInt().coerceIn(0, SCREEN_H - 1)
            onTouchScreen(true, tx, ty)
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
            var hasTouchPointer = false
            var touchPx = 0f
            var touchPy = 0f

            when (event.actionMasked) {
                MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> {
                    val idx = event.actionIndex
                    val pid = event.getPointerId(idx)
                    classifyPointer(event.getX(idx), event.getY(idx))?.let { target ->
                        pointers[pid] = target
                    }
                }
                MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> {
                    val pid = event.getPointerId(event.actionIndex)
                    pointers.remove(pid)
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
                val x = event.getX(i)
                val y = event.getY(i)
                when (pointers[pid]) {
                    is PointerTarget.TouchScreen -> {
                        hasTouchPointer = true
                        touchPx = x
                        touchPy = y
                    }
                    is PointerTarget.DPad -> {
                        nextDPad = nextDPad or computeDPadMask(x, y)
                    }
                    else -> {}
                }
            }

            if (hasTouchPointer) {
                sendTouch(touchPx, touchPy)
            } else {
                onTouchScreen(false, 0, 0)
            }
            rebuildKeyMask(nextDPad)
            return true
        }
    }

    private external fun nativeCreate(
        dsZipPath: String,
        gbaBiosPath: String,
        utcOffsetSecs: Int
    ): Long
    private external fun nativeCreateGba(
        gbaBiosPath: String,
        gbaCartPath: String
    ): Long
    private external fun nativeSetSlot2Mode(handle: Long, mode: Int)
    private external fun nativeIsRumbleActive(handle: Long): Boolean
    private external fun nativeInsertSlot1(handle: Long, romPath: String): String
    private external fun nativeBootSlot1(handle: Long, romPath: String): String
    private external fun nativeInsertGbaCart(handle: Long, romPath: String): String
    private external fun nativeIsGbaMode(handle: Long): Boolean
    private external fun nativeLastError(): String
    private external fun nativeDestroy(handle: Long)
    private external fun nativeStepFrame(handle: Long, pixels: IntArray)
    private external fun nativeSetTouch(handle: Long, down: Boolean, x: Int, y: Int)
    private external fun nativeSetKeys(handle: Long, mask: Int)
    private external fun nativeDrainAudio(handle: Long, out: ShortArray): Int

    companion object {
        const val EXTRA_DS_ZIP_PATH = "ds_zip_path"
        const val EXTRA_GBA_BIOS_PATH = "gba_bios_path"
        const val EXTRA_GBA_CART_PATH = "gba_cart_path"
        const val EXTRA_SLOT1_ROM_PATH = "slot1_rom_path"
        const val EXTRA_SLOT1_DIRECT_BOOT = "slot1_direct_boot"
        const val EXTRA_SLOT2_MODE = "slot2_mode"
        const val EXTRA_HYBRID_DIR = "hybrid_dir"
        const val EXTRA_STANDALONE_GBA = "standalone_gba"
        const val EXTRA_UTC_OFFSET_SECS = "utc_offset_secs"
        const val EXTRA_DISPLAY_FILTER = "display_filter"
        const val EXTRA_BUTTON_SKIN = "button_skin"
        private const val SCREEN_W = 256
        private const val SCREEN_H = 192
        private const val SAMPLE_RATE = 32728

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
        private const val BIT_X = 10
        private const val BIT_Y = 11

        init {
            System.loadLibrary("hybridemu_core")
        }
    }
}
