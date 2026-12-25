package com.hybridemu

import android.app.Activity
import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.os.Build
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.widget.ArrayAdapter
import android.widget.TextView

object UiTheme {
    val BG_TOP = Color.parseColor("#0B0F17")
    val BG_MID = Color.parseColor("#111722")
    val BG_BOTTOM = Color.parseColor("#0D121A")

    val SURFACE = Color.parseColor("#18202D")
    val SURFACE_ALT = Color.parseColor("#1E2838")
    val SURFACE_PRESS = Color.parseColor("#2A364B")
    val BORDER = Color.parseColor("#263144")

    val TEXT_PRIMARY = Color.parseColor("#F1F5F9")
    val TEXT_SECONDARY = Color.parseColor("#94A3B8")
    val TEXT_MUTED = Color.parseColor("#64748B")

    val ACCENT = Color.parseColor("#6FE7C8")
    val ACCENT_DARK = Color.parseColor("#0A1F1A")
    val ACCENT_BG = Color.parseColor("#18332E")
    val ACCENT_BORDER = Color.parseColor("#2B6357")
    val ACCENT_RIPPLE = Color.parseColor("#446FE7C8")

    val WARN = Color.parseColor("#F5C469")
    val WARN_BG = Color.parseColor("#332917")
    val WARN_BORDER = Color.parseColor("#634B22")

    val DANGER = Color.parseColor("#F87171")
    val DANGER_BG = Color.parseColor("#351D22")
    val DANGER_BORDER = Color.parseColor("#6B2D38")

    val NEUTRAL_BG = Color.parseColor("#202938")
    val NEUTRAL_BORDER = Color.parseColor("#303C52")

    fun dp(context: Context, value: Int): Int =
        (value * context.resources.displayMetrics.density).toInt()

    fun dpf(context: Context, value: Float): Float =
        value * context.resources.displayMetrics.density

    fun backgroundGradient(): GradientDrawable =
        GradientDrawable(
            GradientDrawable.Orientation.TOP_BOTTOM,
            intArrayOf(BG_TOP, BG_MID, BG_BOTTOM)
        )

    fun cardDrawable(
        context: Context,
        radiusDp: Float = 20f,
        fillColor: Int = SURFACE,
        strokeColor: Int = BORDER,
        strokeWidthDp: Float = 1f
    ): GradientDrawable =
        GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            cornerRadius = dpf(context, radiusDp)
            setColor(fillColor)
            if (strokeWidthDp > 0f && strokeColor != Color.TRANSPARENT) {
                setStroke(dpf(context, strokeWidthDp).toInt().coerceAtLeast(1), strokeColor)
            }
        }

    fun rippleCard(
        context: Context,
        radiusDp: Float = 14f,
        fillColor: Int = SURFACE_ALT,
        strokeColor: Int = BORDER,
        strokeWidthDp: Float = 1f,
        rippleColor: Int = ACCENT_RIPPLE
    ): RippleDrawable {
        val content = cardDrawable(context, radiusDp, fillColor, strokeColor, strokeWidthDp)
        val mask = cardDrawable(context, radiusDp, Color.WHITE, Color.TRANSPARENT, 0f)
        return RippleDrawable(ColorStateList.valueOf(rippleColor), content, mask)
    }

    fun pillDrawable(context: Context, fillColor: Int, strokeColor: Int): GradientDrawable =
        cardDrawable(context, 999f, fillColor, strokeColor, 1f)

    fun makePill(
        context: Context,
        label: String,
        textColor: Int,
        bgColor: Int,
        borderColor: Int
    ): TextView =
        TextView(context).apply {
            text = label
            textSize = 11f
            setTextColor(textColor)
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
            letterSpacing = 0.05f
            gravity = Gravity.CENTER
            background = pillDrawable(context, bgColor, borderColor)
            setPadding(dp(context, 10), dp(context, 4), dp(context, 10), dp(context, 4))
        }

    fun stylePill(
        pill: TextView,
        context: Context,
        label: String,
        textColor: Int,
        bgColor: Int,
        borderColor: Int
    ) {
        pill.text = label
        pill.setTextColor(textColor)
        pill.background = pillDrawable(context, bgColor, borderColor)
    }

    fun makeMicroLabel(context: Context, label: String, color: Int = ACCENT): TextView =
        TextView(context).apply {
            text = label.uppercase()
            textSize = 11f
            setTextColor(color)
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
            letterSpacing = 0.09f
        }

    fun makeActionButton(
        context: Context,
        label: String,
        fillColor: Int,
        textColor: Int,
        strokeColor: Int = Color.TRANSPARENT,
        radiusDp: Float = 14f,
        heightDp: Int = 50,
        onClick: () -> Unit
    ): TextView =
        TextView(context).apply {
            text = label
            textSize = 14.5f
            setTextColor(textColor)
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
            gravity = Gravity.CENTER
            minHeight = dp(context, heightDp)
            isClickable = true
            isFocusable = true
            background = rippleCard(
                context = context,
                radiusDp = radiusDp,
                fillColor = fillColor,
                strokeColor = strokeColor,
                strokeWidthDp = if (strokeColor == Color.TRANSPARENT) 0f else 1f,
                rippleColor = if (fillColor == ACCENT) Color.parseColor("#33000000") else ACCENT_RIPPLE
            )
            setPadding(dp(context, 18), dp(context, 12), dp(context, 18), dp(context, 12))
            setOnClickListener { onClick() }
        }

    fun darkSpinnerAdapter(context: Context, values: Array<String>): ArrayAdapter<String> =
        object : ArrayAdapter<String>(context, android.R.layout.simple_spinner_item, values) {
            override fun getView(position: Int, convertView: View?, parent: ViewGroup): View {
                val tv = (convertView as? TextView) ?: TextView(context)
                tv.text = values[position]
                tv.textSize = 14.5f
                tv.setTextColor(TEXT_PRIMARY)
                tv.typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.NORMAL)
                tv.setPadding(dp(context, 14), dp(context, 12), dp(context, 14), dp(context, 12))
                return tv
            }

            override fun getDropDownView(position: Int, convertView: View?, parent: ViewGroup): View {
                val tv = (convertView as? TextView) ?: TextView(context)
                tv.text = values[position]
                tv.textSize = 14.5f
                tv.setTextColor(TEXT_PRIMARY)
                tv.setBackgroundColor(SURFACE_ALT)
                tv.setPadding(dp(context, 16), dp(context, 14), dp(context, 16), dp(context, 14))
                return tv
            }
        }

    @Suppress("DEPRECATION")
    fun hideSystemBars(activity: Activity) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            activity.window.insetsController?.let { controller ->
                controller.hide(WindowInsets.Type.navigationBars() or WindowInsets.Type.statusBars())
                controller.systemBarsBehavior =
                    WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            }
        } else {
            activity.window.decorView.systemUiVisibility =
                View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY or
                    View.SYSTEM_UI_FLAG_HIDE_NAVIGATION or
                    View.SYSTEM_UI_FLAG_FULLSCREEN or
                    View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION or
                    View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN or
                    View.SYSTEM_UI_FLAG_LAYOUT_STABLE
        }
    }
}
