#[derive(Clone, Debug, Default)]
pub struct MathUnit {
    pub div_cnt: u16,
    pub div_numer: i64,
    pub div_denom: i64,
    pub div_result: i64,
    pub div_rem: i64,
    pub sqrt_cnt: u16,
    pub sqrt_param: u64,
    pub sqrt_result: u32,
}

impl MathUnit {
    pub fn calc_div(&mut self) {
        let mode = self.div_cnt & 3;
        let div_by_zero;
        match mode {
            0 => {
                // 32 / 32
                let n = self.div_numer as i32;
                let d = self.div_denom as i32;
                div_by_zero = d == 0;
                if d == 0 {
                    self.div_result = if n >= 0 {
                        0xFFFF_FFFF_FFFF_FFFFu64 as i64
                    } else {
                        1
                    };
                    self.div_rem = n as i64;
                } else if n == i32::MIN && d == -1 {
                    self.div_result = (i32::MIN as u32) as i64;
                    self.div_rem = 0;
                } else {
                    self.div_result = (n / d) as i64;
                    self.div_rem = (n % d) as i64;
                }
            }
            1 | 3 => {
                // 64 / 32
                let n = self.div_numer;
                let d = (self.div_denom as i32) as i64;
                div_by_zero = d == 0;
                if d == 0 {
                    self.div_result = if n >= 0 { -1 } else { 1 };
                    self.div_rem = n;
                } else if n == i64::MIN && d == -1 {
                    self.div_result = i64::MIN;
                    self.div_rem = 0;
                } else {
                    self.div_result = n / d;
                    self.div_rem = n % d;
                }
            }
            _ => {
                // 64 / 64
                let n = self.div_numer;
                let d = self.div_denom;
                div_by_zero = d == 0;
                if d == 0 {
                    self.div_result = if n >= 0 { -1 } else { 1 };
                    self.div_rem = n;
                } else if n == i64::MIN && d == -1 {
                    self.div_result = i64::MIN;
                    self.div_rem = 0;
                } else {
                    self.div_result = n / d;
                    self.div_rem = n % d;
                }
            }
        }
        if div_by_zero {
            self.div_cnt |= 1 << 14;
        } else {
            self.div_cnt &= !(1 << 14);
        }
        self.div_cnt &= !(1 << 15);
    }

    pub fn calc_sqrt(&mut self) {
        let val = if (self.sqrt_cnt & 1) != 0 {
            self.sqrt_param
        } else {
            self.sqrt_param as u32 as u64
        };
        // Integer sqrt exact floor(sqrt(val))
        let mut res = 0u64;
        let mut rem = 0u64;
        for i in (0..32).rev() {
            rem = (rem << 2) | ((val >> (i * 2)) & 3);
            res <<= 1;
            let cand = (res << 1) | 1;
            if rem >= cand {
                rem -= cand;
                res |= 1;
            }
        }
        self.sqrt_result = res as u32;
        self.sqrt_cnt &= !(1 << 15);
    }

    pub fn read32(&self, offset: u32) -> u32 {
        match offset {
            0x280 => self.div_cnt as u32,
            0x290 => self.div_numer as u32,
            0x294 => (self.div_numer as u64 >> 32) as u32,
            0x298 => self.div_denom as u32,
            0x29C => (self.div_denom as u64 >> 32) as u32,
            0x2A0 => self.div_result as u32,
            0x2A4 => (self.div_result as u64 >> 32) as u32,
            0x2A8 => self.div_rem as u32,
            0x2AC => (self.div_rem as u64 >> 32) as u32,
            0x2B0 => self.sqrt_cnt as u32,
            0x2B4 => self.sqrt_result,
            0x2B8 => self.sqrt_param as u32,
            0x2BC => (self.sqrt_param >> 32) as u32,
            _ => 0,
        }
    }

    pub fn write32(&mut self, offset: u32, val: u32) {
        match offset {
            0x280 => {
                self.div_cnt = (self.div_cnt & 0xC000) | (val as u16 & 3);
                self.calc_div();
            }
            0x290 => {
                let hi = (self.div_numer as u64) & 0xFFFF_FFFF_0000_0000;
                self.div_numer = (hi | val as u64) as i64;
                self.calc_div();
            }
            0x294 => {
                let lo = (self.div_numer as u64) & 0x0000_0000_FFFF_FFFF;
                self.div_numer = (lo | ((val as u64) << 32)) as i64;
                self.calc_div();
            }
            0x298 => {
                let hi = (self.div_denom as u64) & 0xFFFF_FFFF_0000_0000;
                self.div_denom = (hi | val as u64) as i64;
                self.calc_div();
            }
            0x29C => {
                let lo = (self.div_denom as u64) & 0x0000_0000_FFFF_FFFF;
                self.div_denom = (lo | ((val as u64) << 32)) as i64;
                self.calc_div();
            }
            0x2B0 => {
                self.sqrt_cnt = (self.sqrt_cnt & 0x8000) | (val as u16 & 1);
                self.calc_sqrt();
            }
            0x2B8 => {
                self.sqrt_param = (self.sqrt_param & 0xFFFF_FFFF_0000_0000) | val as u64;
                self.calc_sqrt();
            }
            0x2BC => {
                self.sqrt_param = (self.sqrt_param & 0x0000_0000_FFFF_FFFF) | ((val as u64) << 32);
                self.calc_sqrt();
            }
            _ => {}
        }
    }
}
