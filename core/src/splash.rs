use std::f32::consts::PI;

pub const SPLASH_W: usize = 288;
pub const SPLASH_H: usize = 512;
pub const SPLASH_SAMPLE_RATE: u32 = 32728;
pub const SPLASH_FRAMES: u32 = 140; // ~2.33s at 60 FPS
pub const SPLASH_STEREO_SAMPLES_PER_FRAME: usize = 546; // ~32728 / 60

pub struct SplashAnim {
    frame: u32,
    sample_idx: u32,
    fb: Vec<i32>,
    delay_l: Vec<f32>,
    delay_r: Vec<f32>,
    delay_pos: usize,
}

impl Default for SplashAnim {
    fn default() -> Self {
        Self::new()
    }
}

impl SplashAnim {
    pub fn new() -> Self {
        Self {
            frame: 0,
            sample_idx: 0,
            fb: vec![0; SPLASH_W * SPLASH_H],
            delay_l: vec![0.0; 4800], // ~146 ms ping-pong echo
            delay_r: vec![0.0; 6400], // ~195 ms
            delay_pos: 0,
        }
    }

    pub fn is_finished(&self) -> bool {
        self.frame >= SPLASH_FRAMES
    }

    pub fn frame_buffer(&self) -> &[i32] {
        &self.fb
    }

    /// Advances the startup animation by one frame and writes stereo PCM16 samples into `audio_out`.
    /// Returns the number of `i16` samples written (always even).
    pub fn step(&mut self, audio_out: &mut [i16]) -> usize {
        let f = self.frame.min(SPLASH_FRAMES);
        self.render_frame(f);
        let written = self.synth_audio(audio_out);
        if self.frame < SPLASH_FRAMES {
            self.frame += 1;
        }
        written
    }

    fn render_frame(&mut self, f: u32) {
        let t = f as f32 / (SPLASH_FRAMES as f32);
        let fade_out = if t > 0.86 {
            ((1.0 - t) / 0.14).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let fade_in = (t / 0.10).clamp(0.0, 1.0);
        let master = fade_in * fade_out;

        // Smooth ease-out curve for converging dual screens
        let p_move = (t / 0.34).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - p_move).powi(3);
        let offset_y = ((1.0 - ease) * 90.0) as i32;

        // Clear background with subtle radial ambient glow
        let cx = SPLASH_W as f32 * 0.5;
        let cy = SPLASH_H as f32 * 0.46;
        let glow_strength = ease * master * 0.22;
        for y in 0..SPLASH_H {
            let dy = (y as f32 - cy) * 0.8;
            let row = y * SPLASH_W;
            for x in 0..SPLASH_W {
                let dx = x as f32 - cx;
                let dist = (dx * dx + dy * dy).sqrt() / 160.0;
                let g = (1.0 - dist).clamp(0.0, 1.0).powi(2) * glow_strength;
                let r = (17.0 + g * 55.0).clamp(0.0, 255.0) as u32;
                let gr = (21.0 + g * 125.0).clamp(0.0, 255.0) as u32;
                let b = (28.0 + g * 135.0).clamp(0.0, 255.0) as u32;
                self.fb[row + x] = (0xFF00_0000 | (r << 16) | (gr << 8) | b) as i32;
            }
        }

        let icx = SPLASH_W as i32 / 2;
        let icy = (SPLASH_H as f32 * 0.43) as i32;
        let box_w = 104i32;
        let box_h = 68i32;
        let gap = 14i32;

        // Shimmer sweep across screens during 0.35..0.75
        let sweep_t = ((t - 0.32) / 0.42).clamp(-0.5, 1.5);
        let sweep_x = icx - 70 + (sweep_t * 140.0) as i32;

        // Upper DS screen (mint teal #6FE7C8)
        let top_y0 = icy - gap / 2 - box_h - offset_y;
        self.draw_rounded_frame(
            icx - box_w / 2,
            top_y0,
            box_w,
            box_h,
            8,
            mix_rgb(0x11151C, 0x1B2732, ease * master),
            mix_rgb(0x11151C, 0x6FE7C8, master),
            2,
            sweep_x,
            master,
        );
        // Subtle inner scan highlight on upper screen
        self.fill_rect_blend(
            icx - box_w / 2 + 10,
            top_y0 + 10,
            box_w - 20,
            6,
            0x6FE7C8,
            0.35 * ease * master,
        );

        // Lower GBA / Touch screen (neon coral-pink #FF5FD2)
        let bot_y0 = icy + gap / 2 + offset_y;
        self.draw_rounded_frame(
            icx - box_w / 2,
            bot_y0,
            box_w,
            box_h,
            8,
            mix_rgb(0x11151C, 0x261B2E, ease * master),
            mix_rgb(0x11151C, 0xFF5FD2, master),
            2,
            sweep_x,
            master,
        );
        self.fill_rect_blend(
            icx - box_w / 2 + 10,
            bot_y0 + box_h - 16,
            box_w - 20,
            6,
            0xFF5FD2,
            0.32 * ease * master,
        );

        // Center hinge bar expanding outward
        let hinge_p = ((t - 0.14) / 0.25).clamp(0.0, 1.0);
        let hinge_ease = 1.0 - (1.0 - hinge_p).powi(3);
        let hw = (box_w as f32 * 1.12 * hinge_ease) as i32;
        if hw > 2 {
            self.fill_rect_blend(icx - hw / 2, icy - 3, hw, 6, 0x4A5058, master);
            // Right-side power LED pulsing softly olive-mint
            if hinge_p > 0.7 {
                let led_a = ((t - 0.30) / 0.20).clamp(0.0, 1.0) * master;
                self.fill_circle_blend(icx + hw / 2 - 12, icy, 4, 0x8CE878, led_a * 0.45);
                self.fill_circle_blend(icx + hw / 2 - 12, icy, 2, 0xC8FFAA, led_a);
            }
        }

        // Tiny animated "DS" / "GBA" badges inside the screens
        let badge_a = ((t - 0.30) / 0.22).clamp(0.0, 1.0) * master;
        if badge_a > 0.02 {
            self.draw_text_centered(
                top_y0 + box_h / 2 - 6,
                "DS",
                2,
                mix_rgb(0x1B2732, 0x6FE7C8, badge_a),
            );
            self.draw_text_centered(
                bot_y0 + box_h / 2 - 6,
                "GBA",
                2,
                mix_rgb(0x261B2E, 0xFF5FD2, badge_a),
            );
        }

        // Title wordmark + subtitle below emblem
        let text_a = ((t - 0.36) / 0.24).clamp(0.0, 1.0) * master;
        if text_a > 0.02 {
            let ty = icy + gap / 2 + box_h + 38;
            self.draw_text_centered(ty, "HYBRIDEMU", 3, mix_rgb(0x11151C, 0xF1F5F9, text_a));
            self.draw_text_centered(
                ty + 30,
                "DS + GBA EMULATOR",
                1,
                mix_rgb(0x11151C, 0x6FE7C8, text_a * 0.9),
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_rounded_frame(
        &mut self,
        x0: i32,
        y0: i32,
        w: i32,
        h: i32,
        r: i32,
        fill: u32,
        border: u32,
        thick: i32,
        sweep_x: i32,
        master: f32,
    ) {
        for y in y0..(y0 + h) {
            if y < 0 || y >= SPLASH_H as i32 {
                continue;
            }
            for x in x0..(x0 + w) {
                if x < 0 || x >= SPLASH_W as i32 {
                    continue;
                }
                let rx = if x < x0 + r {
                    x0 + r - x
                } else if x >= x0 + w - r {
                    x - (x0 + w - r - 1)
                } else {
                    0
                };
                let ry = if y < y0 + r {
                    y0 + r - y
                } else if y >= y0 + h - r {
                    y - (y0 + h - r - 1)
                } else {
                    0
                };
                let dist = ((rx * rx + ry * ry) as f32).sqrt();
                if dist > r as f32 {
                    continue;
                }
                let is_border = x < x0 + thick
                    || x >= x0 + w - thick
                    || y < y0 + thick
                    || y >= y0 + h - thick
                    || dist >= (r - thick) as f32;
                let mut col = if is_border { border } else { fill };
                // Subtle diagonal shimmer sheen
                let sd = ((x + (y - y0) / 2) - sweep_x).abs();
                if sd < 10 && !is_border {
                    let s = (1.0 - sd as f32 / 10.0) * 0.25 * master;
                    col = mix_rgb(col, 0xFFFFFF, s);
                }
                self.fb[y as usize * SPLASH_W + x as usize] = (0xFF00_0000 | col) as i32;
            }
        }
    }

    fn fill_rect_blend(&mut self, x0: i32, y0: i32, w: i32, h: i32, rgb: u32, alpha: f32) {
        if alpha <= 0.0 {
            return;
        }
        for y in y0.max(0)..(y0 + h).min(SPLASH_H as i32) {
            for x in x0.max(0)..(x0 + w).min(SPLASH_W as i32) {
                let idx = y as usize * SPLASH_W + x as usize;
                let bg = (self.fb[idx] as u32) & 0x00FF_FFFF;
                self.fb[idx] = (0xFF00_0000 | mix_rgb(bg, rgb, alpha)) as i32;
            }
        }
    }

    fn fill_circle_blend(&mut self, cx: i32, cy: i32, r: i32, rgb: u32, alpha: f32) {
        for y in (cy - r).max(0)..=(cy + r).min(SPLASH_H as i32 - 1) {
            for x in (cx - r).max(0)..=(cx + r).min(SPLASH_W as i32 - 1) {
                let dx = x - cx;
                let dy = y - cy;
                if dx * dx + dy * dy <= r * r {
                    let idx = y as usize * SPLASH_W + x as usize;
                    let bg = (self.fb[idx] as u32) & 0x00FF_FFFF;
                    self.fb[idx] = (0xFF00_0000 | mix_rgb(bg, rgb, alpha)) as i32;
                }
            }
        }
    }

    fn draw_text_centered(&mut self, y0: i32, text: &str, scale: i32, rgb: u32) {
        let width = text.len() as i32 * 6 * scale - scale;
        let mut cx = (SPLASH_W as i32 - width) / 2;
        for ch in text.chars() {
            let g = glyph_5x7(ch);
            for (ry, &bits) in g.iter().enumerate() {
                for rx in 0..5 {
                    if (bits & (1 << (4 - rx))) != 0 {
                        for sy in 0..scale {
                            for sx in 0..scale {
                                let px = cx + rx * scale + sx;
                                let py = y0 + ry as i32 * scale + sy;
                                if px >= 0
                                    && px < SPLASH_W as i32
                                    && py >= 0
                                    && py < SPLASH_H as i32
                                {
                                    self.fb[py as usize * SPLASH_W + px as usize] =
                                        (0xFF00_0000 | rgb) as i32;
                                }
                            }
                        }
                    }
                }
            }
            cx += 6 * scale;
        }
    }

    fn synth_audio(&mut self, out: &mut [i16]) -> usize {
        let pairs = (out.len() / 2).min(SPLASH_STEREO_SAMPLES_PER_FRAME);
        let sr = SPLASH_SAMPLE_RATE as f32;
        let dl_len = self.delay_l.len();
        let dr_len = self.delay_r.len();

        for i in 0..pairs {
            let t = self.sample_idx as f32 / sr;
            self.sample_idx = self.sample_idx.wrapping_add(1);

            let mut l = 0.0f32;
            let mut r = 0.0f32;

            // Soft rising convergence tone (0.0..0.52s)
            if t < 0.52 {
                let p = t / 0.52;
                let env = (p * PI).sin() * 0.14;
                let freq = 220.0 + 220.0 * p * p;
                let w = (2.0 * PI * freq * t).sin() * env;
                l += w * 0.9;
                r += w * 0.9;
            }

            // Bell chime arpeggio (C5/G5 -> E5/B5 -> D6/G6)
            let notes: &[(f32, f32, f32, f32)] = &[
                // (start_s, freq_hz, pan_l, pan_r)
                (0.45, 523.25, 0.90, 0.45), // C5
                (0.45, 783.99, 0.40, 0.85), // G5
                (0.62, 659.25, 0.45, 0.90), // E5
                (0.62, 987.77, 0.85, 0.45), // B5
                (0.80, 1174.66, 0.70, 0.80), // D6
                (0.82, 1567.98, 0.80, 0.70), // G6 shimmer
            ];
            for &(start, freq, pl, pr) in notes {
                if t >= start {
                    let dt = t - start;
                    let atk = (dt / 0.008).min(1.0);
                    let dec = (-dt * 3.1).exp();
                    let env = atk * dec * 0.22;
                    let tone = (2.0 * PI * freq * dt).sin()
                        + 0.28 * (2.0 * PI * (freq * 2.0) * dt).sin() * (-dt * 6.0).exp();
                    let s = tone * env;
                    l += s * pl;
                    r += s * pr;
                }
            }

            // Subtle stereo echo tail
            let dl_idx = self.delay_pos % dl_len;
            let dr_idx = self.delay_pos % dr_len;
            let el = self.delay_l[dl_idx];
            let er = self.delay_r[dr_idx];
            let wet_l = l + er * 0.26;
            let wet_r = r + el * 0.26;
            self.delay_l[dl_idx] = l + el * 0.22;
            self.delay_r[dr_idx] = r + er * 0.22;
            self.delay_pos = self.delay_pos.wrapping_add(1);

            // Fade out cleanly over final 0.2s
            let tail = if t > 2.1 {
                ((2.34 - t) / 0.24).clamp(0.0, 1.0)
            } else {
                1.0
            };
            out[i * 2] = (wet_l * tail * 22000.0).clamp(i16::MIN as f32, i16::MAX as f32) as i16;
            out[i * 2 + 1] =
                (wet_r * tail * 22000.0).clamp(i16::MIN as f32, i16::MAX as f32) as i16;
        }
        pairs * 2
    }
}

#[inline(always)]
fn mix_rgb(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ar = ((a >> 16) & 0xFF) as f32;
    let ag = ((a >> 8) & 0xFF) as f32;
    let ab = (a & 0xFF) as f32;
    let br = ((b >> 16) & 0xFF) as f32;
    let bg = ((b >> 8) & 0xFF) as f32;
    let bb = (b & 0xFF) as f32;
    let r = (ar + (br - ar) * t) as u32;
    let g = (ag + (bg - ag) * t) as u32;
    let bl = (ab + (bb - ab) * t) as u32;
    (r << 16) | (g << 8) | bl
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'D' => [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        '+' => [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000],
        _ => [0; 7],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splash_generates_frames_and_chime_audio() {
        let mut s = SplashAnim::new();
        let mut audio = vec![0i16; 2048];
        let mut peak = 0i32;
        for _ in 0..SPLASH_FRAMES {
            let n = s.step(&mut audio);
            let fp = audio[..n].iter().map(|&v| (v as i32).abs()).max().unwrap_or(0);
            if fp > peak {
                peak = fp;
            }
        }
        assert!(s.is_finished());
        assert!(peak > 1000, "Expected chime audio peak > 1000, got {peak}");
    }
}
