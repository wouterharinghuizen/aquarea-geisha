//! Replays the startup conversation seen on the bench, end to end through the line codec.
//!
//! The controller's frames are modulated to oversampled line levels, decoded back to
//! bytes, re-assembled into frames and answered by the simulated heat pump.
//!
//! ```text
//! cargo run --example bench_handshake
//! ```

use aquarea_geisha::line::{modulate, LineDecoder};
use aquarea_geisha::sim::HeatPumpSim;
use aquarea_geisha::{commands, Frame, Mode, Register, StreamDecoder};

const SAMPLES_PER_BIT: usize = 16;

fn main() {
    // What our spare controller sent after the greeting: 28 startup settings ...
    let startup: Vec<u8> = [177]
        .into_iter()
        .chain(192..=200)
        .chain([144])
        .chain(130..=138)
        .chain([142, 143, 128, 141, 129, 145, 146, 147])
        .collect();
    // ... followed by polling of the status registers.
    let polling: Vec<u8> = [27].into_iter().chain(16..=26).chain(28..=36).collect();

    let mut controller_frames = vec![commands::GREETING];
    controller_frames.extend(startup.iter().map(|&r| match Register::from_address(r) {
        Register::CurveShift => commands::curve_shift(-5).unwrap(),
        Register::WaterLo => commands::set_temperature(Register::WaterLo, 45).unwrap(),
        Register::RequestedMode => {
            commands::set_mode(Mode::default().with_heat(true).with_quiet(true))
        }
        _ => Frame::from_controller(r, 0),
    }));
    controller_frames.extend(
        polling
            .iter()
            .map(|&r| commands::poll(Register::from_address(r))),
    );
    // The user presses ON and then raises the curve shift.
    controller_frames.push(commands::set_mode(Mode::from_bits(0x43)));
    controller_frames.push(commands::curve_shift(2).unwrap());

    let mut line = LineDecoder::new(SAMPLES_PER_BIT);
    let mut frames = StreamDecoder::new();
    let mut pump = HeatPumpSim::with_example_values();
    let mut samples = 1usize;
    let _ = line.push(false); // idle line

    println!("{:<12} {:<12} register", "controller", "heat pump");
    for f in &controller_frames {
        modulate(&f.to_bytes(), SAMPLES_PER_BIT, 2, |level| {
            samples += 1;
            if let Some(byte) = line.push(level) {
                let byte = byte.expect("clean line, no errors");
                if let Some(received) = frames.push(byte) {
                    let reply = pump.handle(received).expect("controller frame");
                    let reg = received.register();
                    let note = if reg.is_setting() || reply.value() != 0 {
                        format!("{reg} = {}", reply.decoded())
                    } else {
                        reg.to_string()
                    };
                    println!("{received}  {reply}  {note}");
                }
            }
        });
    }

    let secs = samples as f64 / (SAMPLES_PER_BIT as f64 * aquarea_geisha::line::BAUD as f64);
    println!();
    println!(
        "{} frames, {} line samples, {:.2} s of bus time at {} baud",
        frames.stats().frames,
        samples,
        secs,
        aquarea_geisha::line::BAUD
    );
    println!(
        "status register 27 now reports: {}",
        Mode::from_bits(pump.status(Register::Status).unwrap_or(0))
    );
    println!(
        "curve shift stored by the pump: {:+}",
        pump.setting(Register::CurveShift)
            .map(|v| v as i8)
            .unwrap_or(0)
    );
}
