use anyhow::{Context, bail};
use armoury_proto::{KeystoneAction, KeystoneEvent, HotKey, KeyAction, ManualView, ModeChoice, SleepMode, Toggle, AuraEffect, AuraMode, AuraZone, ControlMode, LightingInfo, ZonePower, GpuMode, GpuStep, GpuSwitchResult, Request, Response, Snapshot, socket_path};
use clap::{Parser, Subcommand};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;

#[derive(Parser)]
#[command(name = "armoury", about = "Control ASUS ROG hardware via armouryd")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Show hardware state
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Check the daemon is alive
    Ping,
    /// Stop G-Helper, start asusd, let armouryd control hardware
    Takeover,
    /// Stop asusd, restart G-Helper, armouryd back to observe mode
    Handback,
    /// Stream state changes as JSON lines
    Watch,
    /// Show or change the performance mode
    Profile {
        #[command(subcommand)]
        action: Option<ProfileAction>,
    },
    /// Show or switch the NumberPad (armouryd in control only)
    Numpad {
        #[arg(value_parser = ["on", "off"])]
        state: Option<String>,
    },
    /// Music-reactive lighting: show, on/off/toggle, or change its settings (armouryd in control only)
    Music {
        #[command(subcommand)]
        action: Option<MusicAction>,
    },
    /// Keystone actions: show, change what insert/remove do, animation on insert
    Keystone {
        #[command(subcommand)]
        action: Option<KeystoneCmd>,
    },
    /// List manual-mode profiles (* in use, - active but a stock mode is on)
    Manual {
        #[command(subcommand)]
        action: Option<ManualAction>,
    },
    /// Battery info, charge limit, one-shot full charge
    Battery {
        #[command(subcommand)]
        action: Option<BatteryAction>,
    },
    /// Refresh rate, Panel Overdrive, gamma
    Display {
        #[command(subcommand)]
        action: Option<DisplayAction>,
    },
    /// Touchpad, boot sound, Panel Overdrive, clamshell
    Toggle {
        #[arg(value_parser = parse_toggle)]
        what: Toggle,
        #[arg(value_parser = ["on", "off"])]
        state: String,
    },
    /// Suspend variant (s2idle|deep); kept across reboots
    Sleep {
        #[arg(value_parser = ["s2idle", "deep"])]
        mode: String,
    },
    /// Per power source: performance mode (asusd switches it) and refresh rate
    Auto {
        #[command(subcommand)]
        action: AutoAction,
    },
    /// Keyboard, lightbar and logo lighting
    Light {
        #[command(subcommand)]
        action: Option<LightAction>,
    },
    /// Keyboard backlight idle dim (driven by the shell's idle monitor)
    Kbd {
        #[command(subcommand)]
        action: KbdAction,
    },
    /// ROG key and Fn+F5 bindings
    Keys {
        #[command(subcommand)]
        action: Option<KeysAction>,
    },
    /// CPU undervolt availability
    Undervolt {
        #[command(subcommand)]
        action: UvAction,
    },
    /// NVIDIA dGPU information
    Gpu {
        #[command(subcommand)]
        action: GpuAction,
    },
}

#[derive(Subcommand)]
enum ProfileAction {
    /// quiet | balanced | performance | manual
    Set {
        #[arg(value_parser = parse_mode_choice)]
        profile: ModeChoice,
    },
    Next,
}

#[derive(Subcommand)]
enum ManualAction {
    /// Make a profile active and switch to Manual
    Activate { name: String },
}

#[derive(Subcommand)]
enum BatteryAction {
    /// Stop charging at this percent (20-100)
    Limit { percent: u8 },
    /// Charge to 100% once, then return to the limit
    Oneshot,
}

#[derive(Subcommand)]
enum DisplayAction {
    /// Set the built-in panel's refresh rate
    Refresh { hz: f32 },
    /// Panel Overdrive on|off
    Od {
        #[arg(value_parser = ["on", "off"])]
        state: String,
    },
    /// Gamma percent via hyprsunset (20-100)
    Gamma { percent: u8 },
}

#[derive(Subcommand)]
enum AutoAction {
    /// Mode asusd switches to on AC / on battery
    Profile {
        #[arg(long, value_parser = parse_mode_choice)]
        ac: Option<ModeChoice>,
        #[arg(long, value_parser = parse_mode_choice)]
        battery: Option<ModeChoice>,
    },
    /// Refresh rate on AC / on battery
    Refresh {
        #[arg(long)]
        ac: Option<f32>,
        #[arg(long)]
        battery: Option<f32>,
    },
}

fn parse_toggle(s: &str) -> Result<Toggle, String> {
    match s {
        "touchpad" => Ok(Toggle::Touchpad),
        "bootsound" | "boot-sound" => Ok(Toggle::BootSound),
        "od" | "overdrive" | "panel-od" => Ok(Toggle::PanelOd),
        "clamshell" => Ok(Toggle::Clamshell),
        _ => Err(format!("unknown toggle {s:?} (touchpad|bootsound|od|clamshell)")),
    }
}

fn battery_lines(s: &Snapshot) -> String {
    let b = &s.battery_info;
    let mut out = String::new();
    let opt = |v: Option<String>| v.unwrap_or_else(|| "-".into());
    out += &format!("Charge     {} ({}), limit {}\n", opt(b.capacity.map(|c| format!("{c}%"))), opt(b.status.clone()), opt(b.charge_limit.map(|l| format!("{l}%"))));
    if let (Some(h), Some(f), Some(d)) = (b.health_pct, b.full_wh, b.design_wh) {
        out += &format!("Health     {h:.0}% ({f:.1} of {d:.1} Wh)\n");
    }
    if let Some(c) = b.cycles { out += &format!("Cycles     {c}\n"); }
    if let Some(v) = b.voltage_v { out += &format!("Voltage    {v:.2} V\n"); }
    if let Some(w) = b.draw_w.filter(|w| *w > 0.0) { out += &format!("Draw       {w:.1} W\n"); }
    if let Some(m) = b.time_left_min { out += &format!("Remaining  {}h {:02}m\n", m / 60, m % 60); }
    out
}

#[derive(Subcommand)]
enum LightAction {
    /// Set keyboard brightness (off|low|med|high or 0-3); remembered separately for AC and battery
    Brightness {
        #[arg(value_parser = parse_level)]
        level: u8,
    },
    /// Set the lighting effect
    Effect {
        /// An effect, or `music` (music lighting; its settings: `armoury music set`)
        #[arg(value_parser = parse_aura_mode)]
        mode: EffectArg,
        /// Primary colour, RRGGBB
        #[arg(long, value_parser = parse_colour, default_value = "ff0000")]
        color: [u8; 3],
        /// Secondary colour, RRGGBB
        #[arg(long, value_parser = parse_colour, default_value = "000000")]
        color2: [u8; 3],
        #[arg(long, value_parser = ["low", "med", "high"], default_value = "med")]
        speed: String,
        #[arg(long, value_parser = ["right", "left", "up", "down"], default_value = "right")]
        direction: String,
    },
    /// Turn a zone on/off per power state; unspecified states keep their current value
    Zone {
        #[arg(value_parser = ["keyboard", "lightbar", "logo", "lid", "rear"])]
        zone: String,
        #[arg(long, value_parser = ["on", "off"])]
        boot: Option<String>,
        #[arg(long, value_parser = ["on", "off"])]
        awake: Option<String>,
        #[arg(long, value_parser = ["on", "off"])]
        sleep: Option<String>,
        #[arg(long, value_parser = ["on", "off"])]
        shutdown: Option<String>,
    },
}

#[derive(Subcommand)]
enum KeysAction {
    /// Bind a key: none|open-window|cycle-mode|cycle-brightness|cycle-effect|toggle-numpad|toggle-music|command
    Set {
        #[arg(value_parser = ["rog", "fan", "aura"])]
        key: String,
        #[arg(value_parser = parse_key_action)]
        action: KeyAction,
        /// Shell command for the `command` action
        #[arg(long)]
        command: Option<String>,
    },
}

fn parse_mode_choice(s: &str) -> Result<ModeChoice, String> {
    serde_json::from_value(serde_json::Value::String(s.to_string())).map_err(|_| "expected quiet, balanced, performance or manual".to_string())
}

fn parse_key_action(s: &str) -> Result<KeyAction, String> {
    serde_json::from_value(serde_json::json!(s.replace('-', "_")))
        .map_err(|_| format!("unknown action {s:?} (none|open-window|cycle-mode|cycle-brightness|cycle-effect|toggle-numpad|toggle-music|command)"))
}

#[derive(Subcommand)]
enum KeystoneCmd {
    /// Turn all Keystone actions (and the animation) on
    On,
    /// Turn all Keystone actions (and the animation) off
    Off,
    /// Change what happens on insert or remove; unspecified options keep their value
    Set {
        #[arg(value_parser = ["insert", "remove"])]
        on: String,
        /// quiet|balanced|performance|manual, or none
        #[arg(long)]
        mode: Option<String>,
        /// unchanged|music|previous (remove only)|an effect such as rainbow-wave
        #[arg(long)]
        light: Option<String>,
        /// Shell command to run ("" for none)
        #[arg(long)]
        command: Option<String>,
        /// Lock the screen (remove only)
        #[arg(long)]
        lock: Option<bool>,
    },
    /// Play the Keystone animation on insert
    Animation {
        #[arg(value_parser = ["on", "off"])]
        state: String,
    },
}

#[derive(Subcommand)]
enum MusicAction {
    On,
    Off,
    Toggle,
    /// Change settings; unspecified ones keep their value
    Set {
        #[arg(long, value_parser = ["spectrum", "pulse", "scar-show", "scar_show"])]
        style: Option<String>,
        #[arg(long, value_parser = ["gradient", "rainbow", "single"])]
        scheme: Option<String>,
        /// Colour 1 (bottom of the bars / quiet), RRGGBB
        #[arg(long, value_parser = parse_colour)]
        color1: Option<[u8; 3]>,
        /// Colour 2 (top of the bars / loud), RRGGBB
        #[arg(long, value_parser = parse_colour)]
        color2: Option<[u8; 3]>,
        /// 1–10: how much of the music lights up
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..=10))]
        sensitivity: Option<u8>,
        /// Scar Show: how sharply the bass must come back for a drop, 4–16 dB
        #[arg(long)]
        drop_jump: Option<f32>,
        /// Scar Show: how far the bass must dip for a breakdown, 4–14 dB
        #[arg(long)]
        breakdown_dip: Option<f32>,
        /// Scar Show: how fast the level must climb for a build, 0.4–3 dB per 2 s
        #[arg(long)]
        build_rise: Option<f32>,
        /// Scar Show: how long before the section changes, 0.3–3 s
        #[arg(long)]
        hold: Option<f32>,
    },
}

#[derive(Subcommand)]
enum KbdAction {
    /// Dim the keyboard (remembers the current level)
    Idle,
    /// Restore the level from before `idle`
    Resume,
}

/// A config number to one decimal: f32 settings come back over JSON widened (0.8 → 0.800000011920929).
fn one_decimal(v: &serde_json::Value) -> String { v.as_f64().map(|f| format!("{f:.1}")).unwrap_or_else(|| "-".into()) }

fn parse_colour(s: &str) -> Result<[u8; 3], String> {
    let h = s.trim_start_matches('#');
    if h.len() != 6 { return Err(format!("colour must be RRGGBB, got {s:?}")); }
    let byte = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).map_err(|_| format!("colour must be RRGGBB, got {s:?}"));
    Ok([byte(0)?, byte(2)?, byte(4)?])
}

fn parse_level(s: &str) -> Result<u8, String> {
    match s {
        "off" => Ok(0), "low" => Ok(1), "med" => Ok(2), "high" => Ok(3),
        n => n.parse().ok().filter(|v| *v <= 3).ok_or_else(|| format!("brightness must be off|low|med|high or 0-3, got {s:?}")),
    }
}

/// An asusd effect, or music lighting.
#[derive(Clone, Copy, Debug, PartialEq)]
enum EffectArg { Aura(AuraMode), Music }

fn parse_aura_mode(s: &str) -> Result<EffectArg, String> {
    if s == "music" { return Ok(EffectArg::Music); }
    serde_json::from_value(serde_json::json!(s.replace('-', "_"))).map(EffectArg::Aura)
        .map_err(|_| format!("unknown effect {s:?} (static, breathe, rainbow-cycle, rainbow-wave, star, rain, highlight, laser, ripple, pulse, comet, flash, music)"))
}

#[derive(Subcommand)]
enum UvAction {
    /// Re-check whether the BIOS allows undervolting
    Probe,
}

#[derive(Subcommand)]
enum GpuAction {
    /// Processes keeping the dGPU awake
    Users,
    /// Show what switching to a mode would do, without doing it
    Plan {
        #[arg(value_parser = parse_gpu_mode)]
        mode: GpuMode,
    },
    /// Switch GPU mode (integrated|hybrid|ultimate); a reboot finishes it
    Set {
        #[arg(value_parser = parse_gpu_mode)]
        mode: GpuMode,
    },
}

fn parse_gpu_mode(s: &str) -> Result<GpuMode, String> {
    match s {
        "integrated" | "eco" => Ok(GpuMode::Integrated),
        "hybrid" | "standard" => Ok(GpuMode::Hybrid),
        "ultimate" => Ok(GpuMode::AsusMuxDgpu),
        _ => Err(format!("unknown GPU mode {s:?} (integrated|hybrid|ultimate)")),
    }
}

fn describe_step(step: &GpuStep) -> String {
    match step {
        GpuStep::OmarchyToggle { to } => format!("run Omarchy's GPU toggle to {to:?} (it asks to confirm, then reboots)"),
        GpuStep::Supergfx { to } => format!("supergfxd switches to {to:?}; reboot to finish"),
        GpuStep::FirstOfTwo { first, then } => format!("two steps: 1) {} 2) after reboot, switch to {then:?}", describe_step(first)),
    }
}

fn read_timeout(req: &Request) -> std::time::Duration {
    std::time::Duration::from_secs(match req {
        Request::Takeover | Request::Handback => 180,
        Request::SetGpuMode { .. } | Request::PlanGpuMode { .. } => 60,
        _ => 10,
    })
}

fn connect() -> anyhow::Result<UnixStream> {
    let p = socket_path();
    UnixStream::connect(&p).with_context(|| format!("armouryd not running ({})", p.display()))
}

fn call(req: &Request) -> anyhow::Result<serde_json::Value> {
    let mut s = connect()?;
    s.set_read_timeout(Some(read_timeout(req)))?;
    writeln!(s, "{}", serde_json::to_string(req)?)?;
    let mut line = String::new();
    BufReader::new(s).read_line(&mut line).context("no answer from armouryd")?;
    let r: Response = serde_json::from_str(&line).context("bad response from armouryd")?;
    if !r.ok { bail!("{}", r.error.unwrap_or_default()); }
    Ok(r.data.unwrap_or_default())
}

fn summary(s: &Snapshot) -> String {
    let opt = |v: Option<String>| v.unwrap_or_else(|| "-".into());
    let control = match s.control { ControlMode::Observe => "observe", ControlMode::Active => "active" };
    let gpu = match (s.gpu.mode, s.gpu.effective_mode()) {
        (Some(m), _) => format!("{m:?}"),
        (None, Some(m)) => format!("{m:?} (sysfs)"),
        (None, None) => "-".into(),
    };
    let pending = s.gpu.pending.map(|m| format!(" → {m:?} after reboot")).unwrap_or_default();
    let keystone = match s.keystone { Some(true) => "inserted", Some(false) => "removed", None => "-" };
    let battery = match (s.battery.capacity, s.battery.charge_limit) {
        (Some(c), Some(l)) => format!("{c}% (limit {l}%)"),
        (Some(c), None) => format!("{c}%"),
        _ => "-".into(),
    };
    let perf = {
        let p = &s.perf;
        let mut parts = vec![p.profile.map(|m| m.sysfs().to_string()).unwrap_or_else(|| "-".into())];
        if let Some(t) = p.cpu_temp_c { parts.push(format!("CPU {t:.0}°C")); }
        if let (Some(c), Some(g)) = (p.cpu_fan_rpm, p.gpu_fan_rpm) { parts.push(format!("fans {c}/{g} rpm")); }
        if let Some(w) = p.power_draw_w { parts.push(format!("{w:.1} W")); }
        parts.join(" · ")
    };
    let dgpu = match (s.gpu.dgpu_active, &s.gpu.nvidia) {
        (Some(true), Some(n)) => {
            let users = s.gpu.users.len();
            let mut line = format!("active · {}/{} MHz · {}°C · {:.1} W", n.core_mhz, n.mem_mhz, n.temp_c, n.power_w);
            if n.core_offset != 0 { line.push_str(&format!(" · offset {:+}", n.core_offset)); }
            line.push_str(&format!(" · {users} user{}", if users == 1 { "" } else { "s" }));
            line
        }
        (Some(true), None) => "active".into(),
        (Some(false), _) => "suspended".into(),
        (None, _) => "-".into(),
    };
    let uv = match s.perf.undervolt { Some(u) if u.unlocked => "unlocked", Some(_) => "locked", None => "-" };
    format!(
        "Model      {}\nControl    {control}\nProfile    {}\nMode       {perf}\nUndervolt  {uv}\nGPU        {gpu}{pending}\ndGPU       {dgpu}\nKeystone   {keystone}\nBattery    {battery}\nasusd      {}\nG-Helper   {}\n",
        opt(s.model.clone()),
        opt(s.platform_profile.clone()),
        if s.asusd_running { "running" } else { "stopped" },
        if s.ghelper_running { "running" } else { "stopped" },
    )
}

fn run(cli: Cli) -> anyhow::Result<()> {
    match cli.cmd {
        Cmd::Status { json } => {
            let v = call(&Request::Status)?;
            if json { println!("{v}"); } else { print!("{}", summary(&serde_json::from_value(v)?)); }
        }
        Cmd::Ping => println!("{}", call(&Request::Ping)?),
        Cmd::Takeover => { call(&Request::Takeover)?; println!("armouryd active: G-Helper stopped, asusd running"); }
        Cmd::Handback => { call(&Request::Handback)?; println!("armouryd observing: asusd stopped, G-Helper running"); }
        Cmd::Watch => {
            let mut s = connect()?;
            writeln!(s, "{}", serde_json::to_string(&Request::Subscribe)?)?;
            for line in BufReader::new(s).lines().skip(1) { println!("{}", line?); }
        }
        Cmd::Battery { action: None } => {
            let s: Snapshot = serde_json::from_value(call(&Request::Status)?)?;
            print!("{}", battery_lines(&s));
        }
        Cmd::Battery { action: Some(BatteryAction::Limit { percent }) } => { call(&Request::SetChargeLimit { percent })?; }
        Cmd::Battery { action: Some(BatteryAction::Oneshot) } => { call(&Request::OneShotCharge)?; println!("charging to 100% once"); }
        Cmd::Display { action: None } => {
            let s: Snapshot = serde_json::from_value(call(&Request::Status)?)?;
            for d in &s.display {
                let rates: Vec<String> = d.rates.iter().map(|r| format!("{}", r.round())).collect();
                println!("{}  {}x{} @ {:.0} Hz (available {} Hz), scale {}", d.output, d.width, d.height, d.refresh_hz, rates.join("/"), d.scale);
            }
            let on = |v: Option<bool>| match v { Some(true) => "on", Some(false) => "off", None => "-" };
            println!("Overdrive  {}", on(s.system.panel_od));
        }
        Cmd::Display { action: Some(DisplayAction::Refresh { hz }) } => { call(&Request::SetRefresh { hz })?; }
        Cmd::Display { action: Some(DisplayAction::Od { state }) } => { call(&Request::SetToggle { toggle: Toggle::PanelOd, on: state == "on" })?; }
        Cmd::Display { action: Some(DisplayAction::Gamma { percent }) } => { call(&Request::SetGamma { percent })?; }
        Cmd::Toggle { what, state } => { call(&Request::SetToggle { toggle: what, on: state == "on" })?; }
        Cmd::Sleep { mode } => {
            let mode = if mode == "deep" { SleepMode::Deep } else { SleepMode::S2idle };
            call(&Request::SetSleepMode { mode })?;
        }
        Cmd::Auto { action: AutoAction::Profile { ac, battery } } => { call(&Request::SetSourceProfile { ac, battery })?; }
        Cmd::Auto { action: AutoAction::Refresh { ac, battery } } => { call(&Request::SetSourceRefresh { ac, battery })?; }
        Cmd::Light { action: None } => {
            let s: Snapshot = serde_json::from_value(call(&Request::Status)?)?;
            let names = ["off", "low", "med", "high"];
            let level = s.lighting.brightness.and_then(|b| names.get(b as usize).copied()).unwrap_or("-");
            let source = match s.lighting.on_ac { Some(true) => "on AC", Some(false) => "on battery", None => "" };
            println!("Brightness {level} ({source})");
            match call(&Request::Lighting).and_then(|v| Ok(serde_json::from_value::<LightingInfo>(v)?)) {
                Ok(info) => {
                    if let Some(e) = info.effect {
                        let hex = |c: [u8; 3]| format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
                        println!("Effect     {:?} {} {} {:?} {:?}", e.mode, hex(e.colour1), hex(e.colour2), e.speed, e.direction);
                    }
                    for z in info.zones {
                        let on = |b: bool| if b { "on " } else { "off" };
                        println!("Zone       {:<9} boot {} awake {} sleep {} shutdown {}", format!("{:?}", z.zone), on(z.boot), on(z.awake), on(z.sleep), on(z.shutdown));
                    }
                }
                Err(e) => println!("(effects and zones need asusd: {e:#})"),
            }
        }
        Cmd::Light { action: Some(LightAction::Brightness { level }) } => { call(&Request::SetBrightness { level })?; }
        Cmd::Light { action: Some(LightAction::Effect { mode: EffectArg::Music, .. }) } => { call(&Request::SetMusic { on: true })?; }
        Cmd::Light { action: Some(LightAction::Effect { mode: EffectArg::Aura(mode), color, color2, speed, direction }) } => {
            let effect = AuraEffect {
                mode, colour1: color, colour2: color2,
                speed: serde_json::from_value(serde_json::json!(speed))?,
                direction: serde_json::from_value(serde_json::json!(direction))?,
            };
            call(&Request::SetEffect { effect })?;
        }
        Cmd::Light { action: Some(LightAction::Zone { zone, boot, awake, sleep, shutdown }) } => {
            let zone = match zone.as_str() {
                "keyboard" => AuraZone::Keyboard, "lightbar" => AuraZone::Lightbar, "logo" => AuraZone::Logo,
                "lid" => AuraZone::Lid, _ => AuraZone::RearGlow,
            };
            let info: LightingInfo = serde_json::from_value(call(&Request::Lighting)?)?;
            let cur = info.zones.iter().find(|z| z.zone == zone).copied()
                .unwrap_or(ZonePower { zone, boot: false, awake: false, sleep: false, shutdown: false });
            let pick = |v: Option<String>, d: bool| v.map_or(d, |s| s == "on");
            let z = ZonePower { zone, boot: pick(boot, cur.boot), awake: pick(awake, cur.awake), sleep: pick(sleep, cur.sleep), shutdown: pick(shutdown, cur.shutdown) };
            call(&Request::SetZonePower { zone: z })?;
        }
        Cmd::Keys { action: None } => {
            let v = call(&Request::Keys)?;
            let show = |k: &str| {
                let a = v[k].as_str().unwrap_or("-").replace('_', "-");
                match v[format!("{k}_command")].as_str() { Some(c) if a == "command" => format!("command: {c}"), _ => a }
            };
            println!("ROG key    {}\nFn+F4      {}\nFn+F5      {}", show("rog"), show("aura"), show("fan"));
        }
        Cmd::Keys { action: Some(KeysAction::Set { key, action, command }) } => {
            let key = match key.as_str() { "rog" => HotKey::Rog, "aura" => HotKey::Aura, _ => HotKey::Fan };
            call(&Request::SetKeyBinding { key, action, command })?;
        }
        Cmd::Kbd { action: KbdAction::Idle } => { call(&Request::KbdIdle)?; }
        Cmd::Kbd { action: KbdAction::Resume } => { call(&Request::KbdResume)?; }
        Cmd::Undervolt { action: UvAction::Probe } => {
            let v = call(&Request::ProbeUndervolt)?;
            println!("{}", if v["unlocked"] == true { "unlocked" } else { "locked" });
        }
        Cmd::Gpu { action: GpuAction::Plan { mode } } => {
            let step: GpuStep = serde_json::from_value(call(&Request::PlanGpuMode { mode })?)?;
            println!("{}", describe_step(&step));
        }
        Cmd::Gpu { action: GpuAction::Set { mode } } => {
            if mode == GpuMode::Integrated {
                let s: Snapshot = serde_json::from_value(call(&Request::Status)?)?;
                if !s.gpu.users.is_empty() {
                    let names: Vec<String> = s.gpu.users.iter().map(|u| u.name.clone()).collect();
                    eprintln!("note: these processes use the dGPU and will lose it: {}", names.join(", "));
                }
            }
            let r: GpuSwitchResult = serde_json::from_value(call(&Request::SetGpuMode { mode })?)?;
            println!("{}", r.message);
        }
        Cmd::Gpu { action: GpuAction::Users } => {
            let s: Snapshot = serde_json::from_value(call(&Request::Status)?)?;
            match s.gpu.dgpu_active {
                Some(true) if s.gpu.users.is_empty() => println!("dGPU awake, no user processes"),
                Some(true) => for u in s.gpu.users { println!("{:>7}  {}", u.pid, u.name) },
                Some(false) => println!("dGPU suspended (nothing is using it)"),
                None => println!("no NVIDIA dGPU"),
            }
        }
        Cmd::Profile { action } => {
            let req = match action {
                None => Request::Status,
                Some(ProfileAction::Set { profile }) => Request::SetProfile { profile },
                Some(ProfileAction::Next) => Request::NextProfile,
            };
            let s: Snapshot = serde_json::from_value(call(&req)?)?;
            println!("{}", s.perf.mode.map(|m| m.label()).unwrap_or("-"));
        }
        Cmd::Numpad { state: None } => {
            let s: Snapshot = serde_json::from_value(call(&Request::Status)?)?;
            println!("{}", serde_json::to_value(s.system.numpad)?.as_str().unwrap_or("-"));
        }
        Cmd::Numpad { state: Some(st) } => { call(&Request::SetNumpad { on: st == "on" })?; }
        Cmd::Music { action: None } => {
            let s: Snapshot = serde_json::from_value(call(&Request::Status)?)?;
            let cfg = call(&Request::Config)?;
            let m = &cfg["music"];
            let hex = |v: &serde_json::Value| v.as_array().map(|a| a.iter().map(|b| format!("{:02x}", b.as_u64().unwrap_or(0))).collect::<String>()).unwrap_or_default();
            println!("State       {}", serde_json::to_value(s.lighting.music)?.as_str().unwrap_or("-"));
            if let Some(e) = s.lighting.music_error { println!("Error       {e}"); }
            println!("Style       {}", m["style"].as_str().unwrap_or("-"));
            println!("Scheme      {}", m["scheme"].as_str().unwrap_or("-"));
            println!("Colours     {} {}", hex(&m["colour1"]), hex(&m["colour2"]));
            println!("Sensitivity {}", m["sensitivity"]);
            if m["style"] == "scar_show" {
                println!("Drop jump   {} dB", one_decimal(&m["drop_jump_db"]));
                println!("Bass dip    {} dB", one_decimal(&m["breakdown_dip_db"]));
                println!("Build rise  {} dB per 2 s", one_decimal(&m["build_rise_db"]));
                println!("Hold        {} s", one_decimal(&m["section_hold_s"]));
            }
        }
        Cmd::Music { action: Some(MusicAction::On) } => { call(&Request::SetMusic { on: true })?; }
        Cmd::Music { action: Some(MusicAction::Off) } => { call(&Request::SetMusic { on: false })?; }
        Cmd::Music { action: Some(MusicAction::Toggle) } => {
            let s: Snapshot = serde_json::from_value(call(&Request::Status)?)?;
            call(&Request::SetMusic { on: s.lighting.music != armoury_proto::MusicState::On })?;
        }
        Cmd::Music { action: Some(MusicAction::Set { style, scheme, color1, color2, sensitivity, drop_jump, breakdown_dip, build_rise, hold }) } => {
            let enm = |v: Option<String>| v.map(|s| serde_json::Value::String(s.replace('-', "_")));
            call(&Request::SetMusicConfig {
                style: enm(style).map(serde_json::from_value).transpose()?,
                scheme: enm(scheme).map(serde_json::from_value).transpose()?,
                colour1: color1, colour2: color2, sensitivity,
                drop_jump_db: drop_jump, breakdown_dip_db: breakdown_dip, build_rise_db: build_rise, section_hold_s: hold,
            })?;
        }
        Cmd::Keystone { action: None } => {
            let s: Snapshot = serde_json::from_value(call(&Request::Status)?)?;
            let k = call(&Request::Config)?["keystone"].clone();
            println!("Keystone   {}", match s.keystone { Some(true) => "inserted", Some(false) => "removed", None => "-" });
            println!("Actions    {}", if k["enabled"].as_bool().unwrap_or(true) { "on" } else { "off" });
            println!("Animation  {}", if k["animation"].as_bool().unwrap_or(true) { "on" } else { "off" });
            for ev in ["insert", "remove"] {
                let a: KeystoneAction = serde_json::from_value(k[ev].clone()).unwrap_or_default();
                let mut parts = vec![format!("mode {}", a.mode.map(|m| m.label().to_string()).unwrap_or("unchanged".into())),
                                     format!("lighting {}", serde_json::to_value(a.light)?.as_str().unwrap_or("-").replace('_', "-"))];
                if let Some(c) = &a.command { parts.push(format!("command {c:?}")); }
                if a.lock { parts.push("lock".into()); }
                println!("On {ev:<7} {}", parts.join(", "));
            }
        }
        Cmd::Keystone { action: Some(KeystoneCmd::On) } => { call(&Request::SetKeystoneEnabled { on: true })?; }
        Cmd::Keystone { action: Some(KeystoneCmd::Off) } => { call(&Request::SetKeystoneEnabled { on: false })?; }
        Cmd::Keystone { action: Some(KeystoneCmd::Animation { state }) } => { call(&Request::SetKeystoneAnimation { on: state == "on" })?; }
        Cmd::Keystone { action: Some(KeystoneCmd::Set { on, mode, light, command, lock }) } => {
            let event = if on == "insert" { KeystoneEvent::Insert } else { KeystoneEvent::Remove };
            let mut a: KeystoneAction = serde_json::from_value(call(&Request::Config)?["keystone"][on.as_str()].clone()).unwrap_or_default();
            if let Some(m) = mode { a.mode = if m == "none" { None } else { Some(parse_mode_choice(&m).map_err(anyhow::Error::msg)?) }; }
            if let Some(l) = light {
                a.light = serde_json::from_value(serde_json::json!(l.replace('-', "_")))
                    .map_err(|_| anyhow::anyhow!("unknown lighting {l:?} (unchanged, music, previous, or an effect)"))?;
            }
            if let Some(c) = command { a.command = (!c.trim().is_empty()).then_some(c); }
            if let Some(l) = lock { a.lock = l; }
            call(&Request::SetKeystoneAction { event, action: a })?;
        }
        Cmd::Manual { action } => {
            let req = match action {
                None => Request::ManualProfiles,
                Some(ManualAction::Activate { name }) => Request::ActivateManualProfile { name },
            };
            let v: ManualView = serde_json::from_value(call(&req)?)?;
            if v.profiles.is_empty() { println!("no manual profiles yet (the first is created when you switch to Manual)"); }
            for p in v.profiles {
                let mark = if v.active.as_deref() == Some(p.name.as_str()) { if v.enabled { "* " } else { "- " } } else { "  " };
                println!("{mark}{} (on {})", p.name, ModeChoice::from(p.base).label());
            }
        }
    }
    Ok(())
}

fn main() {
    if let Err(e) = run(Cli::parse()) {
        eprintln!("armoury: {e:#}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_decimal_rounds_widened_floats() {
        assert_eq!(one_decimal(&serde_json::json!(0.800000011920929)), "0.8");
        assert_eq!(one_decimal(&serde_json::json!(9.0)), "9.0");
        assert_eq!(one_decimal(&serde_json::json!(null)), "-");
    }

    #[test]
    fn summary_formats_key_fields() {
        let mut s = Snapshot::default();
        s.model = Some("ROG Strix G533ZW_G533ZW".into());
        s.keystone = Some(true);
        s.gpu.mode = Some(armoury_proto::GpuMode::Hybrid);
        s.battery.capacity = Some(80);
        s.battery.charge_limit = Some(80);
        let out = summary(&s);
        assert!(out.contains("Model      ROG Strix G533ZW_G533ZW"));
        assert!(out.contains("Control    observe"));
        assert!(out.contains("GPU        Hybrid"));
        assert!(out.contains("Keystone   inserted"));
        assert!(out.contains("Battery    80% (limit 80%)"));
    }

    #[test]
    fn summary_deduces_gpu_mode_from_sysfs() {
        let mut s = Snapshot::default();
        s.gpu.mux = Some(1);
        s.gpu.dgpu_disable = Some(0);
        assert!(summary(&s).contains("GPU        Hybrid (sysfs)"));
    }

    #[test]
    fn read_timeouts() {
        assert_eq!(read_timeout(&Request::Status), std::time::Duration::from_secs(10));
        assert_eq!(read_timeout(&Request::Takeover), std::time::Duration::from_secs(180));
        assert_eq!(read_timeout(&Request::SetGpuMode { mode: armoury_proto::GpuMode::Hybrid }), std::time::Duration::from_secs(60));
    }

    #[test]
    fn summary_has_perf_line() {
        let mut s = Snapshot::default();
        s.perf.profile = Some(armoury_proto::Profile::Performance);
        s.perf.cpu_temp_c = Some(72.0);
        s.perf.cpu_fan_rpm = Some(3300);
        s.perf.gpu_fan_rpm = Some(5200);
        s.perf.power_draw_w = Some(18.25);
        assert!(summary(&s).contains("Mode       performance · CPU 72°C · fans 3300/5200 rpm · 18.2 W"), "{}", summary(&s));
    }

    #[test]
    fn summary_gpu_and_undervolt_lines() {
        let mut s = Snapshot::default();
        s.gpu.dgpu_active = Some(false);
        s.perf.undervolt = Some(armoury_proto::UndervoltState { unlocked: false });
        let out = summary(&s);
        assert!(out.contains("dGPU       suspended"), "{out}");
        assert!(out.contains("Undervolt  locked"), "{out}");
        s.gpu.dgpu_active = Some(true);
        s.gpu.nvidia = Some(armoury_proto::NvStatus { core_mhz: 1500, mem_mhz: 7000, temp_c: 62, power_w: 35.2, pstate: "Zero".into(), core_offset: 50, ..Default::default() });
        s.gpu.users = vec![armoury_proto::GpuUser { pid: 1, name: "a".into() }];
        assert!(summary(&s).contains("dGPU       active · 1500/7000 MHz · 62°C · 35.2 W · offset +50 · 1 user"), "{}", summary(&s));
    }

    #[test]
    fn gpu_mode_names() {
        assert_eq!(parse_gpu_mode("ultimate"), Ok(armoury_proto::GpuMode::AsusMuxDgpu));
        assert_eq!(parse_gpu_mode("integrated"), Ok(armoury_proto::GpuMode::Integrated));
        assert_eq!(parse_gpu_mode("hybrid"), Ok(armoury_proto::GpuMode::Hybrid));
        assert!(parse_gpu_mode("vfio").is_err());
    }

    #[test]
    fn lighting_parsers() {
        assert_eq!(parse_colour("ff0080"), Ok([255, 0, 128]));
        assert_eq!(parse_colour("#00FF00"), Ok([0, 255, 0]));
        assert!(parse_colour("fff").is_err());
        assert_eq!(parse_level("off"), Ok(0));
        assert_eq!(parse_level("high"), Ok(3));
        assert_eq!(parse_level("2"), Ok(2));
        assert!(parse_level("4").is_err());
        assert_eq!(parse_aura_mode("rainbow-wave"), Ok(EffectArg::Aura(armoury_proto::AuraMode::RainbowWave)));
        assert!(parse_aura_mode("disco").is_err());
    }

    #[test]
    fn battery_summary_line() {
        let mut s = Snapshot::default();
        s.battery_info = armoury_proto::BatteryInfo { capacity: Some(79), health_pct: Some(71.3), design_wh: Some(90.0), full_wh: Some(64.1), charge_limit: Some(80), status: Some("Not charging".into()), ..Default::default() };
        assert!(battery_lines(&s).contains("Health     71% (64.1 of 90.0 Wh)"), "{}", battery_lines(&s));
    }

    #[test]
    fn toggle_names() {
        assert_eq!(parse_toggle("touchpad"), Ok(armoury_proto::Toggle::Touchpad));
        assert_eq!(parse_toggle("od"), Ok(armoury_proto::Toggle::PanelOd));
        assert_eq!(parse_toggle("bootsound"), Ok(armoury_proto::Toggle::BootSound));
        assert!(parse_toggle("camera").is_err());
    }

    #[test]
    fn key_action_names() {
        assert_eq!(parse_key_action("cycle-mode"), Ok(armoury_proto::KeyAction::CycleMode));
        assert_eq!(parse_key_action("open-window"), Ok(armoury_proto::KeyAction::OpenWindow));
        assert!(parse_key_action("reboot").is_err());
        assert_eq!(parse_key_action("toggle-music"), Ok(armoury_proto::KeyAction::ToggleMusic));
        assert_eq!(parse_aura_mode("music"), Ok(EffectArg::Music));
        assert_eq!(parse_aura_mode("rainbow-wave"), Ok(EffectArg::Aura(AuraMode::RainbowWave)));
    }
}
