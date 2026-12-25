use std::collections::VecDeque;

#[derive(Clone, Debug, Default)]
pub struct Ipc {
    pub sync_out: [u8; 2],     // index 0 = ARM9, 1 = ARM7
    pub sync_irq_en: [bool; 2],
    pub fifo: [VecDeque<u32>; 2], // fifo[0] = ARM9->ARM7, fifo[1] = ARM7->ARM9
    pub fifo_cnt: [u16; 2],
    pub last_recv: [u32; 2],
}

impl Ipc {
    pub fn read_sync(&self, cpu: usize) -> u16 {
        let other = 1 - cpu;
        (self.sync_out[other] as u16 & 0x0F)
            | ((self.sync_out[cpu] as u16 & 0x0F) << 8)
            | if self.sync_irq_en[cpu] { 1 << 14 } else { 0 }
    }

    /// Returns true if remote CPU should receive IRQ 16 (IPC Sync).
    pub fn write_sync(&mut self, cpu: usize, val: u16) -> bool {
        let other = 1 - cpu;
        self.sync_out[cpu] = ((val >> 8) & 0x0F) as u8;
        self.sync_irq_en[cpu] = (val & (1 << 14)) != 0;
        (val & (1 << 13)) != 0 && self.sync_irq_en[other]
    }

    pub fn read_fifo_cnt(&self, cpu: usize) -> u16 {
        let send = &self.fifo[cpu];
        let recv = &self.fifo[1 - cpu];
        let mut res = self.fifo_cnt[cpu] & 0xC404; // bits 2, 10, 14, 15
        if send.is_empty() {
            res |= 1 << 0;
        }
        if send.len() >= 16 {
            res |= 1 << 1;
        }
        if recv.is_empty() {
            res |= 1 << 8;
        }
        if recv.len() >= 16 {
            res |= 1 << 9;
        }
        res
    }

    /// Returns (self_irq_mask, other_irq_mask) for IPC FIFO IRQs (17=send empty, 18=recv not empty).
    pub fn write_fifo_cnt(&mut self, cpu: usize, val: u16) -> (u32, u32) {
        let mut self_irq = 0u32;
        let other_irq = 0u32;
        let old = self.fifo_cnt[cpu];

        if (val & (1 << 3)) != 0 {
            self.fifo[cpu].clear();
        }
        if (val & (1 << 14)) != 0 {
            self.fifo_cnt[cpu] &= !(1 << 14);
        }
        self.fifo_cnt[cpu] = (self.fifo_cnt[cpu] & (1 << 14)) | (val & 0x8404);

        if (val & (1 << 2)) != 0 && (old & (1 << 2)) == 0 && self.fifo[cpu].is_empty() {
            self_irq |= 1 << 17;
        }
        if (val & (1 << 10)) != 0 && (old & (1 << 10)) == 0 && !self.fifo[1 - cpu].is_empty() {
            self_irq |= 1 << 18;
        }
        (self_irq, other_irq)
    }

    /// Returns other CPU IRQ mask (bit 18 if recv FIFO became non-empty and enabled).
    pub fn send_fifo(&mut self, cpu: usize, val: u32) -> u32 {
        let other = 1 - cpu;
        if (self.fifo_cnt[cpu] & (1 << 15)) == 0 {
            return 0;
        }
        if self.fifo[cpu].len() >= 16 {
            self.fifo_cnt[cpu] |= 1 << 14;
            return 0;
        }
        let was_empty = self.fifo[cpu].is_empty();
        self.fifo[cpu].push_back(val);
        if was_empty && (self.fifo_cnt[other] & (1 << 10)) != 0 {
            1 << 18
        } else {
            0
        }
    }

    /// Returns other CPU IRQ mask (bit 17 if sender FIFO became empty and enabled).
    pub fn recv_fifo(&mut self, cpu: usize) -> (u32, u32) {
        let other = 1 - cpu;
        if (self.fifo_cnt[cpu] & (1 << 15)) == 0 {
            return (self.last_recv[cpu], 0);
        }
        let src = &mut self.fifo[other];
        if let Some(word) = src.pop_front() {
            self.last_recv[cpu] = word;
            let other_irq = if src.is_empty() && (self.fifo_cnt[other] & (1 << 2)) != 0 {
                1 << 17
            } else {
                0
            };
            (word, other_irq)
        } else {
            self.fifo_cnt[cpu] |= 1 << 14;
            (self.last_recv[cpu], 0)
        }
    }
}
