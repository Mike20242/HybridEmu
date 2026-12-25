#[derive(Clone, Debug)]
pub struct Cp15 {
    pub control: u32,
    pub dtcm_reg: u32,
    pub itcm_reg: u32,
    pub dtcm_base: u32,
    pub dtcm_size: u32,
    pub itcm_size: u32,
    pub dtcm_enable: bool,
    pub dtcm_load_mode: bool,
    pub itcm_enable: bool,
    pub itcm_load_mode: bool,
    pub vec_base: u32,
    pub dc_cfg: u32,
    pub ic_cfg: u32,
    pub wb_ctrl: u32,
    pub pu_data_perm: u32,
    pub pu_code_perm: u32,
    pub pu_regions: [u32; 8],
    pub trace_id: u32,
}

impl Default for Cp15 {
    fn default() -> Self {
        let mut cp = Self {
            control: 0x0000_0078,
            dtcm_reg: 0x0000_0000,
            itcm_reg: 0x0000_0000,
            dtcm_base: 0,
            dtcm_size: 0x4000,
            itcm_size: 0x8000,
            dtcm_enable: false,
            dtcm_load_mode: false,
            itcm_enable: false,
            itcm_load_mode: false,
            vec_base: 0x0000_0000,
            dc_cfg: 0,
            ic_cfg: 0,
            wb_ctrl: 0,
            pu_data_perm: 0,
            pu_code_perm: 0,
            pu_regions: [0; 8],
            trace_id: 0,
        };
        cp.update_control(0x0000_2078); // High exception vectors enabled at reset on NDS
        cp
    }
}

impl Cp15 {
    pub fn update_control(&mut self, val: u32) {
        self.control = (val & 0x000F_F085) | 0x0000_0078;
        self.vec_base = if (self.control & (1 << 13)) != 0 {
            0xFFFF_0000
        } else {
            0x0000_0000
        };
        self.dtcm_enable = (self.control & (1 << 16)) != 0;
        self.dtcm_load_mode = (self.control & (1 << 17)) != 0;
        self.itcm_enable = (self.control & (1 << 18)) != 0;
        self.itcm_load_mode = (self.control & (1 << 19)) != 0;
    }

    pub fn update_dtcm(&mut self, val: u32) {
        self.dtcm_reg = val;
        self.dtcm_base = val & 0xFFFF_F000;
        let shift = (val >> 1) & 0x1F;
        self.dtcm_size = 512u32.wrapping_shl(shift.min(23));
        if self.dtcm_size < 0x1000 {
            self.dtcm_size = 0x1000;
        }
    }

    pub fn update_itcm(&mut self, val: u32) {
        self.itcm_reg = val;
        let shift = (val >> 1) & 0x1F;
        self.itcm_size = 512u32.wrapping_shl(shift.min(23));
        if self.itcm_size < 0x1000 {
            self.itcm_size = 0x1000;
        }
    }

    pub fn read(&self, cn: u32, cm: u32, cp: u32) -> u32 {
        match (cn, cm, cp) {
            (0, 0, 0) => 0x4105_9461, // ARM946E-S main ID
            (0, 0, 1) => 0x0F0D_2112, // Cache type
            (0, 0, 2) => 0x0014_0180, // TCM size
            (1, 0, 0) => self.control,
            (2, 0, 0) => self.dc_cfg,
            (2, 0, 1) => self.ic_cfg,
            (3, 0, 0) => self.wb_ctrl,
            (5, 0, 0) => self.pu_data_perm,
            (5, 0, 1) => self.pu_code_perm,
            (5, 0, 2) => self.pu_data_perm,
            (5, 0, 3) => self.pu_code_perm,
            (6, 0..=7, 0) => self.pu_regions[cm as usize],
            (9, 1, 0) => self.dtcm_reg,
            (9, 1, 1) => self.itcm_reg,
            (13, 0..=1, 1) => self.trace_id,
            _ => 0,
        }
    }

    /// Returns `true` if the instruction is Wait-for-Interrupt (halt).
    pub fn write(&mut self, cn: u32, cm: u32, cp: u32, val: u32) -> bool {
        match (cn, cm, cp) {
            (1, 0, 0) => self.update_control(val),
            (2, 0, 0) => self.dc_cfg = val,
            (2, 0, 1) => self.ic_cfg = val,
            (3, 0, 0) => self.wb_ctrl = val,
            (5, 0, 0) => {
                // Legacy 2-bit-per-region encoding
                let mut expanded = 0u32;
                for i in 0..8 {
                    expanded |= ((val >> (i * 2)) & 3) << (i * 4);
                }
                self.pu_data_perm = expanded;
            }
            (5, 0, 1) => {
                let mut expanded = 0u32;
                for i in 0..8 {
                    expanded |= ((val >> (i * 2)) & 3) << (i * 4);
                }
                self.pu_code_perm = expanded;
            }
            (5, 0, 2) => self.pu_data_perm = val,
            (5, 0, 3) => self.pu_code_perm = val,
            (6, 0..=7, 0..=1) => self.pu_regions[cm as usize] = val,
            (7, 0, 4) | (7, 8, 2) => return true, // Wait for Interrupt (halt)
            (9, 1, 0) => self.update_dtcm(val),
            (9, 1, 1) => self.update_itcm(val),
            (13, 0..=1, 1) => self.trace_id = val,
            _ => {}
        }
        false
    }
}
