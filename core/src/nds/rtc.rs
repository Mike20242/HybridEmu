use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug)]
pub struct Rtc {
    io: u8,
    prev_io: u8,
    cmd: u8,
    cmd_bits: u8,
    active_cmd: u8,
    is_read: bool,
    bit_pos: u8,
    buf: [u8; 7],
    buf_len: u8,
    status1: u8,
    status2: u8,
    /// Offset in seconds added to UTC unix time to yield local device time.
    pub utc_offset_secs: i64,
    /// Optional explicit wall-clock snapshot from Android (epoch seconds in local time).
    pub custom_local_epoch: Option<(i64, std::time::Instant)>,
}

impl Default for Rtc {
    fn default() -> Self {
        Self {
            io: 0,
            prev_io: 0,
            cmd: 0,
            cmd_bits: 0,
            active_cmd: 0,
            is_read: false,
            bit_pos: 0,
            buf: [0; 7],
            buf_len: 0,
            status1: 0x02, // 24-hour mode
            status2: 0x00,
            utc_offset_secs: detect_local_utc_offset_secs(),
            custom_local_epoch: None,
        }
    }
}

#[cfg(unix)]
fn detect_local_utc_offset_secs() -> i64 {
    #[repr(C)]
    struct Tm {
        tm_sec: i32,
        tm_min: i32,
        tm_hour: i32,
        tm_mday: i32,
        tm_mon: i32,
        tm_year: i32,
        tm_wday: i32,
        tm_yday: i32,
        tm_isdst: i32,
        tm_gmtoff: isize,
        tm_zone: *const u8,
    }
    extern "C" {
        fn time(tloc: *mut isize) -> isize;
        fn localtime_r(timep: *const isize, result: *mut Tm) -> *mut Tm;
    }
    unsafe {
        let mut now: isize = 0;
        time(&mut now);
        let mut tm = Tm {
            tm_sec: 0,
            tm_min: 0,
            tm_hour: 0,
            tm_mday: 0,
            tm_mon: 0,
            tm_year: 0,
            tm_wday: 0,
            tm_yday: 0,
            tm_isdst: 0,
            tm_gmtoff: 0,
            tm_zone: std::ptr::null(),
        };
        if !localtime_r(&now, &mut tm).is_null() {
            tm.tm_gmtoff as i64
        } else {
            0
        }
    }
}

#[cfg(not(unix))]
fn detect_local_utc_offset_secs() -> i64 {
    0
}

fn to_bcd(v: u32) -> u8 {
    (((v / 10) % 10) << 4 | (v % 10)) as u8
}

/// Converts local epoch seconds into BCD `[yy, month, day, dow, hour, min, sec]`.
fn datetime_bcd_from_local_secs(local_secs: i64) -> [u8; 7] {
    let secs = local_secs.max(0) as u64;
    let sec = (secs % 60) as u32;
    let min = ((secs / 60) % 60) as u32;
    let hour = ((secs / 3600) % 24) as u32;
    let mut days = (secs / 86400) as i64;
    let dow = ((days + 4).rem_euclid(7)) as u32; // 1970-01-01 was Thursday (4)

    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm)
    days += 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let doe = (days - era * 146_097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    let yy = (year - 2000).clamp(0, 99) as u32;

    [
        to_bcd(yy),
        to_bcd(m),
        to_bcd(d),
        to_bcd(dow),
        to_bcd(hour) | if hour >= 12 { 0x40 } else { 0 },
        to_bcd(min),
        to_bcd(sec),
    ]
}

impl Rtc {
    pub fn set_utc_offset_secs(&mut self, offset_secs: i64) {
        self.utc_offset_secs = offset_secs;
    }

    fn current_datetime_bcd(&self) -> [u8; 7] {
        let local_secs = if let Some((base, start)) = self.custom_local_epoch {
            base + start.elapsed().as_secs() as i64
        } else {
            let utc = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(1_767_225_600);
            utc + self.utc_offset_secs
        };
        datetime_bcd_from_local_secs(local_secs)
    }

    pub fn read(&self) -> u8 {
        self.io
    }

    pub fn write(&mut self, val: u8) {
        self.prev_io = self.io;
        let data_dir = (val >> 4) & 1;
        let cs = (val >> 2) & 1;
        let sck = (val >> 1) & 1;
        let prev_cs = (self.prev_io >> 2) & 1;
        let prev_sck = (self.prev_io >> 1) & 1;

        let mut next_io = val;
        if cs == 0 || (prev_cs == 0 && cs == 1) {
            self.cmd = 0;
            self.cmd_bits = 0;
            self.active_cmd = 0;
            self.bit_pos = 0;
            self.buf_len = 0;
        } else if prev_sck == 1 && sck == 0 {
            if self.cmd_bits >= 8 && self.is_read {
                let byte_idx = (self.bit_pos / 8) as usize;
                let bit_idx = self.bit_pos % 8;
                let out_bit = if byte_idx < self.buf_len as usize {
                    (self.buf[byte_idx] >> bit_idx) & 1
                } else {
                    0
                };
                if data_dir == 0 {
                    next_io = (next_io & !1) | out_bit;
                }
            }
        } else if prev_sck == 0 && sck == 1 {
            if self.cmd_bits < 8 {
                let bit = val & 1;
                self.cmd |= bit << (7 - self.cmd_bits);
                self.cmd_bits += 1;
                if self.cmd_bits == 8 {
                    self.start_command();
                    if self.is_read && data_dir == 0 && self.buf_len > 0 {
                        next_io = (next_io & !1) | (self.buf[0] & 1);
                    }
                }
            } else if self.is_read {
                let byte_idx = (self.bit_pos / 8) as usize;
                let bit_idx = self.bit_pos % 8;
                let out_bit = if byte_idx < self.buf_len as usize {
                    (self.buf[byte_idx] >> bit_idx) & 1
                } else {
                    0
                };
                if data_dir == 0 {
                    next_io = (next_io & !1) | out_bit;
                }
                self.bit_pos = self.bit_pos.wrapping_add(1);
            } else {
                let byte_idx = (self.bit_pos / 8) as usize;
                let bit_idx = self.bit_pos % 8;
                if byte_idx < 7 {
                    let bit = val & 1;
                    self.buf[byte_idx] = (self.buf[byte_idx] & !(1 << bit_idx)) | (bit << bit_idx);
                    self.bit_pos = self.bit_pos.wrapping_add(1);
                    if self.bit_pos == self.buf_len * 8 {
                        self.finish_write();
                    }
                }
            }
        } else if data_dir == 0 && self.is_read && self.cmd_bits >= 8 {
            next_io = (next_io & !1) | (self.prev_io & 1);
        }

        self.io = next_io;
    }

    fn start_command(&mut self) {
        let cmd = self.cmd;
        let normalized = if (cmd & 0xF0) == 0x60 {
            cmd
        } else {
            cmd.reverse_bits()
        };
        self.is_read = (normalized & 1) != 0;
        self.active_cmd = (normalized >> 1) & 0x07;
        self.bit_pos = 0;
        match self.active_cmd {
            0 => {
                self.buf[0] = self.status1;
                self.buf_len = 1;
            }
            1 => {
                self.buf[0] = self.status2;
                self.buf_len = 1;
            }
            2 => {
                if self.is_read {
                    let dt = self.current_datetime_bcd();
                    self.buf.copy_from_slice(&dt);
                } else {
                    self.buf = [0; 7];
                }
                self.buf_len = 7;
            }
            3 => {
                if self.is_read {
                    let dt = self.current_datetime_bcd();
                    self.buf[0] = dt[4];
                    self.buf[1] = dt[5];
                    self.buf[2] = dt[6];
                }
                self.buf_len = 3;
            }
            _ => {
                self.buf = [0; 7];
                self.buf_len = 3;
            }
        }
    }

    fn finish_write(&mut self) {
        match self.active_cmd {
            0 => {
                if (self.buf[0] & 1) != 0 {
                    self.status1 = 0x02;
                    self.status2 = 0x00;
                } else {
                    self.status1 = (self.status1 & 0xF0) | (self.buf[0] & 0x0E);
                }
            }
            1 => self.status2 = self.buf[0],
            _ => {}
        }
    }
}
