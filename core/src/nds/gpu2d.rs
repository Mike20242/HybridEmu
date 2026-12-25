pub const SCREEN_W: usize = 256;
pub const SCREEN_H: usize = 192;

#[derive(Clone, Debug)]
pub struct BgLayer {
    pub cnt: u16,
    pub hofs: u16,
    pub vofs: u16,
    pub pa: i16,
    pub pb: i16,
    pub pc: i16,
    pub pd: i16,
    pub x_reg: i32,
    pub y_reg: i32,
    pub x_latch: i32,
    pub y_latch: i32,
}

impl Default for BgLayer {
    fn default() -> Self {
        Self {
            cnt: 0,
            hofs: 0,
            vofs: 0,
            pa: 0x0100,
            pb: 0,
            pc: 0,
            pd: 0x0100,
            x_reg: 0,
            y_reg: 0,
            x_latch: 0,
            y_latch: 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Engine2d {
    pub is_a: bool,
    pub dispcnt: u32,
    pub bg: [BgLayer; 4],
    pub win0h: u16,
    pub win1h: u16,
    pub win0v: u16,
    pub win1v: u16,
    pub winin: u16,
    pub winout: u16,
    pub mosaic: u16,
    pub bldcnt: u16,
    pub bldalpha: u16,
    pub bldy: u16,
    pub master_bright: u16,
    pub dispcapcnt: u32,
    pub frame: Vec<u32>,
}

const OBJ_SIZES: [[(usize, usize); 4]; 4] = [
    [(8, 8), (16, 16), (32, 32), (64, 64)],  // Square
    [(16, 8), (32, 8), (32, 16), (64, 32)],  // Horizontal
    [(8, 16), (8, 32), (16, 32), (32, 64)],  // Vertical
    [(8, 8), (8, 8), (8, 8), (8, 8)],        // Prohibited
];

#[inline(always)]
fn sign_ext_28(v: u32) -> i32 {
    ((v << 4) as i32) >> 4
}

#[inline(always)]
fn rgb5_to_argb(c: u16) -> u32 {
    let r = (c & 0x1F) as u32;
    let g = ((c >> 5) & 0x1F) as u32;
    let b = ((c >> 10) & 0x1F) as u32;
    0xFF00_0000 | (((r << 3) | (r >> 2)) << 16) | (((g << 3) | (g >> 2)) << 8) | ((b << 3) | (b >> 2))
}

#[inline(always)]
fn blend_alpha(top: u16, bot: u16, eva: u32, evb: u32) -> u16 {
    let r = (((top & 0x1F) as u32 * eva + (bot & 0x1F) as u32 * evb) >> 4).min(31) as u16;
    let g = ((((top >> 5) & 0x1F) as u32 * eva + ((bot >> 5) & 0x1F) as u32 * evb) >> 4).min(31)
        as u16;
    let b = ((((top >> 10) & 0x1F) as u32 * eva + ((bot >> 10) & 0x1F) as u32 * evb) >> 4).min(31)
        as u16;
    r | (g << 5) | (b << 10)
}

#[inline(always)]
fn blend_brighten(col: u16, evy: u32) -> u16 {
    let r = (col & 0x1F) as u32;
    let g = ((col >> 5) & 0x1F) as u32;
    let b = ((col >> 10) & 0x1F) as u32;
    let nr = (r + (((31 - r) * evy) >> 4)).min(31) as u16;
    let ng = (g + (((31 - g) * evy) >> 4)).min(31) as u16;
    let nb = (b + (((31 - b) * evy) >> 4)).min(31) as u16;
    nr | (ng << 5) | (nb << 10)
}

#[inline(always)]
fn blend_darken(col: u16, evy: u32) -> u16 {
    let r = (col & 0x1F) as u32;
    let g = ((col >> 5) & 0x1F) as u32;
    let b = ((col >> 10) & 0x1F) as u32;
    let nr = r.saturating_sub((r * evy) >> 4) as u16;
    let ng = g.saturating_sub((g * evy) >> 4) as u16;
    let nb = b.saturating_sub((b * evy) >> 4) as u16;
    nr | (ng << 5) | (nb << 10)
}

#[inline(always)]
fn apply_master_bright(col: u16, mb: u16) -> u16 {
    let mode = (mb >> 14) & 3;
    let factor = (mb & 0x1F).min(16) as u32;
    if factor == 0 {
        return col;
    }
    match mode {
        1 => blend_brighten(col, factor),
        2 => blend_darken(col, factor),
        _ => col,
    }
}

impl Engine2d {
    pub fn new(is_a: bool) -> Self {
        Self {
            is_a,
            dispcnt: 0,
            bg: Default::default(),
            win0h: 0,
            win1h: 0,
            win0v: 0,
            win1v: 0,
            winin: 0,
            winout: 0,
            mosaic: 0,
            bldcnt: 0,
            bldalpha: 0,
            bldy: 0,
            master_bright: 0,
            dispcapcnt: 0,
            frame: vec![0xFFFF_FFFF; SCREEN_W * SCREEN_H],
        }
    }

    pub fn vblank_reload(&mut self) {
        for i in 2..4 {
            self.bg[i].x_latch = self.bg[i].x_reg;
            self.bg[i].y_latch = self.bg[i].y_reg;
        }
    }

    pub fn read32(&self, offset: u32) -> u32 {
        match offset {
            0x000 => self.dispcnt,
            0x008 => (self.bg[0].cnt as u32) | ((self.bg[1].cnt as u32) << 16),
            0x00C => (self.bg[2].cnt as u32) | ((self.bg[3].cnt as u32) << 16),
            0x048 => (self.winin as u32) | ((self.winout as u32) << 16),
            0x050 => (self.bldcnt as u32) | ((self.bldalpha as u32) << 16),
            0x054 => self.bldy as u32,
            0x064 => self.dispcapcnt,
            0x06C => self.master_bright as u32,
            _ => 0,
        }
    }

    pub fn write16(&mut self, offset: u32, val: u16) {
        match offset {
            0x000 => self.dispcnt = (self.dispcnt & 0xFFFF_0000) | val as u32,
            0x002 => self.dispcnt = (self.dispcnt & 0x0000_FFFF) | ((val as u32) << 16),
            0x008 => self.bg[0].cnt = val,
            0x00A => self.bg[1].cnt = val,
            0x00C => self.bg[2].cnt = val,
            0x00E => self.bg[3].cnt = val,
            0x010 => self.bg[0].hofs = val & 0x1FF,
            0x012 => self.bg[0].vofs = val & 0x1FF,
            0x014 => self.bg[1].hofs = val & 0x1FF,
            0x016 => self.bg[1].vofs = val & 0x1FF,
            0x018 => self.bg[2].hofs = val & 0x1FF,
            0x01A => self.bg[2].vofs = val & 0x1FF,
            0x01C => self.bg[3].hofs = val & 0x1FF,
            0x01E => self.bg[3].vofs = val & 0x1FF,
            0x020 => self.bg[2].pa = val as i16,
            0x022 => self.bg[2].pb = val as i16,
            0x024 => self.bg[2].pc = val as i16,
            0x026 => self.bg[2].pd = val as i16,
            0x028 => {
                self.bg[2].x_reg = sign_ext_28(((self.bg[2].x_reg as u32) & 0xFFFF_0000) | val as u32);
                self.bg[2].x_latch = self.bg[2].x_reg;
            }
            0x02A => {
                self.bg[2].x_reg =
                    sign_ext_28(((self.bg[2].x_reg as u32) & 0x0000_FFFF) | ((val as u32) << 16));
                self.bg[2].x_latch = self.bg[2].x_reg;
            }
            0x02C => {
                self.bg[2].y_reg = sign_ext_28(((self.bg[2].y_reg as u32) & 0xFFFF_0000) | val as u32);
                self.bg[2].y_latch = self.bg[2].y_reg;
            }
            0x02E => {
                self.bg[2].y_reg =
                    sign_ext_28(((self.bg[2].y_reg as u32) & 0x0000_FFFF) | ((val as u32) << 16));
                self.bg[2].y_latch = self.bg[2].y_reg;
            }
            0x030 => self.bg[3].pa = val as i16,
            0x032 => self.bg[3].pb = val as i16,
            0x034 => self.bg[3].pc = val as i16,
            0x036 => self.bg[3].pd = val as i16,
            0x038 => {
                self.bg[3].x_reg = sign_ext_28(((self.bg[3].x_reg as u32) & 0xFFFF_0000) | val as u32);
                self.bg[3].x_latch = self.bg[3].x_reg;
            }
            0x03A => {
                self.bg[3].x_reg =
                    sign_ext_28(((self.bg[3].x_reg as u32) & 0x0000_FFFF) | ((val as u32) << 16));
                self.bg[3].x_latch = self.bg[3].x_reg;
            }
            0x03C => {
                self.bg[3].y_reg = sign_ext_28(((self.bg[3].y_reg as u32) & 0xFFFF_0000) | val as u32);
                self.bg[3].y_latch = self.bg[3].y_reg;
            }
            0x03E => {
                self.bg[3].y_reg =
                    sign_ext_28(((self.bg[3].y_reg as u32) & 0x0000_FFFF) | ((val as u32) << 16));
                self.bg[3].y_latch = self.bg[3].y_reg;
            }
            0x040 => self.win0h = val,
            0x042 => self.win1h = val,
            0x044 => self.win0v = val,
            0x046 => self.win1v = val,
            0x048 => self.winin = val,
            0x04A => self.winout = val,
            0x04C => self.mosaic = val,
            0x050 => self.bldcnt = val,
            0x052 => self.bldalpha = val,
            0x054 => self.bldy = val & 0x1F,
            0x064 => self.dispcapcnt = (self.dispcapcnt & 0xFFFF_0000) | val as u32,
            0x066 => self.dispcapcnt = (self.dispcapcnt & 0x0000_FFFF) | ((val as u32) << 16),
            0x06C => self.master_bright = val,
            _ => {}
        }
    }

    pub fn render_scanline<F>(
        &mut self,
        y: usize,
        pal: &[u8],
        oam: &[u8],
        read_bg: &F,
        read_obj: &impl Fn(u32) -> u16,
        read_bg_extpal: &impl Fn(usize, usize, usize) -> u16,
        read_obj_extpal: &impl Fn(usize, usize) -> u16,
        read_lcdc_bank: &impl Fn(usize, u32) -> u16,
    ) where
        F: Fn(u32) -> u16,
    {
        if y >= SCREEN_H {
            return;
        }
        let row_start = y * SCREEN_W;
        let disp_mode = (self.dispcnt >> 16) & 3;
        let forced_blank = (self.dispcnt & (1 << 7)) != 0;

        if forced_blank || disp_mode == 0 {
            let white = apply_master_bright(0x7FFF, self.master_bright);
            let px = rgb5_to_argb(white);
            self.frame[row_start..row_start + SCREEN_W].fill(px);
            self.step_affine_refs();
            return;
        }

        if disp_mode == 2 && self.is_a {
            let bank = ((self.dispcnt >> 18) & 3) as usize;
            let base = (y * SCREEN_W * 2) as u32;
            for x in 0..SCREEN_W {
                let c = read_lcdc_bank(bank, base + (x as u32) * 2) & 0x7FFF;
                self.frame[row_start + x] = rgb5_to_argb(apply_master_bright(c, self.master_bright));
            }
            self.step_affine_refs();
            return;
        }

        if disp_mode == 3 {
            // Main memory display (unused during normal BIOS boot)
            let c = apply_master_bright(0, self.master_bright);
            self.frame[row_start..row_start + SCREEN_W].fill(rgb5_to_argb(c));
            self.step_affine_refs();
            return;
        }

        // Standard 2D rendering (disp_mode == 1)
        let bg_mode = self.dispcnt & 7;
        let pal_bg_off = if self.is_a { 0 } else { 0x400 };
        let pal_obj_off = if self.is_a { 0x200 } else { 0x600 };
        let oam_off = if self.is_a { 0 } else { 0x400 };

        let rd_pal = |base: usize, idx: usize| -> u16 {
            let o = base + idx * 2;
            u16::from_le_bytes([pal[o], pal[o + 1]]) & 0x7FFF
        };

        let backdrop = rd_pal(pal_bg_off, 0);

        // Render BG layers into scanline buffers (0 = transparent)
        let mut bg_px = [[0u16; SCREEN_W]; 4];
        let mut bg_opaque = [[false; SCREEN_W]; 4];
        let mut bg_prio = [4u8; 4];

        for i in 0..4 {
            bg_prio[i] = (self.bg[i].cnt & 3) as u8;
            if (self.dispcnt & (1 << (8 + i))) == 0 {
                continue;
            }
            let is_text = match bg_mode {
                0 => true,
                1 => i < 3,
                2 => i < 2,
                3 => i < 3,
                4 => i < 2,
                5 => i < 2,
                _ => false,
            };
            let is_affine = match bg_mode {
                1 => i == 3,
                2 => i >= 2,
                4 => i == 2,
                _ => false,
            };
            let is_ext = match bg_mode {
                3 => i == 3,
                4 => i == 3,
                5 => i >= 2,
                _ => false,
            };

            if is_text {
                self.render_bg_text(
                    i,
                    y,
                    pal_bg_off,
                    &rd_pal,
                    read_bg,
                    read_bg_extpal,
                    &mut bg_px[i],
                    &mut bg_opaque[i],
                );
            } else if is_affine {
                self.render_bg_affine(
                    i,
                    pal_bg_off,
                    &rd_pal,
                    read_bg,
                    &mut bg_px[i],
                    &mut bg_opaque[i],
                );
            } else if is_ext {
                self.render_bg_ext(
                    i,
                    pal_bg_off,
                    &rd_pal,
                    read_bg,
                    read_bg_extpal,
                    &mut bg_px[i],
                    &mut bg_opaque[i],
                );
            }
        }

        // Render OBJ layer
        let mut obj_px = [0u16; SCREEN_W];
        let mut obj_opaque = [false; SCREEN_W];
        let mut obj_prio = [4u8; SCREEN_W];
        let mut obj_semi = [false; SCREEN_W];
        let mut obj_win = [false; SCREEN_W];
        let mut obj_alpha = [16u8; SCREEN_W]; // 16 = normal opaque, 0..15 = bitmap obj alpha

        if (self.dispcnt & (1 << 12)) != 0 {
            self.render_obj(
                y,
                oam_off,
                pal_obj_off,
                oam,
                &rd_pal,
                read_obj,
                read_obj_extpal,
                &mut obj_px,
                &mut obj_opaque,
                &mut obj_prio,
                &mut obj_semi,
                &mut obj_win,
                &mut obj_alpha,
            );
        }

        // Windowing masks
        let win0_on = (self.dispcnt & (1 << 13)) != 0;
        let win1_on = (self.dispcnt & (1 << 14)) != 0;
        let objwin_on = (self.dispcnt & (1 << 15)) != 0;
        let any_win = win0_on || win1_on || objwin_on;

        let win0_y_in = if win0_on {
            in_range(y as u8, (self.win0v >> 8) as u8, self.win0v as u8)
        } else {
            false
        };
        let win1_y_in = if win1_on {
            in_range(y as u8, (self.win1v >> 8) as u8, self.win1v as u8)
        } else {
            false
        };

        let bld_mode = (self.bldcnt >> 6) & 3;
        let eva = (self.bldalpha & 0x1F).min(16) as u32;
        let evb = ((self.bldalpha >> 8) & 0x1F).min(16) as u32;
        let evy = (self.bldy & 0x1F).min(16) as u32;

        // Composite pixels (layer IDs: 0..3 = BG0..3, 4 = OBJ, 5 = backdrop)
        for x in 0..SCREEN_W {
            let win_mask: u8 = if any_win {
                if win0_y_in && in_range(x as u8, (self.win0h >> 8) as u8, self.win0h as u8) {
                    (self.winin & 0x3F) as u8
                } else if win1_y_in && in_range(x as u8, (self.win1h >> 8) as u8, self.win1h as u8)
                {
                    ((self.winin >> 8) & 0x3F) as u8
                } else if objwin_on && obj_win[x] {
                    ((self.winout >> 8) & 0x3F) as u8
                } else {
                    (self.winout & 0x3F) as u8
                }
            } else {
                0x3F
            };

            let mut top_col = backdrop;
            let mut top_layer = 5usize;
            let mut top_prio = 4u8;

            let mut bot_col = backdrop;
            let mut bot_layer = 5usize;
            let mut bot_prio = 4u8;

            // Check BG0..3 (for equal priority, lower BG index is on top)
            for i in 0..4 {
                if !bg_opaque[i][x] || (win_mask & (1 << i)) == 0 {
                    continue;
                }
                let p = bg_prio[i];
                if p < top_prio || (p == top_prio && i < top_layer) {
                    bot_col = top_col;
                    bot_layer = top_layer;
                    bot_prio = top_prio;
                    top_col = bg_px[i][x];
                    top_layer = i;
                    top_prio = p;
                } else if p < bot_prio || (p == bot_prio && i < bot_layer) {
                    bot_col = bg_px[i][x];
                    bot_layer = i;
                    bot_prio = p;
                }
            }

            // Check OBJ (for equal priority, OBJ wins over BG)
            if obj_opaque[x] && (win_mask & (1 << 4)) != 0 {
                let p = obj_prio[x];
                if p <= top_prio {
                    bot_col = top_col;
                    bot_layer = top_layer;
                    top_col = obj_px[x];
                    top_layer = 4;
                } else if p <= bot_prio {
                    bot_col = obj_px[x];
                    bot_layer = 4;
                }
            }

            let mut final_col = top_col;
            let allow_fx = (win_mask & (1 << 5)) != 0;
            let is_top_target = (self.bldcnt & (1 << top_layer)) != 0;
            let is_bot_target = (self.bldcnt & (1 << (8 + bot_layer))) != 0;

            if top_layer == 4 && obj_alpha[x] < 16 {
                // Bitmap OBJ alpha
                if is_bot_target {
                    let a = (obj_alpha[x] as u32) + 1;
                    final_col = blend_alpha(top_col, bot_col, a, 16 - a);
                }
            } else if top_layer == 4 && obj_semi[x] && is_bot_target {
                final_col = blend_alpha(top_col, bot_col, eva, evb);
            } else if allow_fx && is_top_target {
                match bld_mode {
                    1 if is_bot_target => final_col = blend_alpha(top_col, bot_col, eva, evb),
                    2 => final_col = blend_brighten(top_col, evy),
                    3 => final_col = blend_darken(top_col, evy),
                    _ => {}
                }
            }

            final_col = apply_master_bright(final_col, self.master_bright);
            self.frame[row_start + x] = rgb5_to_argb(final_col);
        }

        self.step_affine_refs();
    }

    fn step_affine_refs(&mut self) {
        for i in 2..4 {
            self.bg[i].x_latch = self.bg[i].x_latch.wrapping_add(self.bg[i].pb as i32);
            self.bg[i].y_latch = self.bg[i].y_latch.wrapping_add(self.bg[i].pd as i32);
        }
    }

    fn render_bg_text<F>(
        &self,
        i: usize,
        y: usize,
        pal_bg_off: usize,
        rd_pal: &impl Fn(usize, usize) -> u16,
        read_bg: &F,
        read_bg_extpal: &impl Fn(usize, usize, usize) -> u16,
        out_px: &mut [u16; SCREEN_W],
        out_op: &mut [bool; SCREEN_W],
    ) where
        F: Fn(u32) -> u16,
    {
        let cnt = self.bg[i].cnt;
        let char_step = if self.is_a {
            ((self.dispcnt >> 24) & 7) * 0x10000
        } else {
            0
        };
        let scr_step = if self.is_a {
            ((self.dispcnt >> 27) & 7) * 0x10000
        } else {
            0
        };
        let char_base = char_step + (((cnt >> 2) & 0x0F) as u32) * 0x4000;
        let scr_base = scr_step + (((cnt >> 8) & 0x1F) as u32) * 0x800;
        let is_8bpp = (cnt & (1 << 7)) != 0;
        let use_ext_pal = (self.dispcnt & (1 << 30)) != 0;
        let size = (cnt >> 14) & 3;
        let (w_px, h_px) = match size {
            0 => (256usize, 256usize),
            1 => (512, 256),
            2 => (256, 512),
            _ => (512, 512),
        };
        let hofs = self.bg[i].hofs as usize;
        let vofs = self.bg[i].vofs as usize;
        let sy = (y + vofs) % h_px;
        let ty = sy >> 3;
        let py = sy & 7;
        let ext_slot_base = if (cnt & (1 << 13)) != 0 && i < 2 {
            i + 2
        } else {
            i
        };

        for x in 0..SCREEN_W {
            let sx = (x + hofs) % w_px;
            let tx = sx >> 3;
            let px = sx & 7;

            let mut block = 0u32;
            if tx >= 32 {
                block += 1;
            }
            if ty >= 32 {
                block += if w_px == 512 { 2 } else { 1 };
            }
            let entry_off = scr_base + block * 0x800 + (((ty & 31) * 32 + (tx & 31)) * 2) as u32;
            let entry = read_bg(entry_off);
            let tile = (entry & 0x3FF) as u32;
            let hflip = (entry & (1 << 10)) != 0;
            let vflip = (entry & (1 << 11)) != 0;
            let pal_num = ((entry >> 12) & 0x0F) as usize;

            let lx = if hflip { 7 - px } else { px };
            let ly = if vflip { 7 - py } else { py };

            if is_8bpp {
                let addr = char_base + tile * 64 + (ly * 8 + lx) as u32;
                let half = read_bg(addr & !1);
                let idx = if (addr & 1) != 0 {
                    (half >> 8) as usize
                } else {
                    (half & 0xFF) as usize
                };
                if idx != 0 {
                    out_px[x] = if use_ext_pal {
                        read_bg_extpal(ext_slot_base, pal_num, idx) & 0x7FFF
                    } else {
                        rd_pal(pal_bg_off, idx)
                    };
                    out_op[x] = true;
                }
            } else {
                let addr = char_base + tile * 32 + (ly * 4 + (lx >> 1)) as u32;
                let half = read_bg(addr & !1);
                let byte = if (addr & 1) != 0 {
                    (half >> 8) as u8
                } else {
                    (half & 0xFF) as u8
                };
                let idx = if (lx & 1) != 0 {
                    (byte >> 4) as usize
                } else {
                    (byte & 0x0F) as usize
                };
                if idx != 0 {
                    out_px[x] = rd_pal(pal_bg_off, pal_num * 16 + idx);
                    out_op[x] = true;
                }
            }
        }
    }

    fn render_bg_affine<F>(
        &self,
        i: usize,
        pal_bg_off: usize,
        rd_pal: &impl Fn(usize, usize) -> u16,
        read_bg: &F,
        out_px: &mut [u16; SCREEN_W],
        out_op: &mut [bool; SCREEN_W],
    ) where
        F: Fn(u32) -> u16,
    {
        let cnt = self.bg[i].cnt;
        let char_step = if self.is_a {
            ((self.dispcnt >> 24) & 7) * 0x10000
        } else {
            0
        };
        let scr_step = if self.is_a {
            ((self.dispcnt >> 27) & 7) * 0x10000
        } else {
            0
        };
        let char_base = char_step + (((cnt >> 2) & 0x0F) as u32) * 0x4000;
        let scr_base = scr_step + (((cnt >> 8) & 0x1F) as u32) * 0x800;
        let wrap = (cnt & (1 << 13)) != 0;
        let tiles = 16usize << ((cnt >> 14) & 3);
        let size_px = (tiles * 8) as i32;

        let mut rx = self.bg[i].x_latch;
        let mut ry = self.bg[i].y_latch;
        let pa = self.bg[i].pa as i32;
        let pc = self.bg[i].pc as i32;

        for x in 0..SCREEN_W {
            let mut tx = rx >> 8;
            let mut ty = ry >> 8;
            rx = rx.wrapping_add(pa);
            ry = ry.wrapping_add(pc);

            if wrap {
                tx = tx.rem_euclid(size_px);
                ty = ty.rem_euclid(size_px);
            } else if tx < 0 || ty < 0 || tx >= size_px || ty >= size_px {
                continue;
            }

            let map_addr = scr_base + (((ty >> 3) as usize) * tiles + ((tx >> 3) as usize)) as u32;
            let half = read_bg(map_addr & !1);
            let tile = if (map_addr & 1) != 0 {
                (half >> 8) as u32
            } else {
                (half & 0xFF) as u32
            };
            let px_addr = char_base + tile * 64 + (((ty & 7) * 8 + (tx & 7)) as u32);
            let phalf = read_bg(px_addr & !1);
            let idx = if (px_addr & 1) != 0 {
                (phalf >> 8) as usize
            } else {
                (phalf & 0xFF) as usize
            };
            if idx != 0 {
                out_px[x] = rd_pal(pal_bg_off, idx);
                out_op[x] = true;
            }
        }
    }

    fn render_bg_ext<F>(
        &self,
        i: usize,
        pal_bg_off: usize,
        rd_pal: &impl Fn(usize, usize) -> u16,
        read_bg: &F,
        read_bg_extpal: &impl Fn(usize, usize, usize) -> u16,
        out_px: &mut [u16; SCREEN_W],
        out_op: &mut [bool; SCREEN_W],
    ) where
        F: Fn(u32) -> u16,
    {
        let cnt = self.bg[i].cnt;
        let is_bitmap = (cnt & (1 << 7)) != 0;
        let wrap = (cnt & (1 << 13)) != 0;
        let size = (cnt >> 14) & 3;
        let mut rx = self.bg[i].x_latch;
        let mut ry = self.bg[i].y_latch;
        let pa = self.bg[i].pa as i32;
        let pc = self.bg[i].pc as i32;

        if is_bitmap {
            let direct = (cnt & (1 << 2)) != 0;
            let base = (((cnt >> 8) & 0x1F) as u32) * 0x4000;
            let (w_px, h_px) = match size {
                0 => (128i32, 128i32),
                1 => (256, 256),
                2 => (512, 256),
                _ => (512, 512),
            };
            for x in 0..SCREEN_W {
                let mut tx = rx >> 8;
                let mut ty = ry >> 8;
                rx = rx.wrapping_add(pa);
                ry = ry.wrapping_add(pc);
                if wrap {
                    tx = tx.rem_euclid(w_px);
                    ty = ty.rem_euclid(h_px);
                } else if tx < 0 || ty < 0 || tx >= w_px || ty >= h_px {
                    continue;
                }
                if direct {
                    let c = read_bg(base + ((ty * w_px + tx) as u32) * 2);
                    if (c & 0x8000) != 0 {
                        out_px[x] = c & 0x7FFF;
                        out_op[x] = true;
                    }
                } else {
                    let addr = base + (ty * w_px + tx) as u32;
                    let half = read_bg(addr & !1);
                    let idx = if (addr & 1) != 0 {
                        (half >> 8) as usize
                    } else {
                        (half & 0xFF) as usize
                    };
                    if idx != 0 {
                        out_px[x] = rd_pal(pal_bg_off, idx);
                        out_op[x] = true;
                    }
                }
            }
        } else {
            // 16-bit rot/scale tiled map
            let char_step = if self.is_a {
                ((self.dispcnt >> 24) & 7) * 0x10000
            } else {
                0
            };
            let scr_step = if self.is_a {
                ((self.dispcnt >> 27) & 7) * 0x10000
            } else {
                0
            };
            let char_base = char_step + (((cnt >> 2) & 0x0F) as u32) * 0x4000;
            let scr_base = scr_step + (((cnt >> 8) & 0x1F) as u32) * 0x800;
            let use_ext_pal = (self.dispcnt & (1 << 30)) != 0;
            let tiles = 16usize << size;
            let size_px = (tiles * 8) as i32;

            for x in 0..SCREEN_W {
                let mut tx = rx >> 8;
                let mut ty = ry >> 8;
                rx = rx.wrapping_add(pa);
                ry = ry.wrapping_add(pc);
                if wrap {
                    tx = tx.rem_euclid(size_px);
                    ty = ty.rem_euclid(size_px);
                } else if tx < 0 || ty < 0 || tx >= size_px || ty >= size_px {
                    continue;
                }
                let entry_addr =
                    scr_base + ((((ty >> 3) as usize) * tiles + ((tx >> 3) as usize)) * 2) as u32;
                let entry = read_bg(entry_addr);
                let tile = (entry & 0x3FF) as u32;
                let hflip = (entry & (1 << 10)) != 0;
                let vflip = (entry & (1 << 11)) != 0;
                let pal_num = ((entry >> 12) & 0x0F) as usize;
                let lx = if hflip { 7 - (tx & 7) } else { tx & 7 };
                let ly = if vflip { 7 - (ty & 7) } else { ty & 7 };
                let px_addr = char_base + tile * 64 + (ly * 8 + lx) as u32;
                let half = read_bg(px_addr & !1);
                let idx = if (px_addr & 1) != 0 {
                    (half >> 8) as usize
                } else {
                    (half & 0xFF) as usize
                };
                if idx != 0 {
                    out_px[x] = if use_ext_pal {
                        read_bg_extpal(i, pal_num, idx) & 0x7FFF
                    } else {
                        rd_pal(pal_bg_off, idx)
                    };
                    out_op[x] = true;
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_obj(
        &self,
        y: usize,
        oam_off: usize,
        pal_obj_off: usize,
        oam: &[u8],
        rd_pal: &impl Fn(usize, usize) -> u16,
        read_obj: &impl Fn(u32) -> u16,
        read_obj_extpal: &impl Fn(usize, usize) -> u16,
        out_px: &mut [u16; SCREEN_W],
        out_op: &mut [bool; SCREEN_W],
        out_prio: &mut [u8; SCREEN_W],
        out_semi: &mut [bool; SCREEN_W],
        out_win: &mut [bool; SCREEN_W],
        out_alpha: &mut [u8; SCREEN_W],
    ) {
        let one_d_tile = (self.dispcnt & (1 << 4)) != 0;
        let one_d_bmp = (self.dispcnt & (1 << 6)) != 0;
        let bmp_256_wide = (self.dispcnt & (1 << 5)) != 0;
        let tile_boundary = if one_d_tile {
            32u32 << ((self.dispcnt >> 20) & 3)
        } else {
            32
        };
        let bmp_boundary = if self.is_a && (self.dispcnt & (1 << 22)) != 0 {
            256u32
        } else {
            128u32
        };
        let use_ext_pal = (self.dispcnt & (1 << 31)) != 0;

        let rd_oam = |idx: usize| -> u16 {
            let o = oam_off + idx * 2;
            u16::from_le_bytes([oam[o], oam[o + 1]])
        };

        for obj in 0..128 {
            let attr0 = rd_oam(obj * 4);
            let attr1 = rd_oam(obj * 4 + 1);
            let attr2 = rd_oam(obj * 4 + 2);

            let rotscale = (attr0 & (1 << 8)) != 0;
            let double_or_disable = (attr0 & (1 << 9)) != 0;
            if !rotscale && double_or_disable {
                continue; // Disabled
            }

            let obj_mode = (attr0 >> 10) & 3;
            let is_8bpp = (attr0 & (1 << 13)) != 0;
            let shape = ((attr0 >> 14) & 3) as usize;
            let size = ((attr1 >> 14) & 3) as usize;
            let (w, h) = OBJ_SIZES[shape][size];
            let (draw_w, draw_h) = if rotscale && double_or_disable {
                (w * 2, h * 2)
            } else {
                (w, h)
            };

            let mut oy = (attr0 & 0xFF) as i32;
            if oy >= 192 {
                oy -= 256;
            }
            let sy = y as i32 - oy;
            if sy < 0 || sy >= draw_h as i32 {
                continue;
            }

            let mut ox = (attr1 & 0x1FF) as i32;
            if ox >= 256 {
                ox -= 512;
            }

            let prio = ((attr2 >> 10) & 3) as u8;
            let tile_num = (attr2 & 0x3FF) as u32;
            let pal_num = ((attr2 >> 12) & 0x0F) as usize;

            let (pa, pb, pc, pd) = if rotscale {
                let p_idx = ((attr1 >> 9) & 0x1F) as usize;
                (
                    rd_oam(p_idx * 16 + 3) as i16 as i32,
                    rd_oam(p_idx * 16 + 7) as i16 as i32,
                    rd_oam(p_idx * 16 + 11) as i16 as i32,
                    rd_oam(p_idx * 16 + 15) as i16 as i32,
                )
            } else {
                (0x100, 0, 0, 0x100)
            };
            let hflip = !rotscale && (attr1 & (1 << 12)) != 0;
            let vflip = !rotscale && (attr1 & (1 << 13)) != 0;

            for dx in 0..draw_w {
                let sx = ox + dx as i32;
                if sx < 0 || sx >= SCREEN_W as i32 {
                    continue;
                }
                let ux = sx as usize;

                let (tx, ty) = if rotscale {
                    let cx = dx as i32 - (draw_w as i32 / 2);
                    let cy = sy - (draw_h as i32 / 2);
                    let rx = ((pa * cx + pb * cy) >> 8) + (w as i32 / 2);
                    let ry = ((pc * cx + pd * cy) >> 8) + (h as i32 / 2);
                    if rx < 0 || ry < 0 || rx >= w as i32 || ry >= h as i32 {
                        continue;
                    }
                    (rx as usize, ry as usize)
                } else {
                    let rx = if hflip { w - 1 - dx } else { dx };
                    let ry = if vflip { h - 1 - sy as usize } else { sy as usize };
                    (rx, ry)
                };

                let (opaque, color) = if obj_mode == 3 {
                    // Bitmap OBJ
                    if pal_num == 0 {
                        continue;
                    }
                    let addr = if one_d_bmp {
                        tile_num * bmp_boundary + ((ty * w + tx) as u32) * 2
                    } else {
                        let row_w = if bmp_256_wide { 256usize } else { 128usize };
                        let mask = if bmp_256_wide { 0x1F } else { 0x0F };
                        let bx = ((tile_num & mask) * 8) as usize;
                        let by = ((tile_num & !mask) * 8) as usize;
                        (((by + ty) * row_w + bx + tx) * 2) as u32
                    };
                    let c = read_obj(addr);
                    ((c & 0x8000) != 0, c & 0x7FFF)
                } else if is_8bpp {
                    let addr = if one_d_tile {
                        tile_num * tile_boundary + (((ty >> 3) * (w >> 3) + (tx >> 3)) as u32) * 64
                            + (((ty & 7) * 8 + (tx & 7)) as u32)
                    } else {
                        let t = (tile_num & !1) + ((ty >> 3) as u32) * 32 + ((tx >> 3) as u32) * 2;
                        t * 32 + (((ty & 7) * 8 + (tx & 7)) as u32)
                    };
                    let half = read_obj(addr & !1);
                    let idx = if (addr & 1) != 0 {
                        (half >> 8) as usize
                    } else {
                        (half & 0xFF) as usize
                    };
                    let c = if use_ext_pal {
                        read_obj_extpal(pal_num, idx) & 0x7FFF
                    } else {
                        rd_pal(pal_obj_off, idx)
                    };
                    (idx != 0, c)
                } else {
                    let addr = if one_d_tile {
                        tile_num * tile_boundary + (((ty >> 3) * (w >> 3) + (tx >> 3)) as u32) * 32
                            + (((ty & 7) * 4 + ((tx & 7) >> 1)) as u32)
                    } else {
                        let t = tile_num + ((ty >> 3) as u32) * 32 + (tx >> 3) as u32;
                        t * 32 + (((ty & 7) * 4 + ((tx & 7) >> 1)) as u32)
                    };
                    let half = read_obj(addr & !1);
                    let byte = if (addr & 1) != 0 {
                        (half >> 8) as u8
                    } else {
                        (half & 0xFF) as u8
                    };
                    let idx = if (tx & 1) != 0 {
                        (byte >> 4) as usize
                    } else {
                        (byte & 0x0F) as usize
                    };
                    (idx != 0, rd_pal(pal_obj_off, pal_num * 16 + idx))
                };

                if !opaque {
                    continue;
                }
                if obj_mode == 2 {
                    out_win[ux] = true;
                    continue;
                }
                if !out_op[ux] || prio < out_prio[ux] {
                    out_op[ux] = true;
                    out_px[ux] = color;
                    out_prio[ux] = prio;
                    out_semi[ux] = obj_mode == 1;
                    out_alpha[ux] = if obj_mode == 3 { pal_num as u8 } else { 16 };
                }
            }
        }
    }
}

#[inline(always)]
fn in_range(v: u8, start: u8, end: u8) -> bool {
    if start <= end {
        v >= start && v < end
    } else {
        v >= start || v < end
    }
}
