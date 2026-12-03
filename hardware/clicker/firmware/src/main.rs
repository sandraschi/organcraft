//! OrganCraft key clicker firmware for a Raspberry Pi Pico.
//!
//! USB serial (CDC ACM): one ASCII command per line, answered with one line starting `ok` or
//! `err`. `P<n>`, `R<n>` and `A` are the plunger protocol of `organcraft-capture`; `H`, `O`, `X`,
//! `G` and `?` set the machine up. See hardware/clicker/ELECTRONICS.md.
//!
//! Three TMC2209 drivers in step/dir mode: the carriage (X) and two crank plungers (naturals,
//! sharps). A press turns a crank forward from top dead centre to a few degrees past bottom dead
//! centre, where a lug on the crank rests on a stop: the key's spring then pushes the crank
//! against the stop, so the key is held with the driver switched off, in silence. A release
//! turns back the same way. Every press ends on the stop, so missed steps cannot add up.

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
use organcraft_clicker::{Command, KeyMap, ParseError, Ramp, X_LIMIT, parse};
use panic_halt as _;

bind_interrupts!(struct Irqs {
    USBCTRL_IRQ => InterruptHandler<USB>;
});

/// Carriage: 200 full steps x 16 microsteps per turn of a 20-tooth GT2 pulley (40 mm).
const X_STEPS_PER_MM: i32 = 80;
/// Longest move while looking for the end-stop (mm): longer than any beam, so that a missing
/// switch ends in an error instead of an endless run.
const X_SEARCH_MM: i32 = 1000;
/// Set to true if homing drives the carriage away from the end-stop (or swap one coil pair).
const X_INVERT: bool = false;
/// Set to true if a crank turns anticlockwise (seen from the front) on a press.
const CRANK_INVERT: bool = false;
/// Carriage speeds as step intervals in microseconds: start, cruise (about 150 mm/s), homing.
const X_C0: u32 = 1500;
const X_CMIN: u32 = 85;
const X_ACCEL_STEPS: u32 = 1500;
const X_HOME_FAST: u32 = 600;
const X_HOME_SLOW: u32 = 4000;
/// Crank: 3200 microsteps per turn. A press is half a turn plus the 6 degree over-centre plus
/// 2 degrees into the stop. The rotor stops on the boss while the driver's count runs on by those
/// 2 degrees; the release turns back by the same count, so the count and the top dead centre stay
/// together press after press.
const STEPS_PER_TURN: u32 = 3200;
const CRANK_PRESS: u32 = STEPS_PER_TURN * (180 + 6 + 2) / 360;
const CRANK_RELEASE: u32 = CRANK_PRESS;
/// From the index edge forward to top dead centre. The magnet faces the Hall switch with the pin
/// 33.75 degrees before the top (300 microsteps); homing finds the edge of the switch's zone
/// that it meets turning forward, which is a few degrees earlier, so fine-tune this on the bench:
/// home the module and look at the pin.
const CRANK_INDEX_TO_TDC: u32 = 300;
/// The longest forward turn from the index to the top that still counts as plausible.
const CRANK_INDEX_MAX: u32 = STEPS_PER_TURN / 6;

/// Microsteps for a crank angle.
const fn degrees(d: u32) -> u32 {
    STEPS_PER_TURN * d / 360
}
const CRANK_C0: u32 = 600;
const CRANK_CMIN: u32 = 55;
const CRANK_ACCEL_STEPS: u32 = 300;
const CRANK_HOME_INTERVAL: u32 = 500;
/// Bench test: set both to false to run one natural plunger module on its own, without the
/// carriage and without the sharp module (see ELECTRONICS.md, section 7).
const CARRIAGE_FITTED: bool = true;
const SHARP_FITTED: bool = true;
/// Pulse width for STEP (the TMC2209 needs about 100 ns; at 125 MHz this is 0.4 us).
const STEP_PULSE_CYCLES: u32 = 50;

struct Axis<'d> {
    step: Output<'d>,
    dir: Output<'d>,
    en: Output<'d>,
    invert: bool,
}

impl Axis<'_> {
    fn enable(&mut self, on: bool) {
        // TMC2209 EN is active low; a 10 k pull-up keeps it off while the Pico boots.
        self.en.set_level(if on { Level::Low } else { Level::High });
    }

    fn set_dir(&mut self, forward: bool) {
        self.dir.set_level(if forward != self.invert {
            Level::High
        } else {
            Level::Low
        });
    }

    async fn pulse(&mut self, interval: u32) {
        self.step.set_high();
        cortex_m::asm::delay(STEP_PULSE_CYCLES);
        self.step.set_low();
        Timer::after(Duration::from_micros(u64::from(interval))).await;
    }

    async fn run(&mut self, forward: bool, ramp: Ramp) {
        self.set_dir(forward);
        Timer::after(Duration::from_micros(5)).await;
        for interval in ramp {
            self.pulse(interval).await;
        }
    }

    /// Step at a fixed interval until `stop()` turns true or `limit` steps have gone by.
    /// Returns the steps taken, or `None` if the limit came first.
    async fn seek(
        &mut self,
        forward: bool,
        interval: u32,
        limit: u32,
        stop: impl Fn() -> bool,
    ) -> Option<u32> {
        self.set_dir(forward);
        Timer::after(Duration::from_micros(5)).await;
        for n in 0..limit {
            if stop() {
                return Some(n);
            }
            self.pulse(interval).await;
        }
        None
    }
}

struct Crank<'d> {
    axis: Axis<'d>,
    index: Input<'d>,
    fitted: bool,
    /// true when the plunger is down (crank resting on its stop).
    down: bool,
    homed: bool,
}

impl Crank<'_> {
    async fn turn(&mut self, forward: bool, steps: u32) {
        self.axis.enable(true);
        Timer::after(Duration::from_millis(2)).await;
        self.axis
            .run(
                forward,
                Ramp::new(steps, CRANK_C0, CRANK_CMIN, CRANK_ACCEL_STEPS),
            )
            .await;
        // Up: nothing pushes on the crank. Down: the key pushes it onto the stop. Either way it
        // needs no current: switch off and stay silent.
        self.axis.enable(false);
    }

    async fn press(&mut self) {
        if !self.down {
            self.turn(true, CRANK_PRESS).await;
            self.down = true;
        }
    }

    async fn release(&mut self) {
        if self.down {
            self.turn(false, CRANK_RELEASE).await;
            self.down = false;
        }
    }

    /// Find the index and go to top dead centre. The index lies 33.75 degrees before the top,
    /// so the search turns backwards first: from key-up that lifts the plunger slightly and never
    /// lowers it onto the key, and from a key held over centre it lifts the key on the way. The
    /// crank can only move between its stop (pin 186 degrees) and the Hall block (pin about
    /// -59 degrees), so a crank that started beyond the index stalls gently on the block and is
    /// then found turning forwards. The final approach is always forwards, onto the same edge of
    /// the switch's zone, whatever its width.
    async fn home(&mut self) -> bool {
        if !self.fitted {
            self.homed = false;
            return true;
        }
        self.axis.enable(true);
        Timer::after(Duration::from_millis(2)).await;
        let found = self.find_index().await;
        if found {
            self.axis
                .run(
                    true,
                    Ramp::new(
                        CRANK_INDEX_TO_TDC,
                        CRANK_HOME_INTERVAL,
                        CRANK_HOME_INTERVAL,
                        1,
                    ),
                )
                .await;
        }
        self.axis.enable(false);
        self.homed = found;
        self.down = false;
        self.homed
    }

    /// Leaves the crank just inside the index zone, entered turning forwards.
    async fn find_index(&mut self) -> bool {
        let index = &self.index;
        if index.is_high() {
            // Backwards to the zone (at most 186 + 34 degrees from the stop) ...
            let back = self
                .axis
                .seek(false, CRANK_HOME_INTERVAL, degrees(240), || index.is_low())
                .await;
            // ... or, if the crank started beyond it and stalled on the Hall block, forwards.
            if back.is_none()
                && self
                    .axis
                    .seek(true, CRANK_HOME_INTERVAL, degrees(60), || index.is_low())
                    .await
                    .is_none()
            {
                return false;
            }
        }
        // In the zone: leave it backwards, a few degrees more, then enter it forwards.
        if self
            .axis
            .seek(false, CRANK_HOME_INTERVAL, degrees(45), || index.is_high())
            .await
            .is_none()
        {
            return false;
        }
        let _ = self
            .axis
            .seek(false, CRANK_HOME_INTERVAL, degrees(3), || false)
            .await;
        self.axis
            .seek(true, CRANK_HOME_INTERVAL, CRANK_INDEX_MAX, || {
                index.is_low()
            })
            .await
            .is_some()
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
        let target = hundredths.clamp(0, X_LIMIT) * X_STEPS_PER_MM / 100;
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
        let back_off = (3 * X_STEPS_PER_MM) as u32;
        let endstop = &self.endstop;
        let fast = self
            .x
            .seek(false, X_HOME_FAST, limit, || endstop.is_low())
            .await;
        let mut ok = false;
        if fast.is_some() {
            // Back off 3 mm, then come back slowly for a repeatable zero.
            self.x
                .run(true, Ramp::new(back_off, X_HOME_FAST, X_HOME_FAST, 1))
                .await;
            ok = self
                .x
                .seek(false, X_HOME_SLOW, 2 * back_off, || endstop.is_low())
                .await
                .is_some();
        }
        self.pos = 0;
        if ok {
            self.x
                .run(true, Ramp::new(back_off, X_HOME_FAST, X_HOME_FAST, 1))
                .await;
            self.pos = back_off as i32;
        }
        self.x.enable(false);
        self.x_homed = ok;
        ok
    }

    async fn release_held(&mut self) {
        if self.held.take().is_some() {
            self.natural.release().await;
            self.sharp.release().await;
        }
    }

    fn cranks_ready(&self) -> bool {
        self.natural.homed && (self.sharp.homed || !SHARP_FITTED)
    }

    fn ready(&self) -> bool {
        self.x_homed && self.cranks_ready()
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
            let b = m.sharp.home().await;
            // Never move the carriage while a crank may still be pressing a key.
            let x = a && b && m.home_x().await;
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
                if a && b && !x {
                    out.push(" endstop-not-found");
                }
                if !(a && b) {
                    out.push(" carriage-not-moved");
                }
            }
        }
        Command::Press(n) if !m.ready() => {
            out.push("err P")
                .num(i32::from(n))
                .push(" not-homed (send H)");
        }
        Command::Press(n) if m.map.is_sharp(n) && !SHARP_FITTED => {
            out.push("err P")
                .num(i32::from(n))
                .push(" sharp-module-not-fitted");
        }
        Command::Press(n) if !(0..=X_LIMIT).contains(&m.map.x[usize::from(n)]) => {
            out.push("err P")
                .num(i32::from(n))
                .push(" position-out-of-range (check O and X)");
        }
        Command::Press(n) => {
            if m.held == Some(n) {
                out.push("ok P").num(i32::from(n)).push(" already-down");
                return;
            }
            m.release_held().await;
            let x = m.map.x[usize::from(n)];
            m.move_to(x).await;
            if m.map.is_sharp(n) {
                m.sharp.press().await;
            } else {
                m.natural.press().await;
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
        Command::Go(x) if !m.ready() => {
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
            invert: X_INVERT,
        },
        natural: Crank {
            axis: Axis {
                step: Output::new(p.PIN_5, Level::Low),
                dir: Output::new(p.PIN_6, Level::Low),
                en: Output::new(p.PIN_7, Level::High),
                invert: CRANK_INVERT,
            },
            index: Input::new(p.PIN_12, Pull::Up),
            fitted: true,
            down: false,
            homed: false,
        },
        sharp: Crank {
            axis: Axis {
                step: Output::new(p.PIN_8, Level::Low),
                dir: Output::new(p.PIN_9, Level::Low),
                en: Output::new(p.PIN_10, Level::High),
                invert: CRANK_INVERT,
            },
            index: Input::new(p.PIN_13, Pull::Up),
            fitted: SHARP_FITTED,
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
    // The Pico is powered from the 12 V supply (through a 5 V regulator), not from USB.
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
            // The USB cable was unplugged or the host reset the bus. The Pico runs on the 12 V
            // supply, so it is still awake: let go of the key rather than hold it.
            machine.release_held().await;
            led.set_low();
        }
    };

    join(usb.run(), serial).await;
}
