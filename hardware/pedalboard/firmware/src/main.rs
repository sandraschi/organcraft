//! OrganCraft DIY pedalboard controller: a Raspberry Pi Pico that shows up as a USB MIDI device.
//!
//! - Up to 32 pedal keys, each a Hall switch (DRV5023AJ, open drain, pulled up to 3.3 V) read
//!   through a chain of 74HC165 shift registers. A pressed key pulls its input low.
//! - Eight toe studs on a fifth 74HC165, sent as notes on their own channel (for MIDI learn).
//! - A swell shoe: a 10 k linear potentiometer on ADC0, sent as controller 11 (expression).
//!
//! Wiring (Pico pin, 74HC165 pin): GP2 to CP (2) on every chip, GP3 to PL (1) on every chip,
//! GP4 from QH (9) of chip 1. Chip 1's DS (10) takes chip 2's QH (9), and so on down the chain;
//! the last chip's DS goes to GND. CE (15) to GND on every chip. VCC (16) 3.3 V, GND (8).
//! Read order: chip 1 input D7 is bit 0 (the lowest pedal key), D6 bit 1, ... D0 bit 7, then
//! chip 2 D7 is bit 8, and so on. See hardware/pedalboard/ELECTRONICS.md.

#![no_std]
#![no_main]

use embassy_executor::Spawner;
use embassy_futures::join::join;
use embassy_rp::adc::{Adc, Channel, Config as AdcConfig};
use embassy_rp::bind_interrupts;
use embassy_rp::gpio::{Input, Level, Output, Pull};
use embassy_rp::peripherals::USB;
use embassy_rp::usb::{Driver, InterruptHandler};
use embassy_time::{Duration, Ticker};
use embassy_usb::class::midi::MidiClass;
use embassy_usb::{Builder, Config};
use panic_halt as _;

bind_interrupts!(struct Irqs {
    USBCTRL_IRQ => InterruptHandler<USB>;
});

/// Pedal keys wired: 30 (C to f') or 32 (C to g').
const KEYS: usize = 30;
/// MIDI note of the lowest pedal key.
const LOW_NOTE: u8 = 36;
/// MIDI channel of the pedal, counted from 0: 3 is channel 4, OrganCraft's pedal channel.
const PEDAL_CHANNEL: u8 = 3;
/// Toe studs: how many are wired, from bit 32 on (chip 5), and the channel they use (16).
const STUDS: usize = 8;
const STUD_CHANNEL: u8 = 15;
const STUD_FIRST_NOTE: u8 = 36;
/// Shift registers in the chain (8 inputs each).
const CHIPS: usize = 5;
const INPUTS: usize = CHIPS * 8;
/// Scan period. 1 ms keeps the added delay well under what a player can feel.
const SCAN: Duration = Duration::from_millis(1);
/// An input must read the same this many scans in a row before it counts.
const STABLE_SCANS: u8 = 2;
/// Jitter filter for the swell: a new value goes out only when the 0 to 127 value changes and
/// the raw reading has moved at least this many ADC counts since the last one sent.
const SWELL_JITTER: u16 = 6;
/// Set to false when no swell potentiometer is fitted, so a floating ADC pin sends nothing.
const SWELL_FITTED: bool = true;
/// ADC readings (0 to 4095) with the swell shoe fully closed and fully open. A shoe turns the
/// pot through only part of its track: read both ends once (see ELECTRONICS.md) and put them here.
/// Closed may be the larger number if the pot is wired the other way round.
const SWELL_CLOSED: u16 = 0;
const SWELL_OPEN: u16 = 4095;

/// Map a raw ADC reading onto 0 to 127 between the calibrated ends, clamped.
fn swell_value(raw: u16, closed: u16, open: u16) -> u8 {
    let (lo, hi, rising) = if open >= closed {
        (closed, open, true)
    } else {
        (open, closed, false)
    };
    let span = u32::from(hi.saturating_sub(lo).max(1));
    let pos = u32::from(raw.clamp(lo, hi) - lo);
    let v = (pos * 127 + span / 2) / span;
    let v = if rising { v } else { 127 - v };
    v.min(127) as u8
}

/// USB MIDI event packets: cable 0, code index number, then the three MIDI bytes.
fn note_packet(channel: u8, note: u8, on: bool) -> [u8; 4] {
    if on {
        [0x09, 0x90 | channel, note, 100]
    } else {
        [0x08, 0x80 | channel, note, 0]
    }
}

fn cc_packet(channel: u8, controller: u8, value: u8) -> [u8; 4] {
    [0x0B, 0xB0 | channel, controller, value & 0x7F]
}

/// Clock the chain once and return every input, `true` = pressed (pulled low).
fn read_chain(clk: &mut Output<'_>, load: &mut Output<'_>, data: &Input<'_>) -> [bool; INPUTS] {
    let mut out = [false; INPUTS];
    // Parallel load: PL low, then high again. The first bit is now on QH.
    load.set_low();
    cortex_m::asm::delay(40);
    load.set_high();
    cortex_m::asm::delay(40);
    for bit in out.iter_mut() {
        *bit = data.is_low();
        clk.set_high();
        cortex_m::asm::delay(40);
        clk.set_low();
        cortex_m::asm::delay(40);
    }
    out
}

struct Debounce {
    state: [bool; INPUTS],
    candidate: [bool; INPUTS],
    count: [u8; INPUTS],
}

impl Debounce {
    const fn new() -> Self {
        Self {
            state: [false; INPUTS],
            candidate: [false; INPUTS],
            count: [0; INPUTS],
        }
    }

    /// Feed one scan; returns the inputs that changed, with their new state.
    fn update(&mut self, raw: &[bool; INPUTS], changed: &mut [(usize, bool); INPUTS]) -> usize {
        let mut n = 0;
        for (i, &now) in raw.iter().enumerate() {
            if now == self.state[i] {
                self.count[i] = 0;
                continue;
            }
            if now == self.candidate[i] {
                self.count[i] = self.count[i].saturating_add(1);
            } else {
                self.candidate[i] = now;
                self.count[i] = 1;
            }
            if self.count[i] >= STABLE_SCANS {
                self.state[i] = now;
                self.count[i] = 0;
                changed[n] = (i, now);
                n += 1;
            }
        }
        n
    }
}

#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    let p = embassy_rp::init(Default::default());

    let mut clk = Output::new(p.PIN_2, Level::Low);
    let mut load = Output::new(p.PIN_3, Level::High);
    let data = Input::new(p.PIN_4, Pull::Up);
    let mut led = Output::new(p.PIN_25, Level::Low);
    let mut adc = Adc::new_blocking(p.ADC, AdcConfig::default());
    let mut swell_pin = Channel::new_pin(p.PIN_26, Pull::None);

    let driver = Driver::new(p.USB, Irqs);
    // pid.codes test VID/PID: fine for a board you build for yourself, not for selling.
    let mut config = Config::new(0x1209, 0x0001);
    config.manufacturer = Some("OrganCraft DIY");
    config.product = Some("OrganCraft Pedalboard");
    config.serial_number = Some("0001");
    config.max_power = 250; // mA: 32 Hall switches at about 3 mA each, plus the Pico
    config.max_packet_size_0 = 64;

    let mut config_descriptor = [0; 256];
    let mut bos_descriptor = [0; 256];
    let mut control_buf = [0; 64];
    let mut builder = Builder::new(
        driver,
        config,
        &mut config_descriptor,
        &mut bos_descriptor,
        &mut [],
        &mut control_buf,
    );
    let mut midi = MidiClass::new(&mut builder, 1, 1, 64);
    let mut usb = builder.build();

    let scanner = async {
        let mut changed = [(0usize, false); INPUTS];
        loop {
            midi.wait_connection().await;
            // A fresh ticker: one that kept running while we waited would fire a burst of
            // back-to-back scans to catch up, and the debounce would mean nothing during it.
            let mut ticker = Ticker::every(SCAN);
            // A fresh host knows nothing: start from "all up" so held keys are reported now.
            let mut debounce = Debounce::new();
            let mut swell_sent: Option<(u16, u8)> = None;
            loop {
                ticker.next().await;
                let raw = read_chain(&mut clk, &mut load, &data);
                let n = debounce.update(&raw, &mut changed);
                let mut buf = [0u8; 64];
                let mut len = 0;
                for &(i, on) in &changed[..n] {
                    let packet = if i < KEYS {
                        note_packet(PEDAL_CHANNEL, LOW_NOTE + i as u8, on)
                    } else if (32..32 + STUDS).contains(&i) {
                        note_packet(STUD_CHANNEL, STUD_FIRST_NOTE + (i - 32) as u8, on)
                    } else {
                        continue; // unwired inputs between the last key and bit 32
                    };
                    if len + 4 > buf.len() {
                        if midi.write_packet(&buf[..len]).await.is_err() {
                            break;
                        }
                        len = 0;
                    }
                    buf[len..len + 4].copy_from_slice(&packet);
                    len += 4;
                }
                if SWELL_FITTED
                    && let Ok(raw) = adc.blocking_read(&mut swell_pin)
                    && len + 4 <= buf.len()
                {
                    let value = swell_value(raw, SWELL_CLOSED, SWELL_OPEN);
                    let send = swell_sent.is_none_or(|(last_raw, last_value)| {
                        value != last_value && raw.abs_diff(last_raw) >= SWELL_JITTER
                    });
                    if send {
                        swell_sent = Some((raw, value));
                        buf[len..len + 4].copy_from_slice(&cc_packet(PEDAL_CHANNEL, 11, value));
                        len += 4;
                    }
                }
                led.set_level(if debounce.state.iter().any(|s| *s) {
                    Level::High
                } else {
                    Level::Low
                });
                if len > 0 && midi.write_packet(&buf[..len]).await.is_err() {
                    break; // host went away; wait for it to come back
                }
            }
        }
    };

    join(usb.run(), scanner).await;
}
