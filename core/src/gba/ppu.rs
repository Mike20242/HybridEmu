pub const GBA_W: usize = 240;
pub const GBA_H: usize = 160;

#[inline(always)]
fn rgb5_to_argb(c: u16) -> u32 {
    let r = ((c & 0x1F) as u32) * 255 / 31;
    let g = (((c >> 5) & 0x1F) as u32) * 255 / 31;
    let b = (((c >> 10) & 0x1F) as u32) * 255 / 31;
    0xFF00_0000 | (r << 16) | (g << 8) | b
}

#[inline(always)]
fn sign_ext_28(v: u32) -> i32 {
    ((v << 4) as i32) >> 4
}

#[inline(always)]
fn in_range(v: u8, start: u8, end: u8) -> bool {
    if start <= end {
        v >= start && v < end
    } else {
        v >= start || v < end
    }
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

const OBJ_SIZES: [[(usize, usize); 4]; 4] = [
    [(8, 8), (16, 16), (32, 32), (64, 64)],
    [(16, 8), (32, 8), (32, 16), (64, 32)],
    [(8, 16), (8, 32), (16, 32), (32, 64)],
    [(8, 8), (8, 8), (8, 8), (8, 8)],
];

#[derive(Clone, Debug)]
pub struct GbaPpu {
    pub dispcnt: u16,
    pub dispstat: u16,
    pub vcount: u16,
    pub bgcnt: [u16; 4],
    pub bghofs: [u16; 4],
    pub bgvofs: [u16; 4],
    pub bgpa: [i16; 2],
    pub bgpb: [i16; 2],
    pub bgpc: [i16; 2],
    pub bgpd: [i16; 2],
    pub bgx: [i32; 2],
    pub bgy: [i32; 2],
    pub bgx_latch: [i32; 2],
    pub bgy_latch: [i32; 2],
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
    pub frame: Vec<u32>,
}

impl Default for GbaPpu {
    fn default() -> Self {
        Self {
            dispcnt: 0x0080, // Forced blank at reset
            dispstat: 0,
            vcount: 0,
            bgcnt: [0; 4],
            bghofs: [0; 4],
            bgvofs: [0; 4],
            bgpa: [0x0100; 2],
            bgpb: [0; 2],
            bgpc: [0; 2],
            bgpd: [0x0100; 2],
            bgx: [0; 2],
            bgy: [0; 2],
            bgx_latch: [0; 2],
            bgy_latch: [0; 2],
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
            frame: vec![0xFFFF_FFFF; GBA_W * GBA_H],
        }
    }
}

impl GbaPpu {
    pub fn vblank_reload(&mut self) {
        self.bgx_latch = self.bgx;
        self.bgy_latch = self.bgy;
    }

    pub fn write16(&mut self, off: u32, val: u16) {
        match off {
            0x00 => self.dispcnt = val,
            0x04 => self.dispstat = (self.dispstat & 0x0007) | (val & 0xFF38),
            0x08 => self.bgcnt[0] = val,
            0x0A => self.bgcnt[1] = val,
            0x0C => self.bgcnt[2] = val,
            0x0E => self.bgcnt[3] = val,
            0x10 => self.bghofs[0] = val & 0x1FF,
            0x12 => self.bgvofs[0] = val & 0x1FF,
            0x14 => self.bghofs[1] = val & 0x1FF,
            0x16 => self.bgvofs[1] = val & 0x1FF,
            0x18 => self.bghofs[2] = val & 0x1FF,
            0x1A => self.bgvofs[2] = val & 0x1FF,
            0x1C => self.bghofs[3] = val & 0x1FF,
            0x1E => self.bgvofs[3] = val & 0x1FF,
            0x20 => self.bgpa[0] = val as i16,
            0x22 => self.bgpb[0] = val as i16,
            0x24 => self.bgpc[0] = val as i16,
            0x26 => self.bgpd[0] = val as i16,
            0x28 => {
                self.bgx[0] = sign_ext_28(((self.bgx[0] as u32) & 0xFFFF_0000) | val as u32);
                self.bgx_latch[0] = self.bgx[0];
            }
            0x2A => {
                self.bgx[0] = sign_ext_28(((self.bgx[0] as u32) & 0x0000_FFFF) | ((val as u32) << 16));
                self.bgx_latch[0] = self.bgx[0];
            }
            0x2C => {
                self.bgy[0] = sign_ext_28(((self.bgy[0] as u32) & 0xFFFF_0000) | val as u32);
                self.bgy_latch[0] = self.bgy[0];
            }
            0x2E => {
                self.bgy[0] = sign_ext_28(((self.bgy[0] as u32) & 0x0000_FFFF) | ((val as u32) << 16));
                self.bgy_latch[0] = self.bgy[0];
            }
            0x30 => self.bgpa[1] = val as i16,
            0x32 => self.bgpb[1] = val as i16,
            0x34 => self.bgpc[1] = val as i16,
            0x36 => self.bgpd[1] = val as i16,
            0x38 => {
                self.bgx[1] = sign_ext_28(((self.bgx[1] as u32) & 0xFFFF_0000) | val as u32);
                self.bgx_latch[1] = self.bgx[1];
            }
            0x3A => {
                self.bgx[1] = sign_ext_28(((self.bgx[1] as u32) & 0x0000_FFFF) | ((val as u32) << 16));
                self.bgx_latch[1] = self.bgx[1];
            }
            0x3C => {
                self.bgy[1] = sign_ext_28(((self.bgy[1] as u32) & 0xFFFF_0000) | val as u32);
                self.bgy_latch[1] = self.bgy[1];
            }
            0x3E => {
                self.bgy[1] = sign_ext_28(((self.bgy[1] as u32) & 0x0000_FFFF) | ((val as u32) << 16));
                self.bgy_latch[1] = self.bgy[1];
            }
            0x40 => self.win0h = val,
            0x42 => self.win1h = val,
            0x44 => self.win0v = val,
            0x46 => self.win1v = val,
            0x48 => self.winin = val,
            0x4A => self.winout = val,
            0x4C => self.mosaic = val,
            0x50 => self.bldcnt = val,
            0x52 => self.bldalpha = val,
            0x54 => self.bldy = val & 0x1F,
            _ => {}
        }
    }

    pub fn render_scanline(&mut self, y: usize, pal: &[u8], vram: &[u8], oam: &[u8]) {
        if y >= GBA_H {
            return;
        }
        let row = y * GBA_W;
        if (self.dispcnt & (1 << 7)) != 0 {
            self.frame[row..row + GBA_W].fill(0xFFFF_FFFF);
            return;
        }

        let mode = self.dispcnt & 7;
        let rd_pal = |base: usize, idx: usize| -> u16 {
            let o = base + idx * 2;
            u16::from_le_bytes([pal[o], pal[o + 1]]) & 0x7FFF
        };
        let backdrop = rd_pal(0, 0);

        let mut bg_px = [[0u16; GBA_W]; 4];
        let mut bg_op = [[false; GBA_W]; 4];
        let mut bg_prio = [4u8; 4];

        for i in 0..4 {
            bg_prio[i] = (self.bgcnt[i] & 3) as u8;
        }

        match mode {
            0 => {
                for i in 0..4 {
                    if (self.dispcnt & (1 << (8 + i))) != 0 {
                        self.render_bg_text(i, y, vram, &rd_pal, &mut bg_px[i], &mut bg_op[i]);
                    }
                }
            }
            1 => {
                for i in 0..2 {
                    if (self.dispcnt & (1 << (8 + i))) != 0 {
                        self.render_bg_text(i, y, vram, &rd_pal, &mut bg_px[i], &mut bg_op[i]);
                    }
                }
                if (self.dispcnt & (1 << 10)) != 0 {
                    self.render_bg_affine(2, 0, vram, &rd_pal, &mut bg_px[2], &mut bg_op[2]);
                }
            }
            2 => {
                for a in 0..2 {
                    let i = a + 2;
                    if (self.dispcnt & (1 << (8 + i))) != 0 {
                        self.render_bg_affine(i, a, vram, &rd_pal, &mut bg_px[i], &mut bg_op[i]);
                    }
                }
            }
            3 => {
                if (self.dispcnt & (1 << 10)) != 0 {
                    for x in 0..GBA_W {
                        let o = (y * GBA_W + x) * 2;
                        let c = u16::from_le_bytes([vram[o], vram[o + 1]]) & 0x7FFF;
                        bg_px[2][x] = c;
                        bg_op[2][x] = true;
                    }
                }
            }
            4 => {
                if (self.dispcnt & (1 << 10)) != 0 {
                    let base = if (self.dispcnt & (1 << 4)) != 0 { 0xA000 } else { 0 };
                    for x in 0..GBA_W {
                        let idx = vram[base + y * GBA_W + x] as usize;
                        if idx != 0 {
                            bg_px[2][x] = rd_pal(0, idx);
                            bg_op[2][x] = true;
                        }
                    }
                }
            }
            5 => {
                if (self.dispcnt & (1 << 10)) != 0 && y < 128 {
                    let base = if (self.dispcnt & (1 << 4)) != 0 { 0xA000 } else { 0 };
                    for x in 0..160 {
                        let o = base + (y * 160 + x) * 2;
                        let c = u16::from_le_bytes([vram[o], vram[o + 1]]) & 0x7FFF;
                        bg_px[2][x] = c;
                        bg_op[2][x] = true;
                    }
                }
            }
            _ => {}
        }

        let mut obj_px = [0u16; GBA_W];
        let mut obj_op = [false; GBA_W];
        let mut obj_prio = [4u8; GBA_W];
        let mut obj_semi = [false; GBA_W];
        let mut obj_win = [false; GBA_W];

        if (self.dispcnt & (1 << 12)) != 0 {
            self.render_obj(
                y,
                mode >= 3,
                vram,
                oam,
                &rd_pal,
                &mut obj_px,
                &mut obj_op,
                &mut obj_prio,
                &mut obj_semi,
                &mut obj_win,
            );
        }

        let win0_on = (self.dispcnt & (1 << 13)) != 0;
        let win1_on = (self.dispcnt & (1 << 14)) != 0;
        let objwin_on = (self.dispcnt & (1 << 15)) != 0;
        let any_win = win0_on || win1_on || objwin_on;
        let win0_y = win0_on && in_range(y as u8, (self.win0v >> 8) as u8, self.win0v as u8);
        let win1_y = win1_on && in_range(y as u8, (self.win1v >> 8) as u8, self.win1v as u8);

        let bld_mode = (self.bldcnt >> 6) & 3;
        let eva = (self.bldalpha & 0x1F).min(16) as u32;
        let evb = ((self.bldalpha >> 8) & 0x1F).min(16) as u32;
        let evy = (self.bldy & 0x1F).min(16) as u32;

        for x in 0..GBA_W {
            let win_mask: u8 = if any_win {
                if win0_y && in_range(x as u8, (self.win0h >> 8) as u8, self.win0h as u8) {
                    (self.winin & 0x3F) as u8
                } else if win1_y && in_range(x as u8, (self.win1h >> 8) as u8, self.win1h as u8) {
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

            for i in 0..4 {
                if !bg_op[i][x] || (win_mask & (1 << i)) == 0 {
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

            if obj_op[x] && (win_mask & (1 << 4)) != 0 {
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
            let is_top = (self.bldcnt & (1 << top_layer)) != 0;
            let is_bot = (self.bldcnt & (1 << (8 + bot_layer))) != 0;

            if top_layer == 4 && obj_semi[x] && is_bot {
                final_col = blend_alpha(top_col, bot_col, eva, evb);
            } else if allow_fx && is_top {
                match bld_mode {
                    1 if is_bot => final_col = blend_alpha(top_col, bot_col, eva, evb),
                    2 => final_col = blend_brighten(top_col, evy),
                    3 => final_col = blend_darken(top_col, evy),
                    _ => {}
                }
            }

            self.frame[row + x] = rgb5_to_argb(final_col);
        }

        for a in 0..2 {
            self.bgx_latch[a] = self.bgx_latch[a].wrapping_add(self.bgpb[a] as i32);
            self.bgy_latch[a] = self.bgy_latch[a].wrapping_add(self.bgpd[a] as i32);
        }
    }

    fn render_bg_text(
        &self,
        i: usize,
        y: usize,
        vram: &[u8],
        rd_pal: &impl Fn(usize, usize) -> u16,
        out_px: &mut [u16; GBA_W],
        out_op: &mut [bool; GBA_W],
    ) {
        let cnt = self.bgcnt[i];
        let char_base = (((cnt >> 2) & 3) as usize) * 0x4000;
        let scr_base = (((cnt >> 8) & 0x1F) as usize) * 0x800;
        let is_8bpp = (cnt & (1 << 7)) != 0;
        let (w_px, h_px) = match (cnt >> 14) & 3 {
            0 => (256usize, 256usize),
            1 => (512, 256),
            2 => (256, 512),
            _ => (512, 512),
        };
        let sy = (y + self.bgvofs[i] as usize) % h_px;
        let ty = sy >> 3;
        let py = sy & 7;

        for x in 0..GBA_W {
            let sx = (x + self.bghofs[i] as usize) % w_px;
            let tx = sx >> 3;
            let px = sx & 7;
            let mut block = 0usize;
            if tx >= 32 {
                block += 1;
            }
            if ty >= 32 {
                block += if w_px == 512 { 2 } else { 1 };
            }
            let eoff = scr_base + block * 0x800 + ((ty & 31) * 32 + (tx & 31)) * 2;
            if eoff + 1 >= 0x10000 {
                continue;
            }
            let entry = u16::from_le_bytes([vram[eoff], vram[eoff + 1]]);
            let tile = (entry & 0x3FF) as usize;
            let hflip = (entry & (1 << 10)) != 0;
            let vflip = (entry & (1 << 11)) != 0;
            let pal_num = ((entry >> 12) & 0x0F) as usize;
            let lx = if hflip { 7 - px } else { px };
            let ly = if vflip { 7 - py } else { py };

            if is_8bpp {
                let addr = char_base + tile * 64 + ly * 8 + lx;
                if addr < 0x10000 {
                    let idx = vram[addr] as usize;
                    if idx != 0 {
                        out_px[x] = rd_pal(0, idx);
                        out_op[x] = true;
                    }
                }
            } else {
                let addr = char_base + tile * 32 + ly * 4 + (lx >> 1);
                if addr < 0x10000 {
                    let byte = vram[addr];
                    let idx = if (lx & 1) != 0 {
                        (byte >> 4) as usize
                    } else {
                        (byte & 0x0F) as usize
                    };
                    if idx != 0 {
                        out_px[x] = rd_pal(0, pal_num * 16 + idx);
                        out_op[x] = true;
                    }
                }
            }
        }
    }

    fn render_bg_affine(
        &self,
        i: usize,
        a: usize,
        vram: &[u8],
        rd_pal: &impl Fn(usize, usize) -> u16,
        out_px: &mut [u16; GBA_W],
        out_op: &mut [bool; GBA_W],
    ) {
        let cnt = self.bgcnt[i];
        let char_base = (((cnt >> 2) & 3) as usize) * 0x4000;
        let scr_base = (((cnt >> 8) & 0x1F) as usize) * 0x800;
        let wrap = (cnt & (1 << 13)) != 0;
        let tiles = 16usize << ((cnt >> 14) & 3);
        let size_px = (tiles * 8) as i32;

        let mut rx = self.bgx_latch[a];
        let mut ry = self.bgy_latch[a];
        let pa = self.bgpa[a] as i32;
        let pc = self.bgpc[a] as i32;

        for x in 0..GBA_W {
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
            let maddr = scr_base + ((ty >> 3) as usize) * tiles + ((tx >> 3) as usize);
            if maddr >= 0x10000 {
                continue;
            }
            let tile = vram[maddr] as usize;
            let paddr = char_base + tile * 64 + ((ty & 7) * 8 + (tx & 7)) as usize;
            if paddr < 0x10000 {
                let idx = vram[paddr] as usize;
                if idx != 0 {
                    out_px[x] = rd_pal(0, idx);
                    out_op[x] = true;
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_obj(
        &self,
        y: usize,
        bitmap_mode: bool,
        vram: &[u8],
        oam: &[u8],
        rd_pal: &impl Fn(usize, usize) -> u16,
        out_px: &mut [u16; GBA_W],
        out_op: &mut [bool; GBA_W],
        out_prio: &mut [u8; GBA_W],
        out_semi: &mut [bool; GBA_W],
        out_win: &mut [bool; GBA_W],
    ) {
        let one_d = (self.dispcnt & (1 << 6)) != 0;
        let rd_oam = |idx: usize| -> u16 {
            let o = idx * 2;
            u16::from_le_bytes([oam[o], oam[o + 1]])
        };

        for obj in 0..128 {
            let attr0 = rd_oam(obj * 4);
            let attr1 = rd_oam(obj * 4 + 1);
            let attr2 = rd_oam(obj * 4 + 2);
            let rotscale = (attr0 & (1 << 8)) != 0;
            let double_or_disable = (attr0 & (1 << 9)) != 0;
            if !rotscale && double_or_disable {
                continue;
            }
            let obj_mode = (attr0 >> 10) & 3;
            let is_8bpp = (attr0 & (1 << 13)) != 0;
            let shape = ((attr0 >> 14) & 3) as usize;
            let size = ((attr1 >> 14) & 3) as usize;
            let (w, h) = OBJ_SIZES[shape][size];
            let (dw, dh) = if rotscale && double_or_disable {
                (w * 2, h * 2)
            } else {
                (w, h)
            };

            let mut oy = (attr0 & 0xFF) as i32;
            if oy >= 160 {
                oy -= 256;
            }
            let sy = y as i32 - oy;
            if sy < 0 || sy >= dh as i32 {
                continue;
            }
            let mut ox = (attr1 & 0x1FF) as i32;
            if ox >= 240 {
                ox -= 512;
            }
            let prio = ((attr2 >> 10) & 3) as u8;
            let tile_num = (attr2 & 0x3FF) as usize;
            if bitmap_mode && tile_num < 512 {
                continue;
            }
            let pal_num = ((attr2 >> 12) & 0x0F) as usize;
            let (pa, pb, pc, pd) = if rotscale {
                let p = ((attr1 >> 9) & 0x1F) as usize;
                (
                    rd_oam(p * 16 + 3) as i16 as i32,
                    rd_oam(p * 16 + 7) as i16 as i32,
                    rd_oam(p * 16 + 11) as i16 as i32,
                    rd_oam(p * 16 + 15) as i16 as i32,
                )
            } else {
                (0x100, 0, 0, 0x100)
            };
            let hflip = !rotscale && (attr1 & (1 << 12)) != 0;
            let vflip = !rotscale && (attr1 & (1 << 13)) != 0;

            for dx in 0..dw {
                let sx = ox + dx as i32;
                if sx < 0 || sx >= GBA_W as i32 {
                    continue;
                }
                let ux = sx as usize;
                let (tx, ty) = if rotscale {
                    let cx = dx as i32 - (dw as i32 / 2);
                    let cy = sy - (dh as i32 / 2);
                    let rx = ((pa * cx + pb * cy) >> 8) + (w as i32 / 2);
                    let ry = ((pc * cx + pd * cy) >> 8) + (h as i32 / 2);
                    if rx < 0 || ry < 0 || rx >= w as i32 || ry >= h as i32 {
                        continue;
                    }
                    (rx as usize, ry as usize)
                } else {
                    (
                        if hflip { w - 1 - dx } else { dx },
                        if vflip { h - 1 - sy as usize } else { sy as usize },
                    )
                };

                let idx = if is_8bpp {
                    let t = if one_d {
                        tile_num + ((ty >> 3) * (w >> 3) + (tx >> 3)) * 2
                    } else {
                        (tile_num & !1) + (ty >> 3) * 32 + (tx >> 3) * 2
                    };
                    let addr = 0x10000 + t * 32 + (ty & 7) * 8 + (tx & 7);
                    if addr < 0x18000 {
                        vram[addr] as usize
                    } else {
                        0
                    }
                } else {
                    let t = if one_d {
                        tile_num + (ty >> 3) * (w >> 3) + (tx >> 3)
                    } else {
                        tile_num + (ty >> 3) * 32 + (tx >> 3)
                    };
                    let addr = 0x10000 + t * 32 + (ty & 7) * 4 + ((tx & 7) >> 1);
                    if addr < 0x18000 {
                        let byte = vram[addr];
                        if (tx & 1) != 0 {
                            (byte >> 4) as usize
                        } else {
                            (byte & 0x0F) as usize
                        }
                    } else {
                        0
                    }
                };
                if idx == 0 {
                    continue;
                }
                if obj_mode == 2 {
                    out_win[ux] = true;
                    continue;
                }
                if !out_op[ux] || prio < out_prio[ux] {
                    out_op[ux] = true;
                    out_px[ux] = if is_8bpp {
                        rd_pal(0x200, idx)
                    } else {
                        rd_pal(0x200, pal_num * 16 + idx)
                    };
                    out_prio[ux] = prio;
                    out_semi[ux] = obj_mode == 1;
                }
            }
        }
    }
}
