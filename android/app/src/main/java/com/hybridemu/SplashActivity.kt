package com.hybridemu

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTrack
import android.os.Build
import android.os.Bundle
import android.view.MotionEvent
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController

/**
 * Displays the Rust-rendered HybridEmu startup animation and plays the
 * Rust-synthesized stereo chime. Tapping anywhere skips immediately.
 */
class SplashActivity : Activity() {
    private var nativeHandle: Long = 0L
    @Volatile private var running = false
    @Volatile private var navigated = false
    private var animThread: Thread? = null
    private var audioTrack: AudioTrack? = null
    private lateinit var splashView: SplashView

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        splashView = SplashView(this) { skipToMain() }
        setContentView(splashView)
        hideSystemBars()

        nativeHandle = nativeSplashCreate()
        audioTrack = createAudioTrack()
    }

    override fun onResume() {
        super.onResume()
        hideSystemBars()
        if (nativeHandle != 0L && !running && !navigated) {
            try {
                audioTrack?.play()
            } catch (_: IllegalStateException) {
            }
            running = true
            animThread = Thread(::animLoop, "HybridEmu-Splash").also { it.start() }
        }
    }

    override fun onPause() {
        stopAnim()
        try {
            audioTrack?.pause()
            audioTrack?.flush()
        } catch (_: IllegalStateException) {
        }
        super.onPause()
    }

    override fun onDestroy() {
        stopAnim()
        audioTrack?.let {
            try {
                it.release()
            } catch (_: Exception) {
            }
        }
        audioTrack = null
        if (nativeHandle != 0L) {
            nativeSplashDestroy(nativeHandle)
            nativeHandle = 0L
        }
        super.onDestroy()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) hideSystemBars()
    }

    private fun stopAnim() {
        running = false
        animThread?.let {
            try {
                it.join(400)
            } catch (_: InterruptedException) {
            }
        }
        animThread = null
    }

    private fun skipToMain() {
        if (navigated) return
        navigated = true
        running = false
        runOnUiThread {
            startActivity(Intent(this, MainActivity::class.java))
            overridePendingTransition(android.R.anim.fade_in, android.R.anim.fade_out)
            finish()
        }
    }

    private fun animLoop() {
        val pixels = IntArray(SPLASH_W * SPLASH_H)
        val audio = ShortArray(2048)
        val frameNs = 16_666_667L
        var nextDeadline = System.nanoTime()

        while (running && nativeHandle != 0L) {
            val res = nativeSplashStep(nativeHandle, pixels, audio)
            val finished = res < 0
            val samples = if (finished) -(res + 1) else res

            splashView.updatePixels(pixels)
            if (samples > 0) {
                try {
                    audioTrack?.write(audio, 0, samples, AudioTrack.WRITE_NON_BLOCKING)
                } catch (_: Exception) {
                }
            }
            if (finished) {
                // Brief pause to let audio tail finish smoothly
                try {
                    Thread.sleep(160)
                } catch (_: InterruptedException) {
                }
                skipToMain()
                break
            }

            nextDeadline += frameNs
            val waitNs = nextDeadline - System.nanoTime()
            if (waitNs > 1_000_000L) {
                try {
                    Thread.sleep(waitNs / 1_000_000L, (waitNs % 1_000_000L).toInt())
                } catch (_: InterruptedException) {
                }
            } else if (waitNs < -frameNs * 2) {
                nextDeadline = System.nanoTime()
            }
        }
    }

    private fun createAudioTrack(): AudioTrack? {
        return try {
            val minBytes = AudioTrack.getMinBufferSize(
                SAMPLE_RATE,
                AudioFormat.CHANNEL_OUT_STEREO,
                AudioFormat.ENCODING_PCM_16BIT
            )
            AudioTrack.Builder()
                .setAudioAttributes(
                    AudioAttributes.Builder()
                        .setUsage(AudioAttributes.USAGE_GAME)
                        .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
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
                .setBufferSizeInBytes(maxOf(minBytes, 8 * 546 * 4))
                .build()
        } catch (_: Exception) {
            null
        }
    }

    @Suppress("DEPRECATION")
    private fun hideSystemBars() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            window.insetsController?.let { c ->
                c.hide(WindowInsets.Type.navigationBars() or WindowInsets.Type.statusBars())
                c.systemBarsBehavior = WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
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

    private class SplashView(
        context: Context,
        private val onTapSkip: () -> Unit
    ) : View(context) {
        private val bmp = Bitmap.createBitmap(SPLASH_W, SPLASH_H, Bitmap.Config.ARGB_8888)
        private val lock = Any()
        private val src = Rect(0, 0, SPLASH_W, SPLASH_H)
        private val dst = RectF()
        private val paint = Paint().apply { isFilterBitmap = true }

        fun updatePixels(pixels: IntArray) {
            synchronized(lock) {
                bmp.setPixels(pixels, 0, SPLASH_W, 0, 0, SPLASH_W, SPLASH_H)
            }
            postInvalidate()
        }

        override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
            super.onSizeChanged(w, h, oldw, oldh)
            val scale = maxOf(w.toFloat() / SPLASH_W, h.toFloat() / SPLASH_H)
            val dw = SPLASH_W * scale
            val dh = SPLASH_H * scale
            val left = (w - dw) * 0.5f
            val top = (h - dh) * 0.5f
            dst.set(left, top, left + dw, top + dh)
        }

        override fun onDraw(canvas: Canvas) {
            canvas.drawColor(Color.rgb(17, 21, 28))
            synchronized(lock) {
                canvas.drawBitmap(bmp, src, dst, paint)
            }
        }

        override fun onTouchEvent(event: MotionEvent): Boolean {
            if (event.actionMasked == MotionEvent.ACTION_DOWN) {
                onTapSkip()
                return true
            }
            return super.onTouchEvent(event)
        }
    }

    private external fun nativeSplashCreate(): Long
    private external fun nativeSplashStep(handle: Long, pixels: IntArray, audioOut: ShortArray): Int
    private external fun nativeSplashDestroy(handle: Long)

    companion object {
        private const val SPLASH_W = 288
        private const val SPLASH_H = 512
        private const val SAMPLE_RATE = 32728

        init {
            System.loadLibrary("hybridemu_core")
        }
    }
}
