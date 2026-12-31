// The name people see.
#![allow(non_snake_case)]

use anyhow::{Result, bail};
use clap::{Args, Parser, Subcommand, ValueEnum};

use aura::device::{self, Controller};
use aura::lighting::{Look, zone_packets};
use aura::protocol::{self, Effect, Layout, Packet, Power, Rgb, ZoneKind};
use aura::senses;

/// Controls the ASUS Aura LEDs of a motherboard
#[derive(Parser)]
#[command(name = "Led4Asus-cli", version)]
struct Cli {
    /// Print the messages for a standard B550M-PLUS without touching the hardware
    #[arg(long, global = true)]
    dry_run: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Show the controller's details without changing the LEDs
    Info,
    /// Turn LEDs off
    Off {
        #[command(flatten)]
        target: Target,
    },
    /// Set an effect, for example: set static FF8800
    Set {
        effect: Effect,
        /// Colour as RRGGBB, for effects that use one [default: FFFFFF]
        color: Option<Rgb>,
        #[command(flatten)]
        target: Target,
    },
    /// Store the current lighting in the controller
    Save,
    /// Show how well this PC's sound and screen can be read, and what that costs
    CheckSenses {
        #[arg(long, default_value_t = 15)]
        seconds: u32,
    },
}

#[derive(Args)]
struct Target {
    #[arg(long, value_enum, default_value_t = ZoneArg::All)]
    zone: ZoneArg,
    #[arg(long, value_enum, default_value_t = When::On)]
    when: When,
    /// Also store it in the controller, so it survives a power cycle
    #[arg(long)]
    save: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum ZoneArg {
    All,
    /// Onboard LEDs and the 4-pin RGB headers
    Board,
    /// The 3-pin addressable header
    Argb,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum When {
    /// While the PC is running
    On,
    /// While the PC is asleep or off (board zone only)
    Sleep,
    Both,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    if let Command::CheckSenses { seconds } = cli.command {
        senses::check(seconds, |line| println!("{line}"));
        return Ok(());
    }
    if cli.dry_run {
        let layout = Layout::decode(&protocol::SAMPLE_CONFIG, "AULA3-AR42-0222")
            .map_err(anyhow::Error::msg)?;
        for packet in packets(&cli.command, &layout)? {
            println!("{}", hex(&packet));
        }
        return Ok(());
    }

    let mut controller = Controller::connect(device::open()?)?;
    if let Command::Info = cli.command {
        print_info(&controller);
        return Ok(());
    }
    let packets = packets(&cli.command, &controller.layout)?;
    controller.send(&packets)?;
    println!("Done.");
    Ok(())
}

/// The messages that carry out `command`.
fn packets(command: &Command, layout: &Layout) -> Result<Vec<Packet>> {
    match command {
        Command::Info | Command::CheckSenses { .. } => {
            bail!("this command needs the real controller")
        }
        Command::Off { target } => lighting(layout, target, Look::OFF),
        Command::Set {
            effect,
            color,
            target,
        } => {
            if color.is_some() && !effect.takes_color() {
                bail!("this effect picks its own colours; leave the colour out");
            }
            let look = Look {
                effect: Some(*effect),
                color: color.unwrap_or(Rgb(255, 255, 255)),
            };
            lighting(layout, target, look)
        }
        Command::Save => Ok(vec![protocol::save()]),
    }
}

fn lighting(layout: &Layout, target: &Target, look: Look) -> Result<Vec<Packet>> {
    let mut out = Vec::new();
    for zone in &layout.zones {
        let selected = match target.zone {
            ZoneArg::All => true,
            ZoneArg::Board => zone.kind == ZoneKind::Board,
            ZoneArg::Argb => zone.kind == ZoneKind::Argb,
        };
        if !selected {
            continue;
        }
        for power in [Power::On, Power::Sleep] {
            let wanted = match power {
                Power::On => target.when != When::Sleep,
                Power::Sleep => target.when != When::On && zone.kind == ZoneKind::Board,
            };
            if wanted {
                out.extend(zone_packets(zone, power, look, None));
            }
        }
    }
    if out.is_empty() {
        bail!("nothing to change: sleep lighting only works for the board zone");
    }
    if target.save {
        out.push(protocol::save());
    }
    Ok(out)
}

fn print_info<T>(c: &Controller<T>) {
    let l = &c.layout;
    println!("Firmware:             {}", c.firmware);
    println!("Onboard LEDs:         {}", l.onboard_leds);
    println!("RGB headers (4-pin):  {}", l.rgb_headers);
    println!("ARGB headers (3-pin): {}", l.argb_headers);
    for z in &l.zones {
        println!("Zone {:?}: channel {}", z.kind, z.channel);
    }
    println!("Config table:");
    for row in c.config.chunks(12) {
        println!("  {}", hex(row));
    }
}

fn hex(bytes: &[u8]) -> String {
    let bytes: Vec<_> = bytes.iter().map(|b| format!("{b:02X}")).collect();
    bytes.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(args: &[&str]) -> Result<Vec<[u8; 6]>> {
        let cli = Cli::try_parse_from([&["Led4Asus-cli"], args].concat())?;
        let layout = Layout::decode(&protocol::SAMPLE_CONFIG, "AULA3-AR42-0222").unwrap();
        let packets = packets(&cli.command, &layout)?;
        Ok(packets.iter().map(|p| p[..6].try_into().unwrap()).collect())
    }

    #[test]
    fn static_color_sets_both_zones_without_saving() {
        assert_eq!(
            run(&["set", "static", "FF8800"]).unwrap(),
            [
                [0xEC, 0x35, 0, 0, 0, 1],
                [0xEC, 0x36, 0x00, 0x1F, 0, 0xFF],
                [0xEC, 0x35, 1, 0, 0, 1],
                [0xEC, 0x36, 0x00, 0x20, 0, 0],
            ]
        );
    }

    #[test]
    fn sleep_lighting_only_touches_the_board() {
        assert_eq!(
            run(&["set", "rainbow", "--when", "both", "--save"]).unwrap(),
            [
                [0xEC, 0x35, 0, 0, 0, 5],
                [0xEC, 0x35, 0, 0, 1, 5],
                [0xEC, 0x35, 1, 0, 0, 5],
                [0xEC, 0x3F, 0x55, 0, 0, 0],
            ]
        );
        assert!(run(&["off", "--zone", "argb", "--when", "sleep"]).is_err());
    }

    #[test]
    fn rejects_a_color_the_effect_would_ignore() {
        assert!(run(&["set", "rainbow", "FF0000"]).is_err());
    }
}
