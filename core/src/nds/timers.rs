#[derive(Clone, Debug, Default)]
struct Timer {
    reload: u16,
    cnt: u16,
    counter: u16,
    prescaler_acc: u32,
}

#[derive(Clone, Debug)]
pub struct Timers {
    t: [Timer; 4],
}

impl Default for Timers {
    fn default() -> Self {
        Self {
            t: Default::default(),
        }
    }
}

impl Timers {
    pub fn read16(&self, index: usize, reg: usize) -> u16 {
        if reg == 0 {
            self.t[index].counter
        } else {
            self.t[index].cnt
        }
    }

    pub fn write16(&mut self, index: usize, reg: usize, val: u16) {
        let timer = &mut self.t[index];
        if reg == 0 {
            timer.reload = val;
        } else {
            let was_enabled = (timer.cnt & 0x80) != 0;
            let now_enabled = (val & 0x80) != 0;
            timer.cnt = val & 0x00C7;
            if !was_enabled && now_enabled {
                timer.counter = timer.reload;
                timer.prescaler_acc = 0;
            }
        }
    }

    /// Advances timers by `cycles`.
    /// Returns IRQ bitmask for `IF` bits 3..=6.
    pub fn tick(&mut self, cycles: u32) -> u32 {
        self.tick_with_overflow(cycles).0
    }

    /// Advances timers by `cycles`.
    /// Returns `(irq_mask, overflow_mask)` where `overflow_mask` bit `i` is set
    /// whenever timer `i` overflowed regardless of whether its IRQ bit is enabled
    /// (required for GBA Direct Sound FIFO timer ticks).
    pub fn tick_with_overflow(&mut self, cycles: u32) -> (u32, u8) {
        let mut irq_mask = 0u32;
        let mut overflow_mask = 0u8;
        let mut prev_overflow = false;

        for i in 0..4 {
            let enabled = (self.t[i].cnt & 0x80) != 0;
            if !enabled {
                prev_overflow = false;
                continue;
            }

            let count_up = i > 0 && (self.t[i].cnt & 0x04) != 0;
            let ticks = if count_up {
                if prev_overflow {
                    1
                } else {
                    0
                }
            } else {
                let shift = match self.t[i].cnt & 3 {
                    0 => 0,
                    1 => 6,
                    2 => 8,
                    _ => 10,
                };
                self.t[i].prescaler_acc += cycles;
                let t = self.t[i].prescaler_acc >> shift;
                self.t[i].prescaler_acc &= (1 << shift) - 1;
                t
            };

            prev_overflow = false;
            if ticks > 0 {
                let mut cur = self.t[i].counter as u32 + ticks;
                if cur >= 0x10000 {
                    let reload = self.t[i].reload as u32;
                    let period = (0x10000 - reload).max(1);
                    while cur >= 0x10000 {
                        cur -= period;
                    }
                    prev_overflow = true;
                    overflow_mask |= 1 << i;
                    if (self.t[i].cnt & 0x40) != 0 {
                        irq_mask |= 1 << (3 + i);
                    }
                }
                self.t[i].counter = cur as u16;
            }
        }

        (irq_mask, overflow_mask)
    }
}
