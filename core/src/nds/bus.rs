use crate::bios::DsBiosSet;
use crate::nds::cp15::Cp15;
use crate::nds::dma::Dma;
use crate::nds::gpu2d::Engine2d;
use crate::nds::gpu3d::Gpu3d;
use crate::nds::ipc::Ipc;
use crate::nds::math::MathUnit;
use crate::nds::rtc::Rtc;
use crate::nds::sdcard::SdCard;
use crate::nds::slot1::Slot1Card;
use crate::nds::slot2::Slot2Device;
use crate::nds::spi::Spi;
use crate::nds::spu::Spu;
use crate::nds::timers::Timers;
use crate::nds::wifi::Wifi;

pub const MAIN_RAM_SIZE: usize = 4 * 1024 * 1024;
pub const SHARED_WRAM_SIZE: usize = 32 * 1024;
pub const ARM7_WRAM_SIZE: usize = 64 * 1024;
pub const ITCM_SIZE: usize = 32 * 1024;
pub const DTCM_SIZE: usize = 16 * 1024;

// VRAM banks: A..D = 128K, E = 64K, F = 16K, G = 16K, H = 32K, I = 16K
pub const VRAM_SIZES: [usize; 9] = [
    128 * 1024,
    128 * 1024,
    128 * 1024,
    128 * 1024,
    64 * 1024,
    16 * 1024,
    16 * 1024,
    32 * 1024,
    16 * 1024,
];
pub const VRAM_OFFSETS: [usize; 9] = [
    0,
    128 * 1024,
    256 * 1024,
    384 * 1024,
    512 * 1024,
    576 * 1024,
    592 * 1024,
    608 * 1024,
    640 * 1024,
];
pub const VRAM_TOTAL_SIZE: usize = 656 * 1024;

pub struct Bus {
    pub bios9: Vec<u8>,
    pub bios7: Vec<u8>,
    pub main_ram: Vec<u8>,
    pub shared_wram: Vec<u8>,
    pub arm7_wram: Vec<u8>,
    pub itcm: Vec<u8>,
    pub dtcm: Vec<u8>,
    pub vram: Vec<u8>,
    pub pal: Vec<u8>,
    pub oam: Vec<u8>,

    pub vram_cnt: [u8; 9],
    pub wram_cnt: u8,
    pub exmem_cnt: u16,
    pub exmem_stat: u16,
    pub powcnt1: u16,
    pub powcnt2: u16,
    pub postflg9: u8,
    pub postflg7: u8,
    pub biosprot: u16,
    pub halt9: bool,
    pub halt7: bool,

    pub dispstat9: u16,
    pub dispstat7: u16,
    pub vcount: u16,

    pub ie9: u32,
    pub if9: u32,
    pub ime9: u32,
    pub ie7: u32,
    pub if7: u32,
    pub ime7: u32,

    pub keyinput: u16,
    pub extkeyin: u16,
    pub keycnt: u16,

    pub auxspicnt: u16,
    pub auxspidata: u8,
    pub romctrl: u32,
    pub rom_words_left: u32,

    pub wifi: Wifi,
    /// Optional inserted Slot-1 DS cartridge.
    pub slot1: Option<Slot1Card>,
    /// Placeholder SD Card state.
    pub sd: Option<SdCard>,
    /// Slot-2 peripheral device (Empty, GBA Game, Memory Pak, Rumble Pak).
    pub slot2: Slot2Device,
    /// Set to `true` when ARM7 writes `0x40` to `HALTCNT` (switch hardware into GBA mode).
    pub enter_gba_mode: bool,

    pub cp15: Cp15,
    pub timers9: Timers,
    pub timers7: Timers,
    pub dma9: Dma,
    pub dma7: Dma,
    pub math: MathUnit,
    pub ipc: Ipc,
    pub spi: Spi,
    pub rtc: Rtc,
    pub spu: Spu,
    pub gpu_a: Engine2d,
    pub gpu_b: Engine2d,
    pub gpu3d: Gpu3d,

    pub arm7_last_bios_opcode: u32,
    pub arm7_pc_in_bios: bool,
    pub frame_count: u64,
    /// Monotonically incremented whenever observable memory, I/O, input, or
    /// side-effecting peripheral state changes (used by dynamic idle-loop detection).
    pub io_gen: u64,
    pub ram_gen: u64,
    pub mem_read_seq9: u64,
    pub mem_read_seq7: u64,

    // Cached 16 KiB VRAM bank page tables (`>= 0` = direct byte offset in `vram`,
    // `-1` = unmapped, `-2` = overlapping multi-bank fallback).
    vram_abg_lut: [i32; 32],
    vram_bbg_lut: [i32; 8],
    vram_aobj_lut: [i32; 16],
    vram_bobj_lut: [i32; 8],
    vram_lcdc_lut: [i32; 41],
    vram_arm7_lut: [i32; 16],
}

impl Bus {
    pub fn new(bios: DsBiosSet) -> Self {
        Self {
            bios9: bios.bios9,
            bios7: bios.bios7,
            main_ram: vec![0; MAIN_RAM_SIZE],
            shared_wram: vec![0; SHARED_WRAM_SIZE],
            arm7_wram: vec![0; ARM7_WRAM_SIZE],
            itcm: vec![0; ITCM_SIZE],
            dtcm: vec![0; DTCM_SIZE],
            vram: vec![0; VRAM_TOTAL_SIZE],
            pal: vec![0; 2048],
            oam: vec![0; 2048],
            vram_cnt: [0; 9],
            wram_cnt: 0,
            exmem_cnt: 0x6000,
            exmem_stat: 0x6000,
            powcnt1: 0x0001, // LCD enabled
            powcnt2: 0x0001, // Sound enabled
            postflg9: 0,
            postflg7: 0,
            biosprot: 0,
            halt9: false,
            halt7: false,
            dispstat9: 0,
            dispstat7: 0,
            vcount: 0,
            ie9: 0,
            if9: 0,
            ime9: 0,
            ie7: 0,
            if7: 0,
            ime7: 0,
            keyinput: 0x03FF,
            extkeyin: 0x007F, // Lid open (bit 7=0), X/Y/pen released (1)
            keycnt: 0,
            auxspicnt: 0,
            auxspidata: 0,
            romctrl: 0,
            rom_words_left: 0,
            wifi: Wifi::default(),
            slot1: None,
            sd: None,
            slot2: Slot2Device::default(),
            enter_gba_mode: false,
            cp15: Cp15::default(),
            timers9: Timers::default(),
            timers7: Timers::default(),
            dma9: Dma::new(true),
            dma7: Dma::new(false),
            math: MathUnit::default(),
            ipc: Ipc::default(),
            spi: Spi::new(bios.firmware),
            rtc: Rtc::default(),
            spu: Spu::default(),
            gpu_a: Engine2d::new(true),
            gpu_b: Engine2d::new(false),
            gpu3d: Gpu3d::default(),
            arm7_last_bios_opcode: 0,
            arm7_pc_in_bios: true,
            frame_count: 0,
            io_gen: 0,
            ram_gen: 0,
            mem_read_seq9: 0,
            mem_read_seq7: 0,
            vram_abg_lut: [-1; 32],
            vram_bbg_lut: [-1; 8],
            vram_aobj_lut: [-1; 16],
            vram_bobj_lut: [-1; 8],
            vram_lcdc_lut: [-1; 41],
            vram_arm7_lut: [-1; 16],
        }
    }

    fn rebuild_vram_luts(&mut self) {
        let vc = self.vram_cnt;
        let matches = |cnt: u8, mst: u8| (cnt & 0x80) != 0 && (cnt & 0x07) == mst;
        let put = |slot: &mut i32, base: usize| {
            *slot = if *slot == -1 { base as i32 } else { -2 };
        };

        // Region 0: Engine A BG (512K = 32 x 16K)
        self.vram_abg_lut = [-1; 32];
        for page in 0..32usize {
            let off = page * 0x4000;
            for b in 0..4 {
                let c = vc[b];
                if matches(c, 1) {
                    let s = ((c >> 3) & 3) as usize;
                    if off >= s * 0x2_0000 && off < (s + 1) * 0x2_0000 {
                        put(&mut self.vram_abg_lut[page], VRAM_OFFSETS[b] + (off & 0x1_FFFF));
                    }
                }
            }
            if matches(vc[4], 1) && off < 0x1_0000 {
                put(&mut self.vram_abg_lut[page], VRAM_OFFSETS[4] + off);
            }
            for b in 5..7 {
                let c = vc[b];
                if matches(c, 1) {
                    let ofs = ((c >> 3) & 3) as usize;
                    let base = (ofs & 1) * 0x4000 + (ofs >> 1) * 0x1_0000;
                    let masked = off & 0x1_FFFF;
                    if masked >= base && masked < base + 0x4000 {
                        put(&mut self.vram_abg_lut[page], VRAM_OFFSETS[b] + (masked - base));
                    }
                }
            }
        }

        // Region 1: Engine B BG (128K = 8 x 16K)
        self.vram_bbg_lut = [-1; 8];
        for page in 0..8usize {
            let off = page * 0x4000;
            if matches(vc[2], 4) {
                put(&mut self.vram_bbg_lut[page], VRAM_OFFSETS[2] + off);
            }
            if matches(vc[7], 1) {
                put(&mut self.vram_bbg_lut[page], VRAM_OFFSETS[7] + (off & 0x7FFF));
            }
            if matches(vc[8], 1) {
                let m = off & 0xFFFF;
                if m >= 0x8000 {
                    put(&mut self.vram_bbg_lut[page], VRAM_OFFSETS[8] + (m - 0x8000));
                }
            }
        }

        // Region 2: Engine A OBJ (256K = 16 x 16K)
        self.vram_aobj_lut = [-1; 16];
        for page in 0..16usize {
            let off = page * 0x4000;
            for b in 0..2 {
                let c = vc[b];
                if matches(c, 2) {
                    let s = ((c >> 3) & 1) as usize;
                    if off >= s * 0x2_0000 && off < (s + 1) * 0x2_0000 {
                        put(&mut self.vram_aobj_lut[page], VRAM_OFFSETS[b] + (off & 0x1_FFFF));
                    }
                }
            }
            if matches(vc[4], 2) && off < 0x1_0000 {
                put(&mut self.vram_aobj_lut[page], VRAM_OFFSETS[4] + off);
            }
            for b in 5..7 {
                let c = vc[b];
                if matches(c, 2) {
                    let ofs = ((c >> 3) & 3) as usize;
                    let base = (ofs & 1) * 0x4000 + (ofs >> 1) * 0x1_0000;
                    let masked = off & 0x1_FFFF;
                    if masked >= base && masked < base + 0x4000 {
                        put(&mut self.vram_aobj_lut[page], VRAM_OFFSETS[b] + (masked - base));
                    }
                }
            }
        }

        // Region 3: Engine B OBJ (128K = 8 x 16K)
        self.vram_bobj_lut = [-1; 8];
        for page in 0..8usize {
            let off = page * 0x4000;
            if matches(vc[3], 4) {
                put(&mut self.vram_bobj_lut[page], VRAM_OFFSETS[3] + off);
            }
            if matches(vc[8], 2) {
                put(&mut self.vram_bobj_lut[page], VRAM_OFFSETS[8] + (off & 0x3FFF));
            }
        }

        // Region 4: LCDC (656K = 41 x 16K)
        self.vram_lcdc_lut = [-1; 41];
        const BASES: [usize; 9] = [
            0x00000, 0x20000, 0x40000, 0x60000, 0x80000, 0x90000, 0x94000, 0x98000, 0xA0000,
        ];
        for page in 0..41usize {
            let off = page * 0x4000;
            for b in 0..9 {
                if matches(vc[b], 0) && off >= BASES[b] && off < BASES[b] + VRAM_SIZES[b] {
                    put(&mut self.vram_lcdc_lut[page], VRAM_OFFSETS[b] + (off - BASES[b]));
                }
            }
        }

        // Region 5: ARM7 VRAM (256K = 16 x 16K)
        self.vram_arm7_lut = [-1; 16];
        for page in 0..16usize {
            let off = page * 0x4000;
            for b in 2..4 {
                let c = vc[b];
                if matches(c, 2) {
                    let s = ((c >> 3) & 1) as usize;
                    if off >= s * 0x2_0000 && off < (s + 1) * 0x2_0000 {
                        put(&mut self.vram_arm7_lut[page], VRAM_OFFSETS[b] + (off & 0x1_FFFF));
                    }
                }
            }
        }
    }

    #[inline(always)]
    fn vram_lut_lookup(&self, region: u8, addr: u32) -> (i32, usize) {
        match region {
            0 => {
                let off = (addr & 0x7_FFFF) as usize;
                (self.vram_abg_lut[off >> 14], off & 0x3FFF)
            }
            1 => {
                let off = (addr & 0x1_FFFF) as usize;
                (self.vram_bbg_lut[off >> 14], off & 0x3FFF)
            }
            2 => {
                let off = (addr & 0x3_FFFF) as usize;
                (self.vram_aobj_lut[off >> 14], off & 0x3FFF)
            }
            3 => {
                let off = (addr & 0x1_FFFF) as usize;
                (self.vram_bobj_lut[off >> 14], off & 0x3FFF)
            }
            4 => {
                let off = (addr & 0xF_FFFF) as usize;
                let page = off >> 14;
                if page < 41 {
                    (self.vram_lcdc_lut[page], off & 0x3FFF)
                } else {
                    (-1, 0)
                }
            }
            5 => {
                let off = (addr & 0x3_FFFF) as usize;
                (self.vram_arm7_lut[off >> 14], off & 0x3FFF)
            }
            _ => (-1, 0),
        }
    }

    #[inline(always)]
    pub fn bump_io_gen(&mut self) {
        self.io_gen = self.io_gen.wrapping_add(1);
    }

    #[inline(always)]
    pub fn bump_ram_gen(&mut self) {
        self.ram_gen = self.ram_gen.wrapping_add(1);
    }

    pub fn set_touch(&mut self, down: bool, x: u8, y: u8) {
        self.bump_io_gen();
        self.spi.set_touch(down, x, y);
        if down {
            self.extkeyin &= !(1 << 6);
        } else {
            self.extkeyin |= 1 << 6;
        }
    }

    pub fn set_keys(&mut self, mask: u16) {
        self.bump_io_gen();
        // mask bits: 0=A, 1=B, 2=Sel, 3=Start, 4=R, 5=L, 6=Up, 7=Down, 8=Right?, wait standard GBA order:
        // 0=A,1=B,2=Select,3=Start,4=Right,5=Left,6=Up,7=Down,8=R,9=L,10=X,11=Y
        self.keyinput = (!mask) & 0x03FF;
        let x_down = (mask & (1 << 10)) != 0;
        let y_down = (mask & (1 << 11)) != 0;
        if x_down {
            self.extkeyin &= !1;
        } else {
            self.extkeyin |= 1;
        }
        if y_down {
            self.extkeyin &= !2;
        } else {
            self.extkeyin |= 2;
        }
    }

    // --- VRAM bank lookup helpers ---
    #[inline(always)]
    fn vram_matches(cnt: u8, mst: u8) -> bool {
        (cnt & 0x80) != 0 && (cnt & 0x07) == mst
    }

    fn vram_read8_mapped(&self, region: u8, addr: u32) -> u8 {
        let mut val = 0u8;
        let mut hit = false;
        // region: 0=ABG, 1=BBG, 2=AOBJ, 3=BOBJ, 4=LCDC, 5=ARM7
        match region {
            0 => {
                // Engine A BG: 0x06000000..0x0607FFFF (512K)
                let off = (addr & 0x7_FFFF) as usize;
                for b in 0..4 {
                    let c = self.vram_cnt[b];
                    if Self::vram_matches(c, 1) {
                        let slot = ((c >> 3) & 3) as usize;
                        if off >= slot * 0x2_0000 && off < (slot + 1) * 0x2_0000 {
                            val |= self.vram[VRAM_OFFSETS[b] + (off & 0x1_FFFF)];
                            hit = true;
                        }
                    }
                }
                if Self::vram_matches(self.vram_cnt[4], 1) && off < 0x1_0000 {
                    val |= self.vram[VRAM_OFFSETS[4] + off];
                    hit = true;
                }
                for b in 5..7 {
                    let c = self.vram_cnt[b];
                    if Self::vram_matches(c, 1) {
                        let ofs = ((c >> 3) & 3) as usize;
                        let base = (ofs & 1) * 0x4000 + (ofs >> 1) * 0x1_0000;
                        let masked = off & 0x1_FFFF;
                        if masked >= base && masked < base + 0x4000 {
                            val |= self.vram[VRAM_OFFSETS[b] + (masked - base)];
                            hit = true;
                        }
                    }
                }
            }
            1 => {
                // Engine B BG: 0x06200000..0x0621FFFF (128K)
                let off = (addr & 0x1_FFFF) as usize;
                if Self::vram_matches(self.vram_cnt[2], 4) {
                    val |= self.vram[VRAM_OFFSETS[2] + off];
                    hit = true;
                }
                if Self::vram_matches(self.vram_cnt[7], 1) {
                    val |= self.vram[VRAM_OFFSETS[7] + (off & 0x7FFF)];
                    hit = true;
                }
                if Self::vram_matches(self.vram_cnt[8], 1) {
                    let m = off & 0xFFFF;
                    if m >= 0x8000 {
                        val |= self.vram[VRAM_OFFSETS[8] + (m - 0x8000)];
                        hit = true;
                    }
                }
            }
            2 => {
                // Engine A OBJ: 0x06400000..0x0643FFFF (256K)
                let off = (addr & 0x3_FFFF) as usize;
                for b in 0..2 {
                    let c = self.vram_cnt[b];
                    if Self::vram_matches(c, 2) {
                        let slot = ((c >> 3) & 1) as usize;
                        if off >= slot * 0x2_0000 && off < (slot + 1) * 0x2_0000 {
                            val |= self.vram[VRAM_OFFSETS[b] + (off & 0x1_FFFF)];
                            hit = true;
                        }
                    }
                }
                if Self::vram_matches(self.vram_cnt[4], 2) && off < 0x1_0000 {
                    val |= self.vram[VRAM_OFFSETS[4] + off];
                    hit = true;
                }
                for b in 5..7 {
                    let c = self.vram_cnt[b];
                    if Self::vram_matches(c, 2) {
                        let ofs = ((c >> 3) & 3) as usize;
                        let base = (ofs & 1) * 0x4000 + (ofs >> 1) * 0x1_0000;
                        let masked = off & 0x1_FFFF;
                        if masked >= base && masked < base + 0x4000 {
                            val |= self.vram[VRAM_OFFSETS[b] + (masked - base)];
                            hit = true;
                        }
                    }
                }
            }
            3 => {
                // Engine B OBJ: 0x06600000..0x0661FFFF (128K)
                let off = (addr & 0x1_FFFF) as usize;
                if Self::vram_matches(self.vram_cnt[3], 4) {
                    val |= self.vram[VRAM_OFFSETS[3] + off];
                    hit = true;
                }
                if Self::vram_matches(self.vram_cnt[8], 2) {
                    val |= self.vram[VRAM_OFFSETS[8] + (off & 0x3FFF)];
                    hit = true;
                }
            }
            4 => {
                // LCDC: 0x06800000..0x068A3FFF
                let off = (addr & 0xF_FFFF) as usize;
                const BASES: [usize; 9] = [
                    0x00000, 0x20000, 0x40000, 0x60000, 0x80000, 0x90000, 0x94000, 0x98000, 0xA0000,
                ];
                for b in 0..9 {
                    if Self::vram_matches(self.vram_cnt[b], 0)
                        && off >= BASES[b]
                        && off < BASES[b] + VRAM_SIZES[b]
                    {
                        val |= self.vram[VRAM_OFFSETS[b] + (off - BASES[b])];
                        hit = true;
                    }
                }
            }
            5 => {
                // ARM7 VRAM: 0x06000000..0x0603FFFF (256K)
                let off = (addr & 0x3_FFFF) as usize;
                for b in 2..4 {
                    let c = self.vram_cnt[b];
                    if Self::vram_matches(c, 2) {
                        let slot = ((c >> 3) & 1) as usize;
                        if off >= slot * 0x2_0000 && off < (slot + 1) * 0x2_0000 {
                            val |= self.vram[VRAM_OFFSETS[b] + (off & 0x1_FFFF)];
                            hit = true;
                        }
                    }
                }
            }
            _ => {}
        }
        if hit {
            val
        } else {
            0
        }
    }

    fn vram_write8_mapped(&mut self, region: u8, addr: u32, val: u8) {
        match region {
            0 => {
                let off = (addr & 0x7_FFFF) as usize;
                for b in 0..4 {
                    let c = self.vram_cnt[b];
                    if Self::vram_matches(c, 1) {
                        let slot = ((c >> 3) & 3) as usize;
                        if off >= slot * 0x2_0000 && off < (slot + 1) * 0x2_0000 {
                            self.vram[VRAM_OFFSETS[b] + (off & 0x1_FFFF)] = val;
                        }
                    }
                }
                if Self::vram_matches(self.vram_cnt[4], 1) && off < 0x1_0000 {
                    self.vram[VRAM_OFFSETS[4] + off] = val;
                }
                for b in 5..7 {
                    let c = self.vram_cnt[b];
                    if Self::vram_matches(c, 1) {
                        let ofs = ((c >> 3) & 3) as usize;
                        let base = (ofs & 1) * 0x4000 + (ofs >> 1) * 0x1_0000;
                        let masked = off & 0x1_FFFF;
                        if masked >= base && masked < base + 0x4000 {
                            self.vram[VRAM_OFFSETS[b] + (masked - base)] = val;
                        }
                    }
                }
            }
            1 => {
                let off = (addr & 0x1_FFFF) as usize;
                if Self::vram_matches(self.vram_cnt[2], 4) {
                    self.vram[VRAM_OFFSETS[2] + off] = val;
                }
                if Self::vram_matches(self.vram_cnt[7], 1) {
                    self.vram[VRAM_OFFSETS[7] + (off & 0x7FFF)] = val;
                }
                if Self::vram_matches(self.vram_cnt[8], 1) {
                    let m = off & 0xFFFF;
                    if m >= 0x8000 {
                        self.vram[VRAM_OFFSETS[8] + (m - 0x8000)] = val;
                    }
                }
            }
            2 => {
                let off = (addr & 0x3_FFFF) as usize;
                for b in 0..2 {
                    let c = self.vram_cnt[b];
                    if Self::vram_matches(c, 2) {
                        let slot = ((c >> 3) & 1) as usize;
                        if off >= slot * 0x2_0000 && off < (slot + 1) * 0x2_0000 {
                            self.vram[VRAM_OFFSETS[b] + (off & 0x1_FFFF)] = val;
                        }
                    }
                }
                if Self::vram_matches(self.vram_cnt[4], 2) && off < 0x1_0000 {
                    self.vram[VRAM_OFFSETS[4] + off] = val;
                }
                for b in 5..7 {
                    let c = self.vram_cnt[b];
                    if Self::vram_matches(c, 2) {
                        let ofs = ((c >> 3) & 3) as usize;
                        let base = (ofs & 1) * 0x4000 + (ofs >> 1) * 0x1_0000;
                        let masked = off & 0x1_FFFF;
                        if masked >= base && masked < base + 0x4000 {
                            self.vram[VRAM_OFFSETS[b] + (masked - base)] = val;
                        }
                    }
                }
            }
            3 => {
                let off = (addr & 0x1_FFFF) as usize;
                if Self::vram_matches(self.vram_cnt[3], 4) {
                    self.vram[VRAM_OFFSETS[3] + off] = val;
                }
                if Self::vram_matches(self.vram_cnt[8], 2) {
                    self.vram[VRAM_OFFSETS[8] + (off & 0x3FFF)] = val;
                }
            }
            4 => {
                let off = (addr & 0xF_FFFF) as usize;
                const BASES: [usize; 9] = [
                    0x00000, 0x20000, 0x40000, 0x60000, 0x80000, 0x90000, 0x94000, 0x98000, 0xA0000,
                ];
                for b in 0..9 {
                    if Self::vram_matches(self.vram_cnt[b], 0)
                        && off >= BASES[b]
                        && off < BASES[b] + VRAM_SIZES[b]
                    {
                        self.vram[VRAM_OFFSETS[b] + (off - BASES[b])] = val;
                    }
                }
            }
            5 => {
                let off = (addr & 0x3_FFFF) as usize;
                for b in 2..4 {
                    let c = self.vram_cnt[b];
                    if Self::vram_matches(c, 2) {
                        let slot = ((c >> 3) & 1) as usize;
                        if off >= slot * 0x2_0000 && off < (slot + 1) * 0x2_0000 {
                            self.vram[VRAM_OFFSETS[b] + (off & 0x1_FFFF)] = val;
                        }
                    }
                }
            }
            _ => {}
        }
    }

    #[inline(always)]
    pub fn vram_read16(&self, region: u8, addr: u32) -> u16 {
        let (entry, page_off) = self.vram_lut_lookup(region, addr & !1);
        if entry >= 0 {
            let idx = entry as usize + page_off;
            u16::from_le_bytes([self.vram[idx], self.vram[idx + 1]])
        } else if entry == -1 {
            0
        } else {
            let lo = self.vram_read8_mapped(region, addr) as u16;
            let hi = self.vram_read8_mapped(region, addr + 1) as u16;
            lo | (hi << 8)
        }
    }

    #[inline(always)]
    fn vram_write16(&mut self, region: u8, addr: u32, val: u16) {
        let (entry, page_off) = self.vram_lut_lookup(region, addr & !1);
        if entry >= 0 {
            let idx = entry as usize + page_off;
            let b = val.to_le_bytes();
            self.vram[idx] = b[0];
            self.vram[idx + 1] = b[1];
        } else if entry != -1 {
            self.vram_write8_mapped(region, addr, val as u8);
            self.vram_write8_mapped(region, addr + 1, (val >> 8) as u8);
        }
    }

    pub fn read_bg_extpal(&self, is_a: bool, slot: usize, pal_num: usize, idx: usize) -> u16 {
        let off = slot * 0x2000 + pal_num * 512 + idx * 2;
        if is_a {
            let mut v = 0u16;
            if Self::vram_matches(self.vram_cnt[4], 4) && off + 1 < 0x8000 {
                let b = VRAM_OFFSETS[4] + off;
                v |= u16::from_le_bytes([self.vram[b], self.vram[b + 1]]);
            }
            for bank in 5..7 {
                let c = self.vram_cnt[bank];
                if Self::vram_matches(c, 4) {
                    let s = ((c >> 3) & 1) as usize * 2;
                    if slot >= s && slot < s + 2 {
                        let b = VRAM_OFFSETS[bank] + (off & 0x3FFF);
                        v |= u16::from_le_bytes([self.vram[b], self.vram[b + 1]]);
                    }
                }
            }
            v
        } else if Self::vram_matches(self.vram_cnt[7], 2) && off + 1 < 0x8000 {
            let b = VRAM_OFFSETS[7] + off;
            u16::from_le_bytes([self.vram[b], self.vram[b + 1]])
        } else {
            0
        }
    }

    pub fn read_obj_extpal(&self, is_a: bool, pal_num: usize, idx: usize) -> u16 {
        let off = pal_num * 512 + idx * 2;
        if is_a {
            let mut v = 0u16;
            for bank in 5..7 {
                if Self::vram_matches(self.vram_cnt[bank], 5) && off + 1 < 0x2000 {
                    let b = VRAM_OFFSETS[bank] + off;
                    v |= u16::from_le_bytes([self.vram[b], self.vram[b + 1]]);
                }
            }
            v
        } else if Self::vram_matches(self.vram_cnt[8], 3) && off + 1 < 0x2000 {
            let b = VRAM_OFFSETS[8] + off;
            u16::from_le_bytes([self.vram[b], self.vram[b + 1]])
        } else {
            0
        }
    }

    // --- Shared WRAM helpers ---
    fn read_swram9(&self, addr: u32) -> u8 {
        let off = addr as usize;
        match self.wram_cnt & 3 {
            0 => self.shared_wram[off & 0x7FFF],
            1 => self.shared_wram[0x4000 + (off & 0x3FFF)],
            2 => self.shared_wram[off & 0x3FFF],
            _ => 0,
        }
    }

    fn write_swram9(&mut self, addr: u32, val: u8) {
        let off = addr as usize;
        match self.wram_cnt & 3 {
            0 => self.shared_wram[off & 0x7FFF] = val,
            1 => self.shared_wram[0x4000 + (off & 0x3FFF)] = val,
            2 => self.shared_wram[off & 0x3FFF] = val,
            _ => {}
        }
    }

    fn read_swram7(&self, addr: u32) -> u8 {
        let off = addr as usize;
        match self.wram_cnt & 3 {
            0 => self.arm7_wram[off & 0xFFFF],
            1 => self.shared_wram[off & 0x3FFF],
            2 => self.shared_wram[0x4000 + (off & 0x3FFF)],
            _ => self.shared_wram[off & 0x7FFF],
        }
    }

    fn write_swram7(&mut self, addr: u32, val: u8) {
        let off = addr as usize;
        match self.wram_cnt & 3 {
            0 => self.arm7_wram[off & 0xFFFF] = val,
            1 => self.shared_wram[off & 0x3FFF] = val,
            2 => self.shared_wram[0x4000 + (off & 0x3FFF)] = val,
            _ => self.shared_wram[off & 0x7FFF] = val,
        }
    }

    // --- ARM9 memory access ---
    #[inline(always)]
    fn is_itcm_fetch(&self, addr: u32) -> bool {
        self.cp15.itcm_enable && !self.cp15.itcm_load_mode && addr < self.cp15.itcm_size
    }

    #[inline(always)]
    fn is_itcm_data(&self, addr: u32) -> bool {
        self.cp15.itcm_enable && addr < self.cp15.itcm_size
    }

    #[inline(always)]
    fn is_dtcm_data(&self, addr: u32) -> bool {
        self.cp15.dtcm_enable
            && addr >= self.cp15.dtcm_base
            && addr < self.cp15.dtcm_base.wrapping_add(self.cp15.dtcm_size)
    }

    #[inline(always)]
    pub fn fetch32_9(&self, addr: u32) -> u32 {
        let a = addr & !3;
        if self.is_itcm_fetch(a) {
            let o = (a as usize) & (ITCM_SIZE - 4);
            let s = &self.itcm[o..o + 4];
            return u32::from_le_bytes([s[0], s[1], s[2], s[3]]);
        }
        match a >> 24 {
            0x02 => {
                let o = (a as usize) & (MAIN_RAM_SIZE - 4);
                let s = &self.main_ram[o..o + 4];
                u32::from_le_bytes([s[0], s[1], s[2], s[3]])
            }
            0x03 => {
                let b0 = self.read_swram9(a) as u32;
                let b1 = self.read_swram9(a + 1) as u32;
                let b2 = self.read_swram9(a + 2) as u32;
                let b3 = self.read_swram9(a + 3) as u32;
                b0 | (b1 << 8) | (b2 << 16) | (b3 << 24)
            }
            0xFF if a >= 0xFFFF_0000 && a < 0xFFFF_1000 => {
                let o = (a - 0xFFFF_0000) as usize;
                u32::from_le_bytes([
                    self.bios9[o],
                    self.bios9[o + 1],
                    self.bios9[o + 2],
                    self.bios9[o + 3],
                ])
            }
            _ => 0,
        }
    }

    #[inline(always)]
    pub fn fetch16_9(&self, addr: u32) -> u16 {
        let w = self.fetch32_9(addr & !3);
        if (addr & 2) != 0 {
            (w >> 16) as u16
        } else {
            w as u16
        }
    }

    #[inline(always)]
    pub fn read8_9(&mut self, addr: u32) -> u8 {
        if self.is_dtcm_data(addr) {
            self.mem_read_seq9 = self.mem_read_seq9.wrapping_add(1);
            return self.dtcm[((addr - self.cp15.dtcm_base) as usize) & (DTCM_SIZE - 1)];
        }
        if self.is_itcm_data(addr) {
            self.mem_read_seq9 = self.mem_read_seq9.wrapping_add(1);
            return self.itcm[(addr as usize) & (ITCM_SIZE - 1)];
        }
        let region = addr >> 24;
        if region != 0x04 {
            self.mem_read_seq9 = self.mem_read_seq9.wrapping_add(1);
        }
        match region {
            0x02 => self.main_ram[(addr as usize) & (MAIN_RAM_SIZE - 1)],
            0x03 => self.read_swram9(addr),
            0x04 => self.io_read8_9(addr - 0x0400_0000),
            0x05 => self.pal[(addr as usize) & 0x7FF],
            0x06 => {
                let region = match (addr >> 20) & 0xF {
                    0..=1 => 0,
                    2..=3 => 1,
                    4..=5 => 2,
                    6..=7 => 3,
                    _ => 4,
                };
                self.vram_read8_mapped(region, addr)
            }
            0x07 => self.oam[(addr as usize) & 0x7FF],
            0x08..=0x09 => self.read_gba_slot8(addr), // No GBA cart
            0xFF if addr >= 0xFFFF_0000 && addr < 0xFFFF_1000 => {
                self.bios9[(addr - 0xFFFF_0000) as usize]
            }
            _ => 0,
        }
    }

    #[inline(always)]
    pub fn read16_9(&mut self, addr: u32) -> u16 {
        let a = addr & !1;
        if self.is_dtcm_data(a) {
            self.mem_read_seq9 = self.mem_read_seq9.wrapping_add(1);
            let o = ((a - self.cp15.dtcm_base) as usize) & (DTCM_SIZE - 2);
            let s = &self.dtcm[o..o + 2];
            return u16::from_le_bytes([s[0], s[1]]);
        }
        if self.is_itcm_data(a) {
            self.mem_read_seq9 = self.mem_read_seq9.wrapping_add(1);
            let o = (a as usize) & (ITCM_SIZE - 2);
            let s = &self.itcm[o..o + 2];
            return u16::from_le_bytes([s[0], s[1]]);
        }
        let region = a >> 24;
        if region != 0x04 {
            self.mem_read_seq9 = self.mem_read_seq9.wrapping_add(1);
        }
        match region {
            0x02 => {
                let o = (a as usize) & (MAIN_RAM_SIZE - 2);
                let s = &self.main_ram[o..o + 2];
                u16::from_le_bytes([s[0], s[1]])
            }
            0x03 => (self.read_swram9(a) as u16) | ((self.read_swram9(a + 1) as u16) << 8),
            0x04 => self.io_read16_9(a - 0x0400_0000),
            0x05 => {
                let o = (a as usize) & 0x7FE;
                let s = &self.pal[o..o + 2];
                u16::from_le_bytes([s[0], s[1]])
            }
            0x06 => {
                let region = match (a >> 20) & 0xF {
                    0..=1 => 0,
                    2..=3 => 1,
                    4..=5 => 2,
                    6..=7 => 3,
                    _ => 4,
                };
                self.vram_read16(region, a)
            }
            0x07 => {
                let o = (a as usize) & 0x7FE;
                let s = &self.oam[o..o + 2];
                u16::from_le_bytes([s[0], s[1]])
            }
            0x08..=0x09 => self.read_gba_slot16(a),
            0xFF if a >= 0xFFFF_0000 && a < 0xFFFF_1000 => {
                let o = (a - 0xFFFF_0000) as usize;
                let s = &self.bios9[o..o + 2];
                u16::from_le_bytes([s[0], s[1]])
            }
            _ => 0,
        }
    }

    #[inline(always)]
    pub fn read32_9(&mut self, addr: u32) -> u32 {
        let a = addr & !3;
        if self.is_dtcm_data(a) {
            self.mem_read_seq9 = self.mem_read_seq9.wrapping_add(1);
            let o = ((a - self.cp15.dtcm_base) as usize) & (DTCM_SIZE - 4);
            let s = &self.dtcm[o..o + 4];
            return u32::from_le_bytes([s[0], s[1], s[2], s[3]]);
        }
        if self.is_itcm_data(a) {
            self.mem_read_seq9 = self.mem_read_seq9.wrapping_add(1);
            let o = (a as usize) & (ITCM_SIZE - 4);
            let s = &self.itcm[o..o + 4];
            return u32::from_le_bytes([s[0], s[1], s[2], s[3]]);
        }
        let region = a >> 24;
        if region != 0x04 {
            self.mem_read_seq9 = self.mem_read_seq9.wrapping_add(1);
        }
        match region {
            0x02 => {
                let o = (a as usize) & (MAIN_RAM_SIZE - 1);
                u32::from_le_bytes([
                    self.main_ram[o],
                    self.main_ram[o + 1],
                    self.main_ram[o + 2],
                    self.main_ram[o + 3],
                ])
            }
            0x04 => self.io_read32_9(a - 0x0400_0000),
            0xFF if a >= 0xFFFF_0000 && a < 0xFFFF_1000 => {
                let o = (a - 0xFFFF_0000) as usize;
                u32::from_le_bytes([
                    self.bios9[o],
                    self.bios9[o + 1],
                    self.bios9[o + 2],
                    self.bios9[o + 3],
                ])
            }
            _ => (self.read16_9(a) as u32) | ((self.read16_9(a + 2) as u32) << 16),
        }
    }

    #[inline(always)]
    pub fn write8_9(&mut self, addr: u32, val: u8) {
        if self.is_dtcm_data(addr) {
            self.bump_ram_gen();
            self.dtcm[((addr - self.cp15.dtcm_base) as usize) & (DTCM_SIZE - 1)] = val;
            return;
        }
        if self.is_itcm_data(addr) {
            self.bump_ram_gen();
            self.itcm[(addr as usize) & (ITCM_SIZE - 1)] = val;
            return;
        }
        match addr >> 24 {
            0x02 => {
                self.bump_ram_gen();
                self.main_ram[(addr as usize) & (MAIN_RAM_SIZE - 1)] = val;
            }
            0x03 => {
                self.bump_ram_gen();
                self.write_swram9(addr, val);
            }
            0x04 => {
                self.bump_io_gen();
                self.io_write8_9(addr - 0x0400_0000, val);
            }
            0x08..=0x09 => {
                self.bump_ram_gen();
                self.slot2.write8(addr, val);
            }
            // NDS ignores 8-bit writes to Palette, VRAM, and OAM on ARM9
            _ => {}
        }
    }

    #[inline(always)]
    pub fn write16_9(&mut self, addr: u32, val: u16) {
        let a = addr & !1;
        if self.is_dtcm_data(a) {
            self.bump_ram_gen();
            let o = ((a - self.cp15.dtcm_base) as usize) & (DTCM_SIZE - 1);
            let b = val.to_le_bytes();
            self.dtcm[o] = b[0];
            self.dtcm[o + 1] = b[1];
            return;
        }
        if self.is_itcm_data(a) {
            self.bump_ram_gen();
            let o = (a as usize) & (ITCM_SIZE - 1);
            let b = val.to_le_bytes();
            self.itcm[o] = b[0];
            self.itcm[o + 1] = b[1];
            return;
        }
        match a >> 24 {
            0x02 => {
                self.bump_ram_gen();
                let o = (a as usize) & (MAIN_RAM_SIZE - 1);
                let b = val.to_le_bytes();
                self.main_ram[o] = b[0];
                self.main_ram[o + 1] = b[1];
            }
            0x03 => {
                self.bump_ram_gen();
                self.write_swram9(a, val as u8);
                self.write_swram9(a + 1, (val >> 8) as u8);
            }
            0x04 => {
                self.bump_io_gen();
                self.io_write16_9(a - 0x0400_0000, val);
            }
            0x05 => {
                self.bump_ram_gen();
                let o = (a as usize) & 0x7FF;
                let b = val.to_le_bytes();
                self.pal[o] = b[0];
                self.pal[o + 1] = b[1];
            }
            0x06 => {
                self.bump_ram_gen();
                let region = match (a >> 20) & 0xF {
                    0..=1 => 0,
                    2..=3 => 1,
                    4..=5 => 2,
                    6..=7 => 3,
                    _ => 4,
                };
                self.vram_write16(region, a, val);
            }
            0x07 => {
                self.bump_ram_gen();
                let o = (a as usize) & 0x7FF;
                let b = val.to_le_bytes();
                self.oam[o] = b[0];
                self.oam[o + 1] = b[1];
            }
            0x08..=0x09 => {
                self.bump_ram_gen();
                self.slot2.write16(a, val);
            }
            _ => {}
        }
    }

    #[inline(always)]
    pub fn write32_9(&mut self, addr: u32, val: u32) {
        let a = addr & !3;
        if self.is_dtcm_data(a) {
            self.bump_ram_gen();
            let o = ((a - self.cp15.dtcm_base) as usize) & (DTCM_SIZE - 1);
            self.dtcm[o..o + 4].copy_from_slice(&val.to_le_bytes());
            return;
        }
        if self.is_itcm_data(a) {
            self.bump_ram_gen();
            let o = (a as usize) & (ITCM_SIZE - 1);
            self.itcm[o..o + 4].copy_from_slice(&val.to_le_bytes());
            return;
        }
        match a >> 24 {
            0x02 => {
                self.bump_ram_gen();
                let o = (a as usize) & (MAIN_RAM_SIZE - 1);
                self.main_ram[o..o + 4].copy_from_slice(&val.to_le_bytes());
            }
            0x04 => {
                self.bump_io_gen();
                self.io_write32_9(a - 0x0400_0000, val);
            }
            _ => {
                self.write16_9(a, val as u16);
                self.write16_9(a + 2, (val >> 16) as u16);
            }
        }
    }

    // --- ARM7 memory access ---
    #[inline(always)]
    pub fn fetch32_7(&mut self, addr: u32) -> u32 {
        let a = addr & !3;
        self.arm7_pc_in_bios = a < 0x4000;
        let w = match a >> 24 {
            0x00 if a < 0x4000 => {
                let o = a as usize;
                let v = u32::from_le_bytes([
                    self.bios7[o],
                    self.bios7[o + 1],
                    self.bios7[o + 2],
                    self.bios7[o + 3],
                ]);
                self.arm7_last_bios_opcode = v;
                v
            }
            0x02 => {
                let o = (a as usize) & (MAIN_RAM_SIZE - 1);
                u32::from_le_bytes([
                    self.main_ram[o],
                    self.main_ram[o + 1],
                    self.main_ram[o + 2],
                    self.main_ram[o + 3],
                ])
            }
            0x03 => {
                if (a & 0x0080_0000) != 0 {
                    let o = (a as usize) & (ARM7_WRAM_SIZE - 1);
                    u32::from_le_bytes([
                        self.arm7_wram[o],
                        self.arm7_wram[o + 1],
                        self.arm7_wram[o + 2],
                        self.arm7_wram[o + 3],
                    ])
                } else {
                    (self.read_swram7(a) as u32)
                        | ((self.read_swram7(a + 1) as u32) << 8)
                        | ((self.read_swram7(a + 2) as u32) << 16)
                        | ((self.read_swram7(a + 3) as u32) << 24)
                }
            }
            0x06 => (self.vram_read16(5, a) as u32) | ((self.vram_read16(5, a + 2) as u32) << 16),
            _ => 0,
        };
        w
    }

    pub fn fetch16_7(&mut self, addr: u32) -> u16 {
        let w = self.fetch32_7(addr & !3);
        if (addr & 2) != 0 {
            (w >> 16) as u16
        } else {
            w as u16
        }
    }

    #[inline(always)]
    pub fn read8_7(&mut self, addr: u32) -> u8 {
        let region = addr >> 24;
        if region != 0x04 {
            self.mem_read_seq7 = self.mem_read_seq7.wrapping_add(1);
        }
        match region {
            0x00 if addr < 0x4000 => {
                if !self.arm7_pc_in_bios && addr < self.biosprot as u32 {
                    return (self.arm7_last_bios_opcode >> ((addr & 3) * 8)) as u8;
                }
                if !self.arm7_pc_in_bios && self.postflg7 != 0 && self.biosprot == 0 {
                    return (self.arm7_last_bios_opcode >> ((addr & 3) * 8)) as u8;
                }
                self.bios7[addr as usize]
            }
            0x02 => self.main_ram[(addr as usize) & (MAIN_RAM_SIZE - 1)],
            0x03 => {
                if (addr & 0x0080_0000) != 0 {
                    self.arm7_wram[(addr as usize) & (ARM7_WRAM_SIZE - 1)]
                } else {
                    self.read_swram7(addr)
                }
            }
            0x04 => self.io_read8_7(addr - 0x0400_0000),
            0x06 => self.vram_read8_mapped(5, addr),
            0x08..=0x09 => self.read_gba_slot8(addr),
            _ => 0,
        }
    }

    #[inline(always)]
    pub fn read16_7(&mut self, addr: u32) -> u16 {
        let a = addr & !1;
        let region = a >> 24;
        if region != 0x04 {
            self.mem_read_seq7 = self.mem_read_seq7.wrapping_add(1);
        }
        match region {
            0x00 if a < 0x4000 => {
                (self.read8_7(a) as u16) | ((self.read8_7(a + 1) as u16) << 8)
            }
            0x02 => {
                let o = (a as usize) & (MAIN_RAM_SIZE - 1);
                u16::from_le_bytes([self.main_ram[o], self.main_ram[o + 1]])
            }
            0x03 => {
                if (a & 0x0080_0000) != 0 {
                    let o = (a as usize) & (ARM7_WRAM_SIZE - 1);
                    u16::from_le_bytes([self.arm7_wram[o], self.arm7_wram[o + 1]])
                } else {
                    (self.read_swram7(a) as u16) | ((self.read_swram7(a + 1) as u16) << 8)
                }
            }
            0x04 => self.io_read16_7(a - 0x0400_0000),
            0x06 => self.vram_read16(5, a),
            0x08..=0x09 => self.read_gba_slot16(a),
            _ => 0,
        }
    }

    #[inline(always)]
    pub fn read32_7(&mut self, addr: u32) -> u32 {
        let a = addr & !3;
        let region = a >> 24;
        if region != 0x04 {
            self.mem_read_seq7 = self.mem_read_seq7.wrapping_add(1);
        }
        match region {
            0x02 => {
                let o = (a as usize) & (MAIN_RAM_SIZE - 1);
                u32::from_le_bytes([
                    self.main_ram[o],
                    self.main_ram[o + 1],
                    self.main_ram[o + 2],
                    self.main_ram[o + 3],
                ])
            }
            0x03 if (a & 0x0080_0000) != 0 => {
                let o = (a as usize) & (ARM7_WRAM_SIZE - 1);
                u32::from_le_bytes([
                    self.arm7_wram[o],
                    self.arm7_wram[o + 1],
                    self.arm7_wram[o + 2],
                    self.arm7_wram[o + 3],
                ])
            }
            0x04 => self.io_read32_7(a - 0x0400_0000),
            _ => (self.read16_7(a) as u32) | ((self.read16_7(a + 2) as u32) << 16),
        }
    }

    #[inline(always)]
    pub fn write8_7(&mut self, addr: u32, val: u8) {
        match addr >> 24 {
            0x02 => {
                self.bump_ram_gen();
                self.main_ram[(addr as usize) & (MAIN_RAM_SIZE - 1)] = val;
            }
            0x03 => {
                self.bump_ram_gen();
                if (addr & 0x0080_0000) != 0 {
                    self.arm7_wram[(addr as usize) & (ARM7_WRAM_SIZE - 1)] = val;
                } else {
                    self.write_swram7(addr, val);
                }
            }
            0x04 => {
                self.bump_io_gen();
                self.io_write8_7(addr - 0x0400_0000, val);
            }
            0x06 => {
                self.bump_ram_gen();
                self.vram_write8_mapped(5, addr, val);
            }
            0x08..=0x09 => {
                self.bump_ram_gen();
                self.slot2.write8(addr, val);
            }
            _ => {}
        }
    }

    #[inline(always)]
    pub fn write16_7(&mut self, addr: u32, val: u16) {
        let a = addr & !1;
        match a >> 24 {
            0x02 => {
                self.bump_ram_gen();
                let o = (a as usize) & (MAIN_RAM_SIZE - 1);
                let b = val.to_le_bytes();
                self.main_ram[o] = b[0];
                self.main_ram[o + 1] = b[1];
            }
            0x03 => {
                self.bump_ram_gen();
                if (a & 0x0080_0000) != 0 {
                    let o = (a as usize) & (ARM7_WRAM_SIZE - 1);
                    let b = val.to_le_bytes();
                    self.arm7_wram[o] = b[0];
                    self.arm7_wram[o + 1] = b[1];
                } else {
                    self.write_swram7(a, val as u8);
                    self.write_swram7(a + 1, (val >> 8) as u8);
                }
            }
            0x04 => {
                self.bump_io_gen();
                self.io_write16_7(a - 0x0400_0000, val);
            }
            0x06 => {
                self.bump_ram_gen();
                self.vram_write16(5, a, val);
            }
            0x08..=0x09 => {
                self.bump_ram_gen();
                self.slot2.write16(a, val);
            }
            _ => {}
        }
    }

    #[inline(always)]
    pub fn write32_7(&mut self, addr: u32, val: u32) {
        let a = addr & !3;
        match a >> 24 {
            0x02 => {
                self.bump_ram_gen();
                let o = (a as usize) & (MAIN_RAM_SIZE - 1);
                self.main_ram[o..o + 4].copy_from_slice(&val.to_le_bytes());
            }
            0x03 if (a & 0x0080_0000) != 0 => {
                self.bump_ram_gen();
                let o = (a as usize) & (ARM7_WRAM_SIZE - 1);
                self.arm7_wram[o..o + 4].copy_from_slice(&val.to_le_bytes());
            }
            0x04 => {
                self.bump_io_gen();
                self.io_write32_7(a - 0x0400_0000, val);
            }
            _ => {
                self.write16_7(a, val as u16);
                self.write16_7(a + 2, (val >> 16) as u16);
            }
        }
    }

    // --- ARM9 IO ---
    fn io_read8_9(&mut self, off: u32) -> u8 {
        let w = self.io_read32_9(off & !3);
        (w >> ((off & 3) * 8)) as u8
    }

    fn io_read16_9(&mut self, off: u32) -> u16 {
        let w = self.io_read32_9(off & !3);
        (w >> ((off & 2) * 8)) as u16
    }

    fn io_read32_9(&mut self, off: u32) -> u32 {
        match off {
            0x004 => (self.dispstat9 as u32) | ((self.vcount as u32) << 16),
            0x000..=0x05F | 0x064..=0x06F => self.gpu_a.read32(off),
            0x060 => {
                self.bump_ram_gen();
                self.gpu3d.read32(0x060)
            }
            0x0B0..=0x0EF => self.dma9.read32(off),
            0x100..=0x10F => {
                self.bump_ram_gen();
                let idx = ((off - 0x100) / 4) as usize;
                (self.timers9.read16(idx, 0) as u32) | ((self.timers9.read16(idx, 1) as u32) << 16)
            }
            0x130 => (self.keyinput as u32) | ((self.keycnt as u32) << 16),
            0x180 => self.ipc.read_sync(0) as u32,
            0x184 => self.ipc.read_fifo_cnt(0) as u32,
            0x1A0 => (self.auxspicnt as u32) | ((self.auxspidata as u32) << 16),
            0x1A4 => self.romctrl,
            0x1A8 => self.read_card_cmd_word(0),
            0x1AC => self.read_card_cmd_word(4),
            0x204 => self.exmem_cnt as u32,
            0x208 => self.ime9,
            0x210 => self.ie9,
            0x214 => self.if9,
            0x240 => {
                (self.vram_cnt[0] as u32)
                    | ((self.vram_cnt[1] as u32) << 8)
                    | ((self.vram_cnt[2] as u32) << 16)
                    | ((self.vram_cnt[3] as u32) << 24)
            }
            0x244 => {
                (self.vram_cnt[4] as u32)
                    | ((self.vram_cnt[5] as u32) << 8)
                    | ((self.vram_cnt[6] as u32) << 16)
                    | ((self.wram_cnt as u32) << 24)
            }
            0x248 => (self.vram_cnt[7] as u32) | ((self.vram_cnt[8] as u32) << 8),
            0x280..=0x2BF => {
                self.bump_ram_gen();
                self.math.read32(off)
            }
            0x300 => self.postflg9 as u32,
            0x304 => self.powcnt1 as u32,
            0x600..=0x6A3 => {
                self.bump_ram_gen();
                self.gpu3d.read32(off)
            }
            0x1000..=0x106F => self.gpu_b.read32(off - 0x1000),
            0x10_0000 => {
                self.bump_ram_gen();
                let (word, other_irq) = self.ipc.recv_fifo(0);
                self.if7 |= other_irq;
                if other_irq != 0 {
                    self.halt7 = false;
                }
                word
            }
            0x10_0010 => {
                self.bump_ram_gen();
                self.read_gamecard_data(true)
            } // No game card
            _ => 0,
        }
    }

    fn io_write8_9(&mut self, off: u32, val: u8) {
        match off {
            0x1A8..=0x1AF => self.write_card_cmd_byte((off - 0x1A8) as usize, val),
            0x240..=0x243 => {
                self.vram_cnt[(off - 0x240) as usize] = val;
                self.rebuild_vram_luts();
            }
            0x244..=0x246 => {
                self.vram_cnt[(off - 0x240) as usize] = val;
                self.rebuild_vram_luts();
            }
            0x247 => self.wram_cnt = val & 3,
            0x248 => {
                self.vram_cnt[7] = val;
                self.rebuild_vram_luts();
            }
            0x249 => {
                self.vram_cnt[8] = val;
                self.rebuild_vram_luts();
            }
            0x300 => self.postflg9 |= val & 1,
            _ => {
                let aligned = off & !1;
                let cur = self.io_read16_9(aligned);
                let next = if (off & 1) != 0 {
                    (cur & 0x00FF) | ((val as u16) << 8)
                } else {
                    (cur & 0xFF00) | val as u16
                };
                self.io_write16_9(aligned, next);
            }
        }
    }

    fn io_write16_9(&mut self, off: u32, val: u16) {
        match off {
            0x004 => self.dispstat9 = (self.dispstat9 & 0x0007) | (val & 0xFFB8),
            0x006 => {} // VCOUNT read-only on hardware
            0x000..=0x05F | 0x064..=0x06F => self.gpu_a.write16(off, val),
            0x060 => self.gpu3d.write32(0x060, val as u32),
            0x0B0..=0x0EF => {
                let base = off & !3;
                let cur = self.dma9.read32(base);
                let next = if (off & 2) != 0 {
                    (cur & 0x0000_FFFF) | ((val as u32) << 16)
                } else {
                    (cur & 0xFFFF_0000) | val as u32
                };
                if let Some(ch) = self.dma9.write32(base, next) {
                    self.run_dma9(ch);
                }
            }
            0x100..=0x10F => {
                let idx = ((off - 0x100) / 4) as usize;
                let reg = ((off - 0x100) / 2) as usize & 1;
                self.timers9.write16(idx, reg, val);
            }
            0x132 => self.keycnt = val,
            0x180 => {
                if self.ipc.write_sync(0, val) {
                    self.if7 |= 1 << 16;
                    self.halt7 = false;
                }
            }
            0x184 => {
                let (s_irq, o_irq) = self.ipc.write_fifo_cnt(0, val);
                self.if9 |= s_irq;
                self.if7 |= o_irq;
                if s_irq != 0 {
                    self.halt9 = false;
                }
            }
            0x1A0 => self.auxspicnt = val,
            0x1A2 => self.auxspidata = val as u8,
            0x1A8..=0x1AE => {
                let i = (off - 0x1A8) as usize;
                self.write_card_cmd_byte(i, val as u8);
                self.write_card_cmd_byte(i + 1, (val >> 8) as u8);
            }
            0x204 => {
                // Mirror Slot-1 (bit 11), Slot-2 (bit 7), and priority (bit 15) bits to ARM7 EXMEMSTAT!
                self.exmem_cnt = (self.exmem_cnt & !0x88FF) | (val & 0x88FF);
                self.exmem_stat = (self.exmem_stat & !0x88FF) | (val & 0x88FF);
            }
            0x208 => self.ime9 = val as u32 & 1,
            0x210 => self.ie9 = (self.ie9 & 0xFFFF_0000) | val as u32,
            0x212 => self.ie9 = (self.ie9 & 0x0000_FFFF) | ((val as u32) << 16),
            0x214 => self.if9 &= !(val as u32),
            0x216 => self.if9 &= !((val as u32) << 16),
            0x240 => {
                self.vram_cnt[0] = val as u8;
                self.vram_cnt[1] = (val >> 8) as u8;
                self.rebuild_vram_luts();
            }
            0x242 => {
                self.vram_cnt[2] = val as u8;
                self.vram_cnt[3] = (val >> 8) as u8;
                self.rebuild_vram_luts();
            }
            0x244 => {
                self.vram_cnt[4] = val as u8;
                self.vram_cnt[5] = (val >> 8) as u8;
                self.rebuild_vram_luts();
            }
            0x246 => {
                self.vram_cnt[6] = val as u8;
                self.wram_cnt = ((val >> 8) & 3) as u8;
                self.rebuild_vram_luts();
            }
            0x248 => {
                self.vram_cnt[7] = val as u8;
                self.vram_cnt[8] = (val >> 8) as u8;
                self.rebuild_vram_luts();
            }
            0x280..=0x2BF => {
                let base = off & !3;
                let cur = self.math.read32(base);
                let next = if (off & 2) != 0 {
                    (cur & 0x0000_FFFF) | ((val as u32) << 16)
                } else {
                    (cur & 0xFFFF_0000) | val as u32
                };
                self.math.write32(base, next);
            }
            0x300 => self.postflg9 |= val as u8 & 1,
            0x304 => self.powcnt1 = val & 0x820F,
            0x1000..=0x106F => self.gpu_b.write16(off - 0x1000, val),
            _ => {}
        }
    }

    fn io_write32_9(&mut self, off: u32, val: u32) {
        match off {
            0x0B0..=0x0EF => {
                if let Some(ch) = self.dma9.write32(off, val) {
                    self.run_dma9(ch);
                }
            }
            0x188 => {
                let irq = self.ipc.send_fifo(0, val);
                self.if7 |= irq;
                if irq != 0 {
                    self.halt7 = false;
                }
            }
            0x1A4 => self.write_romctrl(val, true),
            0x1A8 => self.write_card_cmd_word(0, val),
            0x1AC => self.write_card_cmd_word(4, val),
            0x10_0010 => self.write_gamecard_data(val, true),
            0x208 => self.ime9 = val & 1,
            0x210 => self.ie9 = val,
            0x214 => self.if9 &= !val,
            0x280..=0x2BF => self.math.write32(off, val),
            0x340..=0x603 => self.gpu3d.write32(off, val),
            _ => {
                self.io_write16_9(off, val as u16);
                self.io_write16_9(off + 2, (val >> 16) as u16);
            }
        }
    }

    // --- ARM7 IO ---
    fn io_read8_7(&mut self, off: u32) -> u8 {
        match off {
            0x138 => {
                self.bump_ram_gen();
                self.rtc.read()
            }
            0x1C2 => {
                self.bump_ram_gen();
                self.spi.data
            }
            0x240 => {
                let mut stat = 0u8;
                if Self::vram_matches(self.vram_cnt[2], 2) {
                    stat |= 1;
                }
                if Self::vram_matches(self.vram_cnt[3], 2) {
                    stat |= 2;
                }
                stat
            }
            0x241 => self.wram_cnt & 3,
            0x300 => self.postflg7,
            0x301 => 0,
            _ => {
                let w = self.io_read32_7(off & !3);
                (w >> ((off & 3) * 8)) as u8
            }
        }
    }

    fn io_read16_7(&mut self, off: u32) -> u16 {
        match off {
            0x004 => self.dispstat7,
            0x006 => self.vcount,
            0x130 => self.keyinput,
            0x132 => self.keycnt,
            0x136 => self.extkeyin,
            0x138 => {
                self.bump_ram_gen();
                self.rtc.read() as u16
            }
            0x180 => self.ipc.read_sync(1),
            0x184 => self.ipc.read_fifo_cnt(1),
            0x1C0 => {
                self.bump_ram_gen();
                self.spi.read_cnt()
            }
            0x1C2 => {
                self.bump_ram_gen();
                self.spi.data as u16
            }
            0x204 => self.exmem_stat,
            0x240 => (self.io_read8_7(0x240) as u16) | ((self.wram_cnt as u16) << 8),
            0x300 => self.postflg7 as u16,
            0x304 => self.powcnt2,
            0x308 => self.biosprot,
            0x80_0000..=0x80_FFFF => {
                self.bump_ram_gen();
                self.wifi.read16(off - 0x80_0000)
            }
            _ => {
                let w = self.io_read32_7(off & !3);
                (w >> ((off & 2) * 8)) as u16
            }
        }
    }

    fn io_read32_7(&mut self, off: u32) -> u32 {
        match off {
            0x004 => (self.dispstat7 as u32) | ((self.vcount as u32) << 16),
            0x0B0..=0x0DF => self.dma7.read32(off),
            0x100..=0x10F => {
                self.bump_ram_gen();
                let idx = ((off - 0x100) / 4) as usize;
                (self.timers7.read16(idx, 0) as u32) | ((self.timers7.read16(idx, 1) as u32) << 16)
            }
            0x130 => (self.keyinput as u32) | ((self.keycnt as u32) << 16),
            0x134 => (self.extkeyin as u32) << 16,
            0x138 => {
                self.bump_ram_gen();
                self.rtc.read() as u32
            }
            0x180 => self.ipc.read_sync(1) as u32,
            0x184 => self.ipc.read_fifo_cnt(1) as u32,
            0x1A0 => (self.auxspicnt as u32) | ((self.auxspidata as u32) << 16),
            0x1A4 => self.romctrl,
            0x1A8 => self.read_card_cmd_word(0),
            0x1AC => self.read_card_cmd_word(4),
            0x1C0 => {
                self.bump_ram_gen();
                (self.spi.read_cnt() as u32) | ((self.spi.data as u32) << 16)
            }
            0x204 => self.exmem_stat as u32,
            0x208 => self.ime7,
            0x210 => self.ie7,
            0x214 => self.if7,
            0x240 => (self.io_read8_7(0x240) as u32) | ((self.wram_cnt as u32) << 8),
            0x300 => self.postflg7 as u32,
            0x304 => self.powcnt2 as u32,
            0x308 => self.biosprot as u32,
            0x400..=0x51C => self.spu.read32(off - 0x400),
            0x80_0000..=0x80_FFFF => {
                self.bump_ram_gen();
                let lo = self.wifi.read16(off - 0x80_0000) as u32;
                let hi = self.wifi.read16(off - 0x80_0000 + 2) as u32;
                lo | (hi << 16)
            }
            0x10_0000 => {
                self.bump_ram_gen();
                let (word, other_irq) = self.ipc.recv_fifo(1);
                self.if9 |= other_irq;
                if other_irq != 0 {
                    self.halt9 = false;
                }
                word
            }
            0x10_0010 => {
                self.bump_ram_gen();
                self.read_gamecard_data(false)
            }
            _ => 0,
        }
    }

    fn io_write8_7(&mut self, off: u32, val: u8) {
        match off {
            0x138 => self.rtc.write(val),
            0x1A8..=0x1AF => self.write_card_cmd_byte((off - 0x1A8) as usize, val),
            0x1C2 => {
                if self.spi.write_data(val) {
                    self.if7 |= 1 << 23;
                    self.halt7 = false;
                }
            }
            0x300 => self.postflg7 |= val & 1,
            0x301 => {
                let mode = val & 0xC0;
                if mode == 0x80 {
                    self.halt7 = true;
                } else if mode == 0x40 {
                    self.enter_gba_mode = true;
                }
            }
            0x400..=0x51F => {
                let main_ram = &self.main_ram;
                let shared_wram = &self.shared_wram;
                let arm7_wram = &self.arm7_wram;
                let vram = &self.vram;
                let vram_cnt = self.vram_cnt;
                let wram_cnt = self.wram_cnt;
                self.spu.write8(off - 0x400, val, &|addr| {
                    spu_read8_raw(main_ram, shared_wram, arm7_wram, vram, &vram_cnt, wram_cnt, addr)
                });
            }
            _ => {
                let aligned = off & !1;
                let cur = self.io_read16_7(aligned);
                let next = if (off & 1) != 0 {
                    (cur & 0x00FF) | ((val as u16) << 8)
                } else {
                    (cur & 0xFF00) | val as u16
                };
                self.io_write16_7(aligned, next);
            }
        }
    }

    fn io_write16_7(&mut self, off: u32, val: u16) {
        match off {
            0x004 => self.dispstat7 = (self.dispstat7 & 0x0007) | (val & 0xFFB8),
            0x0B0..=0x0DF => {
                let base = off & !3;
                let cur = self.dma7.read32(base);
                let next = if (off & 2) != 0 {
                    (cur & 0x0000_FFFF) | ((val as u32) << 16)
                } else {
                    (cur & 0xFFFF_0000) | val as u32
                };
                if let Some(ch) = self.dma7.write32(base, next) {
                    self.run_dma7(ch);
                }
            }
            0x100..=0x10F => {
                let idx = ((off - 0x100) / 4) as usize;
                let reg = ((off - 0x100) / 2) as usize & 1;
                self.timers7.write16(idx, reg, val);
            }
            0x132 => self.keycnt = val,
            0x138 => self.rtc.write(val as u8),
            0x180 => {
                if self.ipc.write_sync(1, val) {
                    self.if9 |= 1 << 16;
                    self.halt9 = false;
                }
            }
            0x184 => {
                let (s_irq, o_irq) = self.ipc.write_fifo_cnt(1, val);
                self.if7 |= s_irq;
                self.if9 |= o_irq;
                if s_irq != 0 {
                    self.halt7 = false;
                }
            }
            0x1A0 => self.auxspicnt = val,
            0x1A2 => self.auxspidata = val as u8,
            0x1A8..=0x1AE => {
                let i = (off - 0x1A8) as usize;
                self.write_card_cmd_byte(i, val as u8);
                self.write_card_cmd_byte(i + 1, (val >> 8) as u8);
            }
            0x1C0 => self.spi.write_cnt(val),
            0x1C2 => {
                if self.spi.write_data(val as u8) {
                    self.if7 |= 1 << 23;
                    self.halt7 = false;
                }
            }
            0x204 => {
                self.exmem_stat = (self.exmem_stat & !0x007F) | (val & 0x007F);
            }
            0x208 => self.ime7 = val as u32 & 1,
            0x210 => self.ie7 = (self.ie7 & 0xFFFF_0000) | val as u32,
            0x212 => self.ie7 = (self.ie7 & 0x0000_FFFF) | ((val as u32) << 16),
            0x214 => self.if7 &= !(val as u32),
            0x216 => self.if7 &= !((val as u32) << 16),
            0x300 => {
                self.postflg7 |= val as u8 & 1;
                let mode = (val >> 8) & 0xC0;
                if mode == 0x80 {
                    self.halt7 = true;
                } else if mode == 0x40 {
                    self.enter_gba_mode = true;
                }
            }
            0x304 => self.powcnt2 = val & 0x0003,
            0x308 => self.biosprot = val,
            0x400..=0x51E => {
                let main_ram = &self.main_ram;
                let shared_wram = &self.shared_wram;
                let arm7_wram = &self.arm7_wram;
                let vram = &self.vram;
                let vram_cnt = self.vram_cnt;
                let wram_cnt = self.wram_cnt;
                self.spu.write16(off - 0x400, val, &|addr| {
                    spu_read8_raw(main_ram, shared_wram, arm7_wram, vram, &vram_cnt, wram_cnt, addr)
                });
            }
            0x80_0000..=0x80_FFFE => {
                if self.wifi.write16(off - 0x80_0000, val) {
                    self.if7 |= 1 << 24;
                    self.halt7 = false;
                }
            }
            _ => {}
        }
    }

    fn io_write32_7(&mut self, off: u32, val: u32) {
        match off {
            0x0B0..=0x0DF => {
                if let Some(ch) = self.dma7.write32(off, val) {
                    self.run_dma7(ch);
                }
            }
            0x188 => {
                let irq = self.ipc.send_fifo(1, val);
                self.if9 |= irq;
                if irq != 0 {
                    self.halt9 = false;
                }
            }
            0x1A4 => self.write_romctrl(val, false),
            0x1A8 => self.write_card_cmd_word(0, val),
            0x1AC => self.write_card_cmd_word(4, val),
            0x10_0010 => self.write_gamecard_data(val, false),
            0x208 => self.ime7 = val & 1,
            0x210 => self.ie7 = val,
            0x214 => self.if7 &= !val,
            0x400..=0x51C => {
                let main_ram = &self.main_ram;
                let shared_wram = &self.shared_wram;
                let arm7_wram = &self.arm7_wram;
                let vram = &self.vram;
                let vram_cnt = self.vram_cnt;
                let wram_cnt = self.wram_cnt;
                self.spu.write32(off - 0x400, val, &|addr| {
                    spu_read8_raw(main_ram, shared_wram, arm7_wram, vram, &vram_cnt, wram_cnt, addr)
                });
            }
            _ => {
                self.io_write16_7(off, val as u16);
                self.io_write16_7(off + 2, (val >> 16) as u16);
            }
        }
    }

    fn read_card_cmd_word(&self, start: usize) -> u32 {
        if let Some(card) = &self.slot1 {
            u32::from_le_bytes([
                card.cmd[start],
                card.cmd[start + 1],
                card.cmd[start + 2],
                card.cmd[start + 3],
            ])
        } else {
            0
        }
    }

    fn write_card_cmd_byte(&mut self, idx: usize, val: u8) {
        if let Some(card) = &mut self.slot1 {
            if idx < 8 {
                card.cmd[idx] = val;
            }
        }
    }

    fn write_card_cmd_word(&mut self, start: usize, val: u32) {
        if let Some(card) = &mut self.slot1 {
            let b = val.to_le_bytes();
            card.cmd[start..start + 4].copy_from_slice(&b);
        }
    }

    fn write_romctrl(&mut self, val: u32, is_arm9: bool) {
        if (val & (1 << 31)) == 0 {
            self.romctrl = val & !(1 << 23);
            self.rom_words_left = 0;
            return;
        }
        let block_size = (val >> 24) & 7;
        let words = match block_size {
            0 => 0,
            7 => 1,
            // GBATEK ROMCTRL bits 24-26: 1=0x200, 2=0x400, ..., 6=0x4000 bytes.
            n => (0x100u32 << n) / 4,
        };
        if let Some(card) = &mut self.slot1 {
            card.start_command();
        }
        if words == 0 {
            self.romctrl = val & !((1 << 31) | (1 << 23));
            self.rom_words_left = 0;
            if (self.auxspicnt & (1 << 14)) != 0 {
                if is_arm9 {
                    self.if9 |= 1 << 19;
                    self.halt9 = false;
                } else {
                    self.if7 |= 1 << 19;
                    self.halt7 = false;
                }
            }
        } else {
            self.rom_words_left = words;
            self.romctrl = val | (1 << 23) | (1 << 31);
            // Trigger any DMA channel armed for DS Slot-1 Game Card transfers.
            // Retail DS firmware arms DMA with repeat=1 and len=1 word per DRQ, so loop
            // until the entire ROMCTRL block finishes or the DMA channel disables itself.
            if is_arm9 {
                let dma = self.dma9.trigger_mode(5);
                for ch in 0..4 {
                    if dma[ch] {
                        while self.rom_words_left > 0 && (self.dma9.ch[ch].cnt & (1 << 31)) != 0 {
                            self.run_dma9(ch);
                        }
                    }
                }
            } else {
                let dma = self.dma7.trigger_mode(2);
                for ch in 0..4 {
                    if dma[ch] {
                        while self.rom_words_left > 0 && (self.dma7.ch[ch].cnt & (1 << 31)) != 0 {
                            self.run_dma7(ch);
                        }
                    }
                }
            }
        }
    }

    fn read_gamecard_data(&mut self, is_arm9: bool) -> u32 {
        let word = self
            .slot1
            .as_mut()
            .map(|card| card.read_word())
            .unwrap_or(0xFFFF_FFFF);
        if self.rom_words_left > 0 {
            self.rom_words_left -= 1;
            if self.rom_words_left == 0 {
                self.romctrl &= !((1 << 23) | (1 << 31));
                if (self.auxspicnt & (1 << 14)) != 0 {
                    if is_arm9 {
                        self.if9 |= 1 << 19;
                        self.halt9 = false;
                    } else {
                        self.if7 |= 1 << 19;
                        self.halt7 = false;
                    }
                }
            }
        }
        word
    }

    fn write_gamecard_data(&mut self, _word: u32, is_arm9: bool) {
        if self.rom_words_left > 0 {
            self.rom_words_left -= 1;
            if self.rom_words_left == 0 {
                self.romctrl &= !((1 << 23) | (1 << 31));
                if (self.auxspicnt & (1 << 14)) != 0 {
                    if is_arm9 {
                        self.if9 |= 1 << 19;
                        self.halt9 = false;
                    } else {
                        self.if7 |= 1 << 19;
                        self.halt7 = false;
                    }
                }
            }
        }
    }

    // --- DMA Execution ---
    pub fn run_dma9(&mut self, ch: usize) {
        let cnt = self.dma9.ch[ch].cnt;
        if (cnt & (1 << 31)) == 0 {
            return;
        }
        let is32 = (cnt & (1 << 26)) != 0;
        let step: i32 = if is32 { 4 } else { 2 };
        let dst_mode = (cnt >> 21) & 3;
        let src_mode = (cnt >> 23) & 3;
        let repeat = (cnt & (1 << 25)) != 0;
        let irq = (cnt & (1 << 30)) != 0;
        let start_mode = (cnt >> 27) & 7;

        let mut sad = self.dma9.ch[ch].cur_sad;
        let mut dad = self.dma9.ch[ch].cur_dad;
        let len = self.dma9.ch[ch].cur_len;

        let src_delta: i32 = match src_mode {
            0 => step,
            1 => -step,
            _ => 0,
        };
        let dst_delta: i32 = match dst_mode {
            0 | 3 => step,
            1 => -step,
            _ => 0,
        };

        if is32 {
            sad &= !3;
            dad &= !3;
            for _ in 0..len {
                let v = self.read32_9(sad);
                self.write32_9(dad, v);
                sad = sad.wrapping_add(src_delta as u32);
                dad = dad.wrapping_add(dst_delta as u32);
            }
        } else {
            sad &= !1;
            dad &= !1;
            for _ in 0..len {
                let v = self.read16_9(sad);
                self.write16_9(dad, v);
                sad = sad.wrapping_add(src_delta as u32);
                dad = dad.wrapping_add(dst_delta as u32);
            }
        }

        self.dma9.ch[ch].cur_sad = sad;
        self.dma9.ch[ch].cur_dad = if dst_mode == 3 {
            self.dma9.ch[ch].dad
        } else {
            dad
        };
        self.dma9.ch[ch].pending = false;

        if repeat && start_mode != 0 {
            let l = cnt & 0x1F_FFFF;
            self.dma9.ch[ch].cur_len = if l == 0 { 0x20_0000 } else { l };
        } else {
            self.dma9.ch[ch].cnt &= !(1 << 31);
        }

        if irq {
            self.if9 |= 1 << (8 + ch);
            self.halt9 = false;
        }
    }

    pub fn run_dma7(&mut self, ch: usize) {
        let cnt = self.dma7.ch[ch].cnt;
        if (cnt & (1 << 31)) == 0 {
            return;
        }
        let is32 = (cnt & (1 << 26)) != 0;
        let step: i32 = if is32 { 4 } else { 2 };
        let dst_mode = (cnt >> 21) & 3;
        let src_mode = (cnt >> 23) & 3;
        let repeat = (cnt & (1 << 25)) != 0;
        let irq = (cnt & (1 << 30)) != 0;
        let start_mode = (cnt >> 28) & 3;

        let mut sad = self.dma7.ch[ch].cur_sad;
        let mut dad = self.dma7.ch[ch].cur_dad;
        let len = self.dma7.ch[ch].cur_len;

        let src_delta: i32 = match src_mode {
            0 => step,
            1 => -step,
            _ => 0,
        };
        let dst_delta: i32 = match dst_mode {
            0 | 3 => step,
            1 => -step,
            _ => 0,
        };

        if is32 {
            sad &= !3;
            dad &= !3;
            for _ in 0..len {
                let v = self.read32_7(sad);
                self.write32_7(dad, v);
                sad = sad.wrapping_add(src_delta as u32);
                dad = dad.wrapping_add(dst_delta as u32);
            }
        } else {
            sad &= !1;
            dad &= !1;
            for _ in 0..len {
                let v = self.read16_7(sad);
                self.write16_7(dad, v);
                sad = sad.wrapping_add(src_delta as u32);
                dad = dad.wrapping_add(dst_delta as u32);
            }
        }

        self.dma7.ch[ch].cur_sad = sad;
        self.dma7.ch[ch].cur_dad = if dst_mode == 3 {
            self.dma7.ch[ch].dad
        } else {
            dad
        };
        self.dma7.ch[ch].pending = false;

        if repeat && start_mode != 0 {
            let l = cnt & 0xFFFF;
            self.dma7.ch[ch].cur_len = if l == 0 {
                if ch == 3 {
                    0x1_0000
                } else {
                    0x4000
                }
            } else {
                l
            };
        } else {
            self.dma7.ch[ch].cnt &= !(1 << 31);
        }

        if irq {
            self.if7 |= 1 << (8 + ch);
            self.halt7 = false;
        }
    }

    #[inline(always)]
    fn read_gba_slot8(&self, addr: u32) -> u8 {
        self.slot2.read8(addr)
    }

    #[inline(always)]
    fn read_gba_slot16(&self, addr: u32) -> u16 {
        self.slot2.read16(addr)
    }

    #[inline(always)]
    pub fn tick_spu(&mut self, arm7_cycles: u32) {
        if !self.spu.will_produce_sample(arm7_cycles) {
            self.spu.tick(arm7_cycles, &|_| 0, &mut |_, _| {});
            return;
        }
        let main_ram = &mut self.main_ram;
        let shared_wram = &self.shared_wram;
        let arm7_wram = &self.arm7_wram;
        let vram = &self.vram;
        let vram_cnt = self.vram_cnt;
        let wram_cnt = self.wram_cnt;
        let mut cap_writes = [(0u32, 0u8); 16];
        let mut cap_len = 0usize;
        self.spu.tick(
            arm7_cycles,
            &|addr| {
                spu_read8_raw(main_ram, shared_wram, arm7_wram, vram, &vram_cnt, wram_cnt, addr)
            },
            &mut |addr, val| {
                if (addr >> 24) == 0x02 && cap_len < cap_writes.len() {
                    cap_writes[cap_len] = (addr, val);
                    cap_len += 1;
                }
            },
        );
        if cap_len > 0 {
            for &(addr, val) in &cap_writes[..cap_len] {
                main_ram[(addr as usize) & (MAIN_RAM_SIZE - 1)] = val;
            }
            self.bump_ram_gen();
        }
    }

    pub fn render_scanline(&mut self, y: usize) {
        let vram = &self.vram;
        let vram_cnt = self.vram_cnt;
        let pal = &self.pal;
        let oam = &self.oam;

        let vram_abg_lut = &self.vram_abg_lut;
        let vram_bbg_lut = &self.vram_bbg_lut;
        let vram_aobj_lut = &self.vram_aobj_lut;
        let vram_bobj_lut = &self.vram_bobj_lut;
        let matches = |cnt: u8, mst: u8| (cnt & 0x80) != 0 && (cnt & 0x07) == mst;

        let read_vram_region = |region: u8, addr: u32| -> u16 {
            let (entry, page_off) = match region {
                0 => {
                    let off = (addr & 0x7_FFFE) as usize;
                    (vram_abg_lut[off >> 14], off & 0x3FFF)
                }
                1 => {
                    let off = (addr & 0x1_FFFE) as usize;
                    (vram_bbg_lut[off >> 14], off & 0x3FFF)
                }
                2 => {
                    let off = (addr & 0x3_FFFE) as usize;
                    (vram_aobj_lut[off >> 14], off & 0x3FFF)
                }
                3 => {
                    let off = (addr & 0x1_FFFE) as usize;
                    (vram_bobj_lut[off >> 14], off & 0x3FFF)
                }
                _ => (-1, 0),
            };
            if entry >= 0 {
                let idx = entry as usize + page_off;
                return u16::from_le_bytes([vram[idx], vram[idx + 1]]);
            } else if entry == -1 {
                return 0;
            }
            let mut lo = 0u8;
            let mut hi = 0u8;
            let rd_pair = |off_base: usize, idx: usize, lo: &mut u8, hi: &mut u8| {
                *lo |= vram[off_base + idx];
                *hi |= vram[off_base + idx + 1];
            };
            match region {
                0 => {
                    let off = (addr & 0x7_FFFF) as usize;
                    for b in 0..4 {
                        let c = vram_cnt[b];
                        if matches(c, 1) {
                            let slot = ((c >> 3) & 3) as usize;
                            if off >= slot * 0x2_0000 && off < (slot + 1) * 0x2_0000 {
                                rd_pair(VRAM_OFFSETS[b], off & 0x1_FFFE, &mut lo, &mut hi);
                            }
                        }
                    }
                    if matches(vram_cnt[4], 1) && off < 0x1_0000 {
                        rd_pair(VRAM_OFFSETS[4], off & !1, &mut lo, &mut hi);
                    }
                    for b in 5..7 {
                        let c = vram_cnt[b];
                        if matches(c, 1) {
                            let ofs = ((c >> 3) & 3) as usize;
                            let base = (ofs & 1) * 0x4000 + (ofs >> 1) * 0x1_0000;
                            let masked = off & 0x1_FFFE;
                            if masked >= base && masked < base + 0x4000 {
                                rd_pair(VRAM_OFFSETS[b], masked - base, &mut lo, &mut hi);
                            }
                        }
                    }
                }
                1 => {
                    let off = (addr & 0x1_FFFE) as usize;
                    if matches(vram_cnt[2], 4) {
                        rd_pair(VRAM_OFFSETS[2], off, &mut lo, &mut hi);
                    }
                    if matches(vram_cnt[7], 1) {
                        rd_pair(VRAM_OFFSETS[7], off & 0x7FFE, &mut lo, &mut hi);
                    }
                    if matches(vram_cnt[8], 1) {
                        let m = off & 0xFFFE;
                        if m >= 0x8000 {
                            rd_pair(VRAM_OFFSETS[8], m - 0x8000, &mut lo, &mut hi);
                        }
                    }
                }
                2 => {
                    let off = (addr & 0x3_FFFE) as usize;
                    for b in 0..2 {
                        let c = vram_cnt[b];
                        if matches(c, 2) {
                            let slot = ((c >> 3) & 1) as usize;
                            if off >= slot * 0x2_0000 && off < (slot + 1) * 0x2_0000 {
                                rd_pair(VRAM_OFFSETS[b], off & 0x1_FFFE, &mut lo, &mut hi);
                            }
                        }
                    }
                    if matches(vram_cnt[4], 2) && off < 0x1_0000 {
                        rd_pair(VRAM_OFFSETS[4], off, &mut lo, &mut hi);
                    }
                    for b in 5..7 {
                        let c = vram_cnt[b];
                        if matches(c, 2) {
                            let ofs = ((c >> 3) & 3) as usize;
                            let base = (ofs & 1) * 0x4000 + (ofs >> 1) * 0x1_0000;
                            let masked = off & 0x1_FFFE;
                            if masked >= base && masked < base + 0x4000 {
                                rd_pair(VRAM_OFFSETS[b], masked - base, &mut lo, &mut hi);
                            }
                        }
                    }
                }
                3 => {
                    let off = (addr & 0x1_FFFE) as usize;
                    if matches(vram_cnt[3], 4) {
                        rd_pair(VRAM_OFFSETS[3], off, &mut lo, &mut hi);
                    }
                    if matches(vram_cnt[8], 2) {
                        rd_pair(VRAM_OFFSETS[8], off & 0x3FFE, &mut lo, &mut hi);
                    }
                }
                _ => {}
            }
            (lo as u16) | ((hi as u16) << 8)
        };

        let rd_lcdc_bank = |bank: usize, off: u32| -> u16 {
            if bank < 4 && matches(vram_cnt[bank], 0) {
                let idx = VRAM_OFFSETS[bank] + ((off as usize) & (VRAM_SIZES[bank] - 2));
                u16::from_le_bytes([vram[idx], vram[idx + 1]])
            } else {
                0
            }
        };

        let rd_extpal_bg_a = |slot: usize, pal_num: usize, idx: usize| -> u16 {
            let off = slot * 0x2000 + pal_num * 512 + idx * 2;
            let mut v = 0u16;
            if matches(vram_cnt[4], 4) && off + 1 < 0x8000 {
                let b = VRAM_OFFSETS[4] + off;
                v |= u16::from_le_bytes([vram[b], vram[b + 1]]);
            }
            for bank in 5..7 {
                let c = vram_cnt[bank];
                if matches(c, 4) {
                    let s = ((c >> 3) & 1) as usize * 2;
                    if slot >= s && slot < s + 2 {
                        let b = VRAM_OFFSETS[bank] + (off & 0x3FFF);
                        v |= u16::from_le_bytes([vram[b], vram[b + 1]]);
                    }
                }
            }
            v
        };

        let rd_extpal_obj_a = |pal_num: usize, idx: usize| -> u16 {
            let off = pal_num * 512 + idx * 2;
            let mut v = 0u16;
            for bank in 5..7 {
                if matches(vram_cnt[bank], 5) && off + 1 < 0x2000 {
                    let b = VRAM_OFFSETS[bank] + off;
                    v |= u16::from_le_bytes([vram[b], vram[b + 1]]);
                }
            }
            v
        };

        let rd_extpal_bg_b = |slot: usize, pal_num: usize, idx: usize| -> u16 {
            let off = slot * 0x2000 + pal_num * 512 + idx * 2;
            if matches(vram_cnt[7], 2) && off + 1 < 0x8000 {
                let b = VRAM_OFFSETS[7] + off;
                u16::from_le_bytes([vram[b], vram[b + 1]])
            } else {
                0
            }
        };

        let rd_extpal_obj_b = |pal_num: usize, idx: usize| -> u16 {
            let off = pal_num * 512 + idx * 2;
            if matches(vram_cnt[8], 3) && off + 1 < 0x2000 {
                let b = VRAM_OFFSETS[8] + off;
                u16::from_le_bytes([vram[b], vram[b + 1]])
            } else {
                0
            }
        };

        self.gpu_a.render_scanline(
            y,
            pal,
            oam,
            &|a| read_vram_region(0, a),
            &|a| read_vram_region(2, a),
            &rd_extpal_bg_a,
            &rd_extpal_obj_a,
            &rd_lcdc_bank,
        );

        self.gpu_b.render_scanline(
            y,
            pal,
            oam,
            &|a| read_vram_region(1, a),
            &|a| read_vram_region(3, a),
            &rd_extpal_bg_b,
            &rd_extpal_obj_b,
            &rd_lcdc_bank,
        );
    }
}

#[inline(always)]
fn spu_read8_raw(
    main_ram: &[u8],
    shared_wram: &[u8],
    arm7_wram: &[u8],
    vram: &[u8],
    vram_cnt: &[u8; 9],
    wram_cnt: u8,
    addr: u32,
) -> u8 {
    match addr >> 24 {
        0x02 => main_ram[(addr as usize) & (MAIN_RAM_SIZE - 1)],
        0x03 => {
            if (addr & 0x0080_0000) != 0 {
                arm7_wram[(addr as usize) & (ARM7_WRAM_SIZE - 1)]
            } else {
                let off = addr as usize;
                match wram_cnt & 3 {
                    0 => arm7_wram[off & 0xFFFF],
                    1 => shared_wram[off & 0x3FFF],
                    2 => shared_wram[0x4000 + (off & 0x3FFF)],
                    _ => shared_wram[off & 0x7FFF],
                }
            }
        }
        0x06 => {
            let off = (addr & 0x3_FFFF) as usize;
            let mut val = 0u8;
            for b in 2..4 {
                let c = vram_cnt[b];
                if (c & 0x80) != 0 && (c & 7) == 2 {
                    let slot = ((c >> 3) & 1) as usize;
                    if off >= slot * 0x2_0000 && off < (slot + 1) * 0x2_0000 {
                        val |= vram[VRAM_OFFSETS[b] + (off & 0x1_FFFF)];
                    }
                }
            }
            val
        }
        _ => 0,
    }
}
