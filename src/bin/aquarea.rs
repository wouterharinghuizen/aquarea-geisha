//! `aquarea`: decode, encode and inspect Panasonic Aquarea F-series wall controller traffic.

use std::fmt::Write as _;
use std::io::{self, IsTerminal, Read};
use std::process::ExitCode;

use aquarea_geisha::line::{encode_char, BAUD, BIT_TIME_US, FRAME_TIME_MS};
use aquarea_geisha::{commands, Frame, Mode, Register, StreamDecoder};
use clap::{Parser, Subcommand};

/// Decode, encode and inspect Panasonic Aquarea F-series ("Geisha") wall controller traffic.
///
/// Bench-tested with a spare controller, never with a real heat pump.
#[derive(Parser)]
#[command(name = "aquarea", version, about, long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Decode hex frames, e.g. `aquarea decode AA 8A FB 2F`.
    Decode {
        /// Hex bytes. Spaces, commas, colons and `0x` prefixes are all fine.
        #[arg(required = true, num_args = 1..)]
        hex: Vec<String>,
    },
    /// Decode a capture (hex dump) from a file or stdin, re-synchronising on junk.
    Log {
        /// File to read; stdin when left out.
        file: Option<std::path::PathBuf>,
        /// Only show settings (registers 128 and up) and the greeting.
        #[arg(long)]
        settings_only: bool,
    },
    /// Build a controller message.
    Encode {
        #[command(subcommand)]
        what: Encode,
    },
    /// List the known registers and how sure we are about each one.
    Registers,
    /// Draw the inverted 8E1 line levels of some bytes.
    Wave {
        /// Hex bytes.
        #[arg(required = true, num_args = 1..)]
        hex: Vec<String>,
    },
}

#[derive(Subcommand)]
enum Encode {
    /// Heating curve shift, -5 to +5 (register 138).
    CurveShift {
        #[arg(allow_negative_numbers = true)]
        shift: i8,
    },
    /// Requested mode (register 144). Flags left out are off.
    Mode {
        #[arg(long)]
        on: bool,
        #[arg(long)]
        heat: bool,
        #[arg(long)]
        cool: bool,
        #[arg(long)]
        tank: bool,
        #[arg(long)]
        quiet: bool,
    },
    /// A temperature setting (registers 130-137), e.g. `temp water_lo 46`.
    Temp {
        /// Register name or address, see `aquarea registers`.
        register: String,
        #[arg(allow_negative_numbers = true)]
        celsius: i8,
    },
    /// Any register and value.
    Raw {
        /// Register name or address (decimal or 0x hex).
        register: String,
        /// Value byte (decimal, negative, or 0x hex).
        #[arg(allow_negative_numbers = true)]
        value: String,
        /// Build the heat pump's reply (`55 ..`) instead of a controller message.
        #[arg(long)]
        pump: bool,
    },
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Decode { hex } => {
            let bytes = parse_hex(&hex.join(" "))?;
            decode_and_print(&bytes, false);
        }
        Command::Log {
            file,
            settings_only,
        } => {
            let mut text = String::new();
            match file {
                Some(path) => text = std::fs::read_to_string(path)?,
                None => {
                    if io::stdin().is_terminal() {
                        return Err("no input: pass a file or pipe a hex dump into stdin".into());
                    }
                    io::stdin().read_to_string(&mut text)?;
                }
            }
            let bytes = parse_hex(&text)?;
            decode_and_print(&bytes, settings_only);
        }
        Command::Encode { what } => {
            let frame = encode(what)?;
            println!("{frame}");
            print_frame_line(&frame);
        }
        Command::Registers => print_registers(),
        Command::Wave { hex } => print_wave(&parse_hex(&hex.join(" "))?),
    }
    Ok(())
}

fn encode(what: Encode) -> Result<Frame> {
    Ok(match what {
        Encode::CurveShift { shift } => commands::curve_shift(shift)?,
        Encode::Mode {
            on,
            heat,
            cool,
            tank,
            quiet,
        } => commands::set_mode(
            Mode::default()
                .with_on(on)
                .with_heat(heat)
                .with_cool(cool)
                .with_tank(tank)
                .with_quiet(quiet),
        ),
        Encode::Temp { register, celsius } => {
            commands::set_temperature(parse_register(&register)?, celsius)?
        }
        Encode::Raw {
            register,
            value,
            pump,
        } => {
            let reg = parse_register(&register)?.address();
            let val = parse_byte(&value)?;
            if pump {
                Frame::from_pump(reg, val)
            } else {
                Frame::from_controller(reg, val)
            }
        }
    })
}

fn decode_and_print(bytes: &[u8], settings_only: bool) {
    let mut dec = StreamDecoder::new();
    let mut shown = 0;
    for &b in bytes {
        if let Some(frame) = dec.push(b) {
            let reg = frame.register();
            if settings_only && !(reg.is_setting() || reg == Register::Greeting) {
                continue;
            }
            print_frame_line(&frame);
            shown += 1;
        }
    }
    let stats = dec.stats();
    let mut summary = format!("{} frame(s)", stats.frames);
    if shown as u64 != stats.frames {
        let _ = write!(summary, ", {shown} shown");
    }
    if stats.skipped_bytes > 0 {
        let _ = write!(
            summary,
            ", {} byte(s) skipped while re-synchronising",
            stats.skipped_bytes
        );
    }
    if !dec.pending().is_empty() {
        let _ = write!(
            summary,
            ", {} trailing byte(s) without a complete frame",
            dec.pending().len()
        );
    }
    eprintln!("{summary}");
}

fn print_frame_line(frame: &Frame) {
    let reg = frame.register();
    let value = frame.decoded();
    let warn = if value.is_plausible() {
        ""
    } else {
        "  (implausible)"
    };
    println!(
        "{frame}  {dir:<17}  {addr:>3} {name:<20} {value:<20} {conf}{warn}",
        dir = frame.direction().to_string(),
        addr = reg.address(),
        name = reg.name(),
        value = value.to_string(),
        conf = reg.confidence(),
    );
}

fn print_registers() {
    println!(
        "{:>4}  {:<4}  {:<20} {:<9} description",
        "reg", "hex", "name", "meaning"
    );
    for r in Register::KNOWN {
        println!(
            "{:>4}  {:<4}  {:<20} {:<9} {}",
            r.address(),
            format!("{:02X}", r.address()),
            r.name(),
            r.confidence().to_string(),
            r.description()
        );
    }
    println!();
    println!("checked  = verified on the bench using the controller's screen or buttons");
    println!("reported = taken from other projects, not fully checked");
}

fn print_wave(bytes: &[u8]) {
    println!(
        "{BAUD} baud, 8E1, LSB first, inverted (idle low). 1 bit = {BIT_TIME_US:.1} µs, 4-byte frame ≈ {FRAME_TIME_MS:.1} ms"
    );
    println!("S = start bit, 0-7 = data bits, P = even parity, E = stop bit");
    println!();
    for &b in bytes {
        let levels = encode_char(b);
        let (mut top, mut bot) = (String::new(), String::new());
        for l in levels {
            top.push_str(if l { "▔▔▔" } else { "   " });
            bot.push_str(if l { "   " } else { "▁▁▁" });
        }
        println!("{b:02X}  {top}");
        println!("    {bot}");
        println!("     S  0  1  2  3  4  5  6  7  P  E");
        println!();
    }
}

fn parse_hex(text: &str) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    for token in text.split(|c: char| c.is_whitespace() || matches!(c, ',' | ':' | ';' | '-' | '|'))
    {
        let token = token.trim_start_matches("0x").trim_start_matches("0X");
        if token.is_empty() {
            continue;
        }
        if token.len() % 2 != 0 || !token.chars().all(|c| c.is_ascii_hexdigit()) {
            // Lines from a log can contain timestamps or words; skip anything that is not hex.
            if token.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(format!("odd number of hex digits in `{token}`").into());
            }
            continue;
        }
        for pair in token.as_bytes().chunks(2) {
            bytes.push(u8::from_str_radix(std::str::from_utf8(pair)?, 16)?);
        }
    }
    if bytes.is_empty() {
        return Err("no hex bytes found".into());
    }
    Ok(bytes)
}

fn parse_byte(s: &str) -> Result<u8> {
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        return Ok(u8::from_str_radix(hex, 16)?);
    }
    let n: i16 = s.parse()?;
    match n {
        -128..=-1 => Ok(n as i8 as u8),
        0..=255 => Ok(n as u8),
        _ => Err(format!("{n} does not fit in a byte").into()),
    }
}

fn parse_register(s: &str) -> Result<Register> {
    if let Some(r) = Register::KNOWN
        .iter()
        .find(|r| r.name().eq_ignore_ascii_case(s))
    {
        return Ok(*r);
    }
    let addr = if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        u8::from_str_radix(hex, 16)?
    } else {
        s.parse::<u8>()
            .map_err(|_| format!("unknown register `{s}`; see `aquarea registers`"))?
    };
    Ok(Register::from_address(addr))
}
