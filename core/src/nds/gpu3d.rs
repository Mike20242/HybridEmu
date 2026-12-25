/// Minimal Nintendo DS 3D GX engine state so firmware/BIOS boot code reading
/// GXSTAT, clip/vector matrices, and writing GXFIFO never stalls.
#[derive(Clone, Debug)]
pub struct Gpu3d {
    pub disp3dcnt: u16,
    pub clear_color: u32,
    pub clear_depth: u16,
    pub gxstat: u32,
    pub alpha_test_ref: u8,
    pub edge_color: [u16; 8],
    pub toon_table: [u16; 32],
    pub fog_color: u32,
    pub fog_offset: u16,
    pub fog_table: [u8; 32],

    pub mtx_mode: u32,
    pub proj_mtx: [i32; 16],
    pub pos_mtx: [i32; 16],
    pub vec_mtx: [i32; 16],
    pub tex_mtx: [i32; 16],
    pub proj_stack: [i32; 16],
    pub pos_stack: [[i32; 16]; 32],
    pub vec_stack: [[i32; 16]; 32],
    pub pos_stack_ptr: usize,
    pub proj_stack_ptr: usize,

    pending_cmd: u8,
    pending_params: Vec<u32>,
    packed_cmds: [u8; 4],
    packed_idx: usize,
    packed_count: usize,
    pub num_polys: u16,
    pub num_verts: u16,
}

const IDENTITY: [i32; 16] = [
    0x1000, 0, 0, 0, 0, 0x1000, 0, 0, 0, 0, 0x1000, 0, 0, 0, 0, 0x1000,
];

fn cmd_param_count(cmd: u8) -> usize {
    match cmd {
        0x10 => 1,  // MTX_MODE
        0x11 => 0,  // MTX_PUSH
        0x12 => 1,  // MTX_POP
        0x13 => 1,  // MTX_STORE
        0x14 => 1,  // MTX_RESTORE
        0x15 => 0,  // MTX_IDENTITY
        0x16 => 16, // MTX_LOAD_4x4
        0x17 => 12, // MTX_LOAD_4x3
        0x18 => 16, // MTX_MULT_4x4
        0x19 => 12, // MTX_MULT_4x3
        0x1A => 9,  // MTX_MULT_3x3
        0x1B => 3,  // MTX_SCALE
        0x1C => 3,  // MTX_TRANS
        0x20 => 1,  // COLOR
        0x21 => 1,  // NORMAL
        0x22 => 1,  // TEXCOORD
        0x23 => 2,  // VTX_16
        0x24 => 1,  // VTX_10
        0x25 => 1,  // VTX_XY
        0x26 => 1,  // VTX_XZ
        0x27 => 1,  // VTX_YZ
        0x28 => 1,  // VTX_DIFF
        0x29 => 1,  // POLYGON_ATTR
        0x2A => 1,  // TEXIMAGE_PARAM
        0x2B => 1,  // PLTT_BASE
        0x30 => 1,  // DIF_AMB
        0x31 => 1,  // SPE_EMI
        0x32 => 1,  // LIGHT_VECTOR
        0x33 => 1,  // LIGHT_COLOR
        0x34 => 32, // SHININESS
        0x40 => 1,  // BEGIN_VTXS
        0x41 => 0,  // END_VTXS
        0x50 => 1,  // SWAP_BUFFERS
        0x60 => 1,  // VIEWPORT
        0x70 => 3,  // BOX_TEST
        0x71 => 2,  // POS_TEST
        0x72 => 1,  // VEC_TEST
        _ => 0,
    }
}

fn mat_mul_4x4(a: &[i32; 16], b: &[i32; 16]) -> [i32; 16] {
    let mut out = [0i32; 16];
    for r in 0..4 {
        for c in 0..4 {
            let mut sum = 0i64;
            for k in 0..4 {
                sum += (a[r * 4 + k] as i64) * (b[k * 4 + c] as i64);
            }
            out[r * 4 + c] = (sum >> 12) as i32;
        }
    }
    out
}

impl Default for Gpu3d {
    fn default() -> Self {
        Self {
            disp3dcnt: 0,
            clear_color: 0,
            clear_depth: 0x7FFF,
            gxstat: 0x0400_0000, // FIFO empty
            alpha_test_ref: 0,
            edge_color: [0; 8],
            toon_table: [0; 32],
            fog_color: 0,
            fog_offset: 0,
            fog_table: [0; 32],
            mtx_mode: 0,
            proj_mtx: IDENTITY,
            pos_mtx: IDENTITY,
            vec_mtx: IDENTITY,
            tex_mtx: IDENTITY,
            proj_stack: IDENTITY,
            pos_stack: [IDENTITY; 32],
            vec_stack: [IDENTITY; 32],
            pos_stack_ptr: 0,
            proj_stack_ptr: 0,
            pending_cmd: 0,
            pending_params: Vec::with_capacity(32),
            packed_cmds: [0; 4],
            packed_idx: 0,
            packed_count: 0,
            num_polys: 0,
            num_verts: 0,
        }
    }
}

impl Gpu3d {
    pub fn read32(&self, offset: u32) -> u32 {
        match offset {
            0x060 => self.disp3dcnt as u32,
            0x600 => {
                // GXSTAT: FIFO empty (bit 26), not busy (bit 27=0), stack pointers
                (self.gxstat & 0xC000_0000)
                    | 0x0400_0000 // FIFO empty
                    | (((self.pos_stack_ptr as u32) & 0x1F) << 8)
                    | (((self.proj_stack_ptr as u32) & 1) << 13)
            }
            0x604 => (self.num_polys as u32) | ((self.num_verts as u32) << 16),
            0x640..=0x67F => {
                let idx = ((offset - 0x640) / 4) as usize;
                let clip = mat_mul_4x4(&self.pos_mtx, &self.proj_mtx);
                clip[idx] as u32
            }
            0x680..=0x6A3 => {
                let idx = ((offset - 0x680) / 4) as usize;
                let r = idx / 3;
                let c = idx % 3;
                self.vec_mtx[r * 4 + c] as u32
            }
            _ => 0,
        }
    }

    pub fn write32(&mut self, offset: u32, val: u32) {
        match offset {
            0x060 => self.disp3dcnt = val as u16 & 0x4FFF,
            0x340 => self.alpha_test_ref = val as u8 & 0x1F,
            0x350 => self.clear_color = val,
            0x354 => self.clear_depth = val as u16 & 0x7FFF,
            0x358 => self.fog_color = val,
            0x35C => self.fog_offset = val as u16 & 0x7FFF,
            0x400..=0x43F => self.write_fifo(val),
            0x440..=0x5FF => {
                let cmd = ((offset - 0x400) / 4) as u8;
                self.exec_direct_cmd(cmd, val);
            }
            0x600 => {
                self.gxstat = (self.gxstat & !0xC000_0000) | (val & 0xC000_0000);
                if (val & (1 << 15)) != 0 {
                    self.pos_stack_ptr = 0;
                    self.proj_stack_ptr = 0;
                }
            }
            _ => {}
        }
    }

    fn write_fifo(&mut self, val: u32) {
        if self.packed_count == 0 {
            self.packed_cmds = val.to_le_bytes();
            self.packed_idx = 0;
            self.packed_count = 4;
            self.advance_packed_zero_param();
        } else {
            let cmd = self.pending_cmd;
            self.pending_params.push(val);
            if self.pending_params.len() >= cmd_param_count(cmd) {
                self.exec_cmd(cmd);
                self.pending_params.clear();
                self.advance_packed_zero_param();
            }
        }
    }

    fn advance_packed_zero_param(&mut self) {
        while self.packed_idx < 4 {
            let cmd = self.packed_cmds[self.packed_idx];
            self.packed_idx += 1;
            if cmd == 0 {
                continue;
            }
            if cmd_param_count(cmd) == 0 {
                self.exec_cmd(cmd);
            } else {
                self.pending_cmd = cmd;
                self.pending_params.clear();
                return;
            }
        }
        self.packed_count = 0;
    }

    fn exec_direct_cmd(&mut self, cmd: u8, val: u32) {
        let needed = cmd_param_count(cmd);
        if needed == 0 {
            self.pending_params.clear();
            self.exec_cmd(cmd);
            return;
        }
        if self.pending_cmd != cmd && !self.pending_params.is_empty() {
            self.pending_params.clear();
        }
        self.pending_cmd = cmd;
        self.pending_params.push(val);
        if self.pending_params.len() >= needed {
            self.exec_cmd(cmd);
            self.pending_params.clear();
        }
    }

    fn exec_cmd(&mut self, cmd: u8) {
        let p = &self.pending_params;
        match cmd {
            0x10 => self.mtx_mode = p[0] & 3,
            0x11 => {
                match self.mtx_mode {
                    0 => {
                        self.proj_stack = self.proj_mtx;
                        self.proj_stack_ptr = (self.proj_stack_ptr + 1) & 1;
                    }
                    1 | 2 => {
                        let ptr = self.pos_stack_ptr & 31;
                        self.pos_stack[ptr] = self.pos_mtx;
                        self.vec_stack[ptr] = self.vec_mtx;
                        self.pos_stack_ptr = self.pos_stack_ptr.wrapping_add(1) & 31;
                    }
                    _ => {}
                }
            }
            0x12 => {
                let off = ((p[0] & 0x3F) as i32) << 26 >> 26;
                match self.mtx_mode {
                    0 => {
                        self.proj_stack_ptr = (self.proj_stack_ptr.wrapping_sub(1)) & 1;
                        self.proj_mtx = self.proj_stack;
                    }
                    1 | 2 => {
                        self.pos_stack_ptr = ((self.pos_stack_ptr as i32 - off) as usize) & 31;
                        self.pos_mtx = self.pos_stack[self.pos_stack_ptr];
                        self.vec_mtx = self.vec_stack[self.pos_stack_ptr];
                    }
                    _ => {}
                }
            }
            0x13 => {
                let idx = (p[0] & 31) as usize;
                match self.mtx_mode {
                    0 => self.proj_stack = self.proj_mtx,
                    1 | 2 => {
                        self.pos_stack[idx] = self.pos_mtx;
                        self.vec_stack[idx] = self.vec_mtx;
                    }
                    _ => {}
                }
            }
            0x14 => {
                let idx = (p[0] & 31) as usize;
                match self.mtx_mode {
                    0 => self.proj_mtx = self.proj_stack,
                    1 | 2 => {
                        self.pos_mtx = self.pos_stack[idx];
                        self.vec_mtx = self.vec_stack[idx];
                    }
                    _ => {}
                }
            }
            0x15 => match self.mtx_mode {
                0 => self.proj_mtx = IDENTITY,
                1 => self.pos_mtx = IDENTITY,
                2 => {
                    self.pos_mtx = IDENTITY;
                    self.vec_mtx = IDENTITY;
                }
                _ => self.tex_mtx = IDENTITY,
            },
            0x16 => {
                let mut m = [0i32; 16];
                for i in 0..16 {
                    m[i] = p[i] as i32;
                }
                match self.mtx_mode {
                    0 => self.proj_mtx = m,
                    1 => self.pos_mtx = m,
                    2 => {
                        self.pos_mtx = m;
                        self.vec_mtx = m;
                    }
                    _ => self.tex_mtx = m,
                }
            }
            0x17 => {
                let mut m = IDENTITY;
                for r in 0..4 {
                    for c in 0..3 {
                        m[r * 4 + c] = p[r * 3 + c] as i32;
                    }
                }
                match self.mtx_mode {
                    0 => self.proj_mtx = m,
                    1 => self.pos_mtx = m,
                    2 => {
                        self.pos_mtx = m;
                        self.vec_mtx = m;
                    }
                    _ => self.tex_mtx = m,
                }
            }
            0x18 => {
                let mut m = [0i32; 16];
                for i in 0..16 {
                    m[i] = p[i] as i32;
                }
                match self.mtx_mode {
                    0 => self.proj_mtx = mat_mul_4x4(&m, &self.proj_mtx),
                    1 => self.pos_mtx = mat_mul_4x4(&m, &self.pos_mtx),
                    2 => {
                        self.pos_mtx = mat_mul_4x4(&m, &self.pos_mtx);
                        self.vec_mtx = mat_mul_4x4(&m, &self.vec_mtx);
                    }
                    _ => self.tex_mtx = mat_mul_4x4(&m, &self.tex_mtx),
                }
            }
            0x19 => {
                let mut m = IDENTITY;
                for r in 0..4 {
                    for c in 0..3 {
                        m[r * 4 + c] = p[r * 3 + c] as i32;
                    }
                }
                match self.mtx_mode {
                    0 => self.proj_mtx = mat_mul_4x4(&m, &self.proj_mtx),
                    1 => self.pos_mtx = mat_mul_4x4(&m, &self.pos_mtx),
                    2 => {
                        self.pos_mtx = mat_mul_4x4(&m, &self.pos_mtx);
                        self.vec_mtx = mat_mul_4x4(&m, &self.vec_mtx);
                    }
                    _ => self.tex_mtx = mat_mul_4x4(&m, &self.tex_mtx),
                }
            }
            0x1A => {
                let mut m = IDENTITY;
                for r in 0..3 {
                    for c in 0..3 {
                        m[r * 4 + c] = p[r * 3 + c] as i32;
                    }
                }
                match self.mtx_mode {
                    0 => self.proj_mtx = mat_mul_4x4(&m, &self.proj_mtx),
                    1 => self.pos_mtx = mat_mul_4x4(&m, &self.pos_mtx),
                    2 => {
                        self.pos_mtx = mat_mul_4x4(&m, &self.pos_mtx);
                        self.vec_mtx = mat_mul_4x4(&m, &self.vec_mtx);
                    }
                    _ => self.tex_mtx = mat_mul_4x4(&m, &self.tex_mtx),
                }
            }
            0x1B => {
                let mut m = IDENTITY;
                m[0] = p[0] as i32;
                m[5] = p[1] as i32;
                m[10] = p[2] as i32;
                match self.mtx_mode {
                    0 => self.proj_mtx = mat_mul_4x4(&m, &self.proj_mtx),
                    1 | 2 => self.pos_mtx = mat_mul_4x4(&m, &self.pos_mtx),
                    _ => self.tex_mtx = mat_mul_4x4(&m, &self.tex_mtx),
                }
            }
            0x1C => {
                let mut m = IDENTITY;
                m[12] = p[0] as i32;
                m[13] = p[1] as i32;
                m[14] = p[2] as i32;
                match self.mtx_mode {
                    0 => self.proj_mtx = mat_mul_4x4(&m, &self.proj_mtx),
                    1 => self.pos_mtx = mat_mul_4x4(&m, &self.pos_mtx),
                    2 => self.pos_mtx = mat_mul_4x4(&m, &self.pos_mtx),
                    _ => self.tex_mtx = mat_mul_4x4(&m, &self.tex_mtx),
                }
            }
            0x50 => {
                self.num_polys = 0;
                self.num_verts = 0;
            }
            _ => {}
        }
    }
}
