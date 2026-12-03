//! OrganCraft key clicker firmware for a Raspberry Pi Pico.
//!
//! USB serial (CDC ACM): one ASCII command per line, answered with one line starting `ok` or
//! `err`. `P<n>`, `R<n>` and `A` are the plunger protocol of `organcraft-capture`; `H`, `O`, `X`,
//! `G` and `?` set the machine up. See hardware/clicker/ELECTRONICS.md.
//!
//! Three TMC2209 drivers in step/dir mode: the carriage (X) and two crank plungers (naturals,
//! sharps). A crank turns half a revolution per press or release, always the same way round,
//! from one dead centre to the other; there the key's force passes through the motor shaft, so
//! the driver is switched off and the key is held without current, in silence.

#![no_std]
#![no_main]

use embassy_executor::Spawner;
use embassy_futures::join::join;
use embassy_rp::bind_interrupts;
use embassy_rp::gpio::{Input, Level, Output, Pull};
use embassy_rp::peripherals::USB;
use embassy_rp::usb::{Driver, InterruptHandler};
use embassy_time::{Duration, Timer};
use embassy_usb::class::cdc_acm::{CdcAcmClass, State};
use embassy_usb::driver::EndpointError;
use embassy_usb::{Builder, Config};
use organcraft_clicker::{Command, KeyMap, ParseError, Ramp, parse};
use panic_halt as _;

bind_interrupts!(struct Irqs {
    USBCTRL_IRQ => InterruptHandler<USB>;
});

/// Carriage: 200 full steps x 16 microsteps per turn of a 20-tooth GT2 pulley (40 mm).
const X_STEPS_PER_MM: i32 = 80;
/// Longest move the carriage may make while looking for the end-stop (mm).
const X_SEARCH_MM: i32 = 1000;
/// Carriage speeds as step intervals in microseconds: start, cruise (about 150 mm/s), homing.
const X_C0: u32 = 1500;
const X_CMIN: u32 = 85;
const X_ACCEL_STEPS: u32 = 1500;
const X_HOME_FAST: u32 = 600;
const X_HOME_SLOW: u32 = 4000;
/// Crank: 3200 microsteps per turn, half a turn per press or release (about 0.1 s).
const CRANK_HALF: u32 = 1600;
const CRANK_C0: u32 = 600;
const CRANK_CMIN: u32 = 55;
const CRANK_ACCEL_STEPS: u32 = 300;
/// Microsteps from where the index switch fires to true top dead centre. Tune on the bench:
/// with the module upside down, home it and look at the pin.
const CRANK_INDEX_OFFSET: u32 = 0;
const CRANK_HOME_INTERVAL: u32 = 500;
/// Bench test: set both to false to run one natural plunger module on its own, without the
/// carriage and without the sharp module (see ELECTRONICS.md, section 6).
const CARRIAGE_FITTED: bool = true;
const SHARP_FITTED: bool = true;
/// Pulse width for STEP (the TMC2209 needs about 100 ns; at 125 MHz this is 0.4 us).
const STEP_PULSE_CYCLES: u32 = 50;

struct Axis<'d> {
    step: Output<'d>,
    dir: Output<'d>,
    en: Output<'d>,
}

impl Axis<'_> {
    fn enable(&mut self, on: bool) {
        // TMC2209 EN is active low.
        self.en.set_level(if on { Level::Low } else { Level::High });
    }

    async fn run(&mut self, forward: bool, ramp: Ramp) {
        self.dir
            .set_level(if forward { Level::High } else { Level::Low });
        Timer::after(Duration::from_micros(5)).await;
        for interval in ramp {
            self.step.set_high();
            cortex_m::asm::delay(STEP_PULSE_CYCLES);
            self.step.set_low();
            Timer::after(Duration::from_micros(u64::from(interval))).await;
        }
    }

    /// Step at a fixed interval until `stop()` turns true or `limit` steps have gone by.
    /// Returns the steps taken, or `None` if the limit was reached first.
    async fn seek(
        &mut self,
        forward: bool,
        interval: u32,
        limit: u32,
        stop: impl Fn() -> bool,
    ) -> Option<u32> {
        self.dir
            .set_level(if forward { Level::High } else { Level::Low });
        Timer::after(Duration::from_micros(5)).await;
        for n in 0..limit {
            if stop() {
                return Some(n);
            }
            self.step.set_high();
            cortex_m::asm::delay(STEP_PULSE_CYCLES);
            self.step.set_low();
            Timer::after(Duration::from_micros(u64::from(interval))).await;
        }
        None
    }
}

struct Crank<'d> {
    axis: Axis<'d>,
    index: Input<'d>,
    /// true when the plunger is down (bottom dead centre).
    down: bool,
    homed: bool,
}

impl Crank<'_> {
    async fn half_turn(&mut self) {
        self.axis.enable(true);
        Timer::after(Duration::from_millis(2)).await;
        self.axis
            .run(
                true,
                Ramp::new(CRANK_HALF, CRANK_C0, CRANK_CMIN, CRANK_ACCEL_STEPS),
            )
            .await;
        // At a dead centre the key's force needs no holding torque: switch off, stay silent.
        self.axis.enable(false);
        self.down = !self.down;
    }

    async fn home(&mut self) -> bool {
        self.axis.enable(true);
        Timer::after(Duration::from_millis(2)).await;
        let index = &self.index;
        // If the magnet already sits at the switch, first turn it away.
        if index.is_low() {
            let _ = self
                .axis
                .seek(true, CRANK_HOME_INTERVAL, 800, || index.is_high())
                .await;
        }
        let found = self
            .axis
            .seek(true, CRANK_HOME_INTERVAL, 2 * 3200, || index.is_low())
            .await;
        if found.is_some() {
            // A zero offset is an empty ramp: no steps.
            self.axis
                .run(
                    true,
                    Ramp::new(
                        CRANK_INDEX_OFFSET,
                        CRANK_HOME_INTERVAL,
                        CRANK_HOME_INTERVAL,
                        1,
                    ),
                )
                .await;
        }
        self.axis.enable(false);
        self.homed = found.is_some();
        self.down = false;
        self.homed
    }
}

struct Machine<'d> {
    x: Axis<'d>,
    endstop: Input<'d>,
    natural: Crank<'d>,
    sharp: Crank<'d>,
    /// Carriage position in microsteps from the end-stop.
    pos: i32,
    x_homed: bool,
    map: KeyMap,
    /// The key that is down, if any.
    held: Option<u8>,
}

impl Machine<'_> {
    async fn move_to(&mut self, hundredths: i32) {
        if !CARRIAGE_FITTED {
            return;
        }
        let target = hundredths * X_STEPS_PER_MM / 100;
        let delta = target - self.pos;
        if delta == 0 {
            return;
        }
        self.x.enable(true);
        Timer::after(Duration::from_millis(2)).await;
        self.x
            .run(
                delta > 0,
                Ramp::new(delta.unsigned_abs(), X_C0, X_CMIN, X_ACCEL_STEPS),
            )
            .await;
        self.pos = target;
        // The belt holds the carriage; an unpowered motor is a silent motor.
        self.x.enable(false);
    }

    async fn home_x(&mut self) -> bool {
        if !CARRIAGE_FITTED {
            self.x_homed = true;
            return true;
        }
        self.x.enable(true);
        Timer::after(Duration::from_millis(2)).await;
        let limit = (X_SEARCH_MM * X_STEPS_PER_MM) as u32;
        let endstop = &self.endstop;
        let fast = self
            .x
            .seek(false, X_HOME_FAST, limit, || endstop.is_low())
            .await;
        let ok = if fast.is_some() {
            // Back off 3 mm, then come back slowly for a repeatable zero.
            self.x
                .run(
                    true,
                    Ramp::new((3 * X_STEPS_PER_MM) as u32, X_HOME_FAST, X_HOME_FAST, 1),
                )
                .await;
            let slow = self
                .x
                .seek(false, X_HOME_SLOW, (5 * X_STEPS_PER_MM) as u32, || {
                    endstop.is_low()
                })
                .await;
            slow.is_some()
        } else {
            false
        };
        self.pos = 0;
        self.x_homed = ok;
        if ok {
            self.x
                .run(
                    true,
                    Ramp::new((3 * X_STEPS_PER_MM) as u32, X_HOME_FAST, X_HOME_FAST, 1),
                )
                .await;
            self.pos = 3 * X_STEPS_PER_MM;
        }
        self.x.enable(false);
        ok
    }

    async fn release_held(&mut self) {
        if let Some(k) = self.held.take() {
            let sharp = self.map.is_sharp(k);
            let crank = if sharp {
                &mut self.sharp
            } else {
                &mut self.natural
            };
            if crank.down {
                crank.half_turn().await;
            }
        }
    }

    fn ready(&self) -> bool {
        self.x_homed && self.natural.homed && (self.sharp.homed || !SHARP_FITTED)
    }
}

/// A short, fixed-size line for replies, without heap allocation.
struct Line {
    buf: [u8; 96],
    len: usize,
}

impl Line {
    fn new() -> Self {
        Self {
            buf: [0; 96],
            len: 0,
        }
    }

    fn push(&mut self, s: &str) -> &mut Self {
        for &b in s.as_bytes() {
            if self.len < self.buf.len() {
                self.buf[self.len] = b;
                self.len += 1;
            }
        }
        self
    }

    fn num(&mut self, v: i32) -> &mut Self {
        let mut digits = [0u8; 12];
        let mut n = v.unsigned_abs();
        let mut i = digits.len();
        loop {
            i -= 1;
            digits[i] = b'0' + (n % 10) as u8;
            n /= 10;
            if n == 0 {
                break;
            }
        }
        if v < 0 {
            self.push("-");
        }
        for &d in &digits[i..] {
            if self.len < self.buf.len() {
                self.buf[self.len] = d;
                self.len += 1;
            }
        }
        self
    }

    fn bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }
}

async fn execute(m: &mut Machine<'_>, cmd: Command, out: &mut Line) {
    match cmd {
        Command::Home => {
            m.release_held().await;
            let a = m.natural.home().await;
            let b = !SHARP_FITTED || m.sharp.home().await;
            let x = m.home_x().await;
            if a && b && x {
                out.push("ok H");
            } else {
                out.push("err H");
                if !a {
                    out.push(" natural-index-not-found");
                }
                if !b {
                    out.push(" sharp-index-not-found");
                }
                if !x {
                    out.push(" endstop-not-found");
                }
            }
        }
        Command::Press(n) if !m.ready() => {
            out.push("err P")
                .num(i32::from(n))
                .push(" not-homed (send H)");
        }
        Command::Press(n) => {
            if m.held == Some(n) {
                out.push("ok P").num(i32::from(n)).push(" already-down");
                return;
            }
            m.release_held().await;
            let x = m.map.x[usize::from(n)];
            m.move_to(x).await;
            let sharp = m.map.is_sharp(n);
            let crank = if sharp { &mut m.sharp } else { &mut m.natural };
            if !crank.down {
                crank.half_turn().await;
            }
            m.held = Some(n);
            out.push("ok P").num(i32::from(n));
        }
        Command::Release(n) => {
            if m.held == Some(n) {
                m.release_held().await;
                out.push("ok R").num(i32::from(n));
            } else {
                out.push("ok R").num(i32::from(n)).push(" was-up");
            }
        }
        Command::ReleaseAll => {
            m.release_held().await;
            out.push("ok A");
        }
        Command::Layout { x0, octave, pc } => {
            m.map = KeyMap::layout(x0, octave, pc);
            out.push("ok O");
        }
        Command::Teach(n, x) => {
            m.map.x[usize::from(n)] = x;
            out.push("ok X").num(i32::from(n)).push(" ").num(x);
        }
        Command::Go(x) if !m.x_homed => {
            out.push("err G ").num(x).push(" not-homed (send H)");
        }
        Command::Go(x) => {
            m.release_held().await;
            m.move_to(x).await;
            out.push("ok G ").num(x);
        }
        Command::Status => {
            out.push("ok pos ")
                .num(m.pos * 100 / X_STEPS_PER_MM)
                .push(" homed ");
            out.push(if m.ready() { "1" } else { "0" }).push(" held ");
            match m.held {
                Some(k) => out.num(i32::from(k)),
                None => out.push("-"),
            };
        }
    }
}

fn error_text(e: ParseError) -> &'static str {
    match e {
        ParseError::Empty => "empty",
        ParseError::Unknown => "unknown-command",
        ParseError::BadNumber => "bad-number",
        ParseError::OutOfRange => "out-of-range",
    }
}

struct Disconnected;

impl From<EndpointError> for Disconnected {
    fn from(_: EndpointError) -> Self {
        Disconnected
    }
}

async fn reply<'d>(
    class: &mut CdcAcmClass<'d, Driver<'d, USB>>,
    line: &Line,
) -> Result<(), Disconnected> {
    for chunk in line.bytes().chunks(63) {
        class.write_packet(chunk).await?;
    }
    class.write_packet(b"\n").await?;
    Ok(())
}

#[embassy_executor::main]
async fn main(_spawner: Spawner) {
    let p = embassy_rp::init(Default::default());

    let mut machine = Machine {
        x: Axis {
            step: Output::new(p.PIN_2, Level::Low),
            dir: Output::new(p.PIN_3, Level::Low),
            en: Output::new(p.PIN_4, Level::High),
        },
        natural: Crank {
            axis: Axis {
                step: Output::new(p.PIN_5, Level::Low),
                dir: Output::new(p.PIN_6, Level::Low),
                en: Output::new(p.PIN_7, Level::High),
            },
            index: Input::new(p.PIN_12, Pull::Up),
            down: false,
            homed: false,
        },
        sharp: Crank {
            axis: Axis {
                step: Output::new(p.PIN_8, Level::Low),
                dir: Output::new(p.PIN_9, Level::Low),
                en: Output::new(p.PIN_10, Level::High),
            },
            index: Input::new(p.PIN_13, Pull::Up),
            down: false,
            homed: false,
        },
        endstop: Input::new(p.PIN_11, Pull::Up),
        pos: 0,
        x_homed: false,
        map: KeyMap::layout(3000, 16400, 0),
        held: None,
    };
    let mut led = Output::new(p.PIN_25, Level::Low);

    let driver = Driver::new(p.USB, Irqs);
    let mut config = Config::new(0x1209, 0x0001);
    config.manufacturer = Some("OrganCraft DIY");
    config.product = Some("OrganCraft Key Clicker");
    config.serial_number = Some("0001");
    config.max_power = 100;
    config.max_packet_size_0 = 64;

    let mut config_descriptor = [0; 256];
    let mut bos_descriptor = [0; 256];
    let mut control_buf = [0; 64];
    let mut state = State::new();
    let mut builder = Builder::new(
        driver,
        config,
        &mut config_descriptor,
        &mut bos_descriptor,
        &mut [],
        &mut control_buf,
    );
    let mut class = CdcAcmClass::new(&mut builder, &mut state, 64);
    let mut usb = builder.build();

    let serial = async {
        loop {
            class.wait_connection().await;
            let mut line = [0u8; 48];
            let mut len = 0usize;
            let mut overflow = false;
            let mut packet = [0u8; 64];
            'session: loop {
                let Ok(n) = class.read_packet(&mut packet).await else {
                    break 'session;
                };
                for &b in &packet[..n] {
                    if b == b'\n' || b == b'\r' {
                        if len == 0 && !overflow {
                            continue;
                        }
                        let mut out = Line::new();
                        if overflow {
                            out.push("err line-too-long");
                        } else {
                            match core::str::from_utf8(&line[..len])
                                .map_err(|_| ParseError::Unknown)
                                .and_then(parse)
                            {
                                Ok(cmd) => {
                                    led.set_high();
                                    execute(&mut machine, cmd, &mut out).await;
                                    led.set_level(if machine.held.is_some() {
                                        Level::High
                                    } else {
                                        Level::Low
                                    });
                                }
                                Err(e) => {
                                    out.push("err ").push(error_text(e));
                                }
                            }
                        }
                        len = 0;
                        overflow = false;
                        if reply(&mut class, &out).await.is_err() {
                            break 'session;
                        }
                    } else if len < line.len() {
                        line[len] = b;
                        len += 1;
                    } else {
                        overflow = true;
                    }
                }
            }
            // The host went away: let go of the key rather than hold it forever.
            machine.release_held().await;
        }
    };

    join(usb.run(), serial).await;
}
