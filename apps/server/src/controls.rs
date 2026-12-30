//! Interactive swiper values: output volume and display brightness.
//!
//! The wire only carries a bounded 0–100 target value. Platform commands are
//! built here without shell interpolation; failures are mapped to short,
//! user-facing messages and never include raw OS output.

use std::{process::Stdio, sync::Arc, time::Duration};

use streamdeck_input::{InputWorker, KeyChord, MacroOp};
use streamdeck_protocol::SwiperTarget;
use tokio::process::Command;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

/// Upper bound for one platform control command.
const CONTROL_TIMEOUT: Duration = Duration::from_secs(8);

/// A safe swiper-control failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlError {
    /// The target is not controllable on this server platform.
    Unsupported,
    /// The OS command failed or timed out.
    Failed(&'static str),
}

impl ControlError {
    /// Short, user-presentable message (no raw OS output).
    #[must_use]
    pub const fn message(self) -> &'static str {
        match self {
            Self::Unsupported => "this swiper target is not supported on this PC",
            Self::Failed(message) => message,
        }
    }
}

/// Whether a slider value is in the supported 0–100 range.
#[must_use]
pub const fn valid_value(value: u8) -> bool {
    value <= 100
}

/// Quantize a 0–100 percentage into `levels + 1` discrete steps.
#[must_use]
pub fn quantize_steps(value: u8, levels: u16) -> u8 {
    if levels == 0 {
        return 0;
    }
    let value = u16::from(value.min(100));
    u8::try_from((value * levels + 50) / 100).unwrap_or(0)
}

/// Apply one swiper value on the server machine.
///
/// # Errors
///
/// Returns [`ControlError`] for invalid values, unsupported targets, or a
/// failed/timed-out platform command.
pub async fn set_control(
    target: SwiperTarget,
    value: u8,
    input_worker: Option<&Arc<InputWorker>>,
) -> Result<(), ControlError> {
    if !valid_value(value) {
        return Err(ControlError::Failed(
            "swiper value must be between 0 and 100",
        ));
    }
    set_target(target, value, input_worker).await
}

#[cfg(any(target_os = "macos", target_os = "windows", test))]
use std::sync::atomic::{AtomicU8, Ordering};

// macOS brightness has 16 key-press levels. Track the last slider-quantized
// level so incremental key presses follow the user's drag.
#[cfg(any(target_os = "macos", test))]
static MAC_BRIGHTNESS_LEVEL: AtomicU8 = AtomicU8::new(8);

// Windows volume media keys step in 2% increments (50 levels).
#[cfg(any(target_os = "windows", test))]
static WINDOWS_VOLUME_LEVEL: AtomicU8 = AtomicU8::new(25);

#[cfg(target_os = "macos")]
async fn set_target(
    target: SwiperTarget,
    value: u8,
    input_worker: Option<&Arc<InputWorker>>,
) -> Result<(), ControlError> {
    match target {
        SwiperTarget::Volume => set_macos_volume(value, input_worker).await,
        SwiperTarget::Brightness => set_macos_brightness(value).await,
    }
}

#[cfg(target_os = "macos")]
async fn set_macos_volume(
    value: u8,
    input_worker: Option<&Arc<InputWorker>>,
) -> Result<(), ControlError> {
    let target = value.min(100);
    if let Some(worker) = input_worker {
        // `set volume` is silent. Pre-set just above the previous 16-step volume
        // level, then send one real SystemDefined volume key through enigo: that
        // native key press makes macOS present its volume HUD. Afterwards
        // re-apply the exact slider level; the HUD stays visible for its normal
        // one-second lifetime while the stored volume matches the slider.
        let (preset, up) = macos_volume_preset(target);
        let preset_script = format!("set volume output volume {preset} output muted false");
        if run_command(
            "/usr/bin/osascript",
            &["-e".to_owned(), preset_script],
            "could not change the volume",
        )
        .await
        .is_ok()
        {
            if send_macos_volume_key(worker, up).await.is_ok() {
                // Try to keep the exact slider value after the native key has
                // summoned the HUD.
                let exact = format!("set volume output volume {target} output muted false");
                return run_command(
                    "/usr/bin/osascript",
                    &["-e".to_owned(), exact],
                    "could not change the volume",
                )
                .await;
            }
        }
    }

    // Exact, silent fallback when no input worker/media key is available.
    let fallback = format!("set volume output volume {target} output muted false");
    run_command(
        "/usr/bin/osascript",
        &["-e".to_owned(), fallback],
        "could not change the volume",
    )
    .await
}

/// Pre-set level and direction for a single native volume key tap landing on
/// the 16-step volume grid nearest to `target`.
#[cfg(any(target_os = "macos", test))]
#[must_use]
pub fn macos_volume_preset(target: u8) -> (f64, bool) {
    let target = target.min(100);
    let steps = ((f64::from(target) / 6.25).round() as u8).min(16);
    if steps == 0 {
        (9.375, false)
    } else {
        (f64::from(steps - 1) * 6.25 + 3.125, true)
    }
}

#[cfg(target_os = "macos")]
async fn send_macos_volume_key(worker: &Arc<InputWorker>, up: bool) -> Result<(), ControlError> {
    let chord = KeyChord::parse(if up { "volumeup" } else { "volumedown" })
        .map_err(|_| ControlError::Failed("could not change the volume"))?;
    let ops = [MacroOp::KeyTap {
        key: chord,
        delay_ms: 20,
    }];
    worker
        .execute(&ops, &CancellationToken::new())
        .await
        .map_err(|error| {
            tracing::warn!(%error, "native volume key could not be sent");
            ControlError::Failed("could not change the volume")
        })
}

#[cfg(target_os = "macos")]
async fn set_macos_brightness(value: u8) -> Result<(), ControlError> {
    let desired = quantize_steps(value, 16);
    let current = MAC_BRIGHTNESS_LEVEL.load(Ordering::Relaxed).min(16);
    if desired == current {
        return Ok(());
    }
    let (key_code, count) = if desired > current {
        (144, desired - current)
    } else {
        (145, current - desired)
    };
    let script = format!(
        "tell application \"System Events\"\nrepeat {count} times\nkey code {key_code}\nend repeat\nend tell"
    );
    run_command(
        "/usr/bin/osascript",
        &["-e".to_owned(), script],
        "could not change the display brightness",
    )
    .await?;
    MAC_BRIGHTNESS_LEVEL.store(desired, Ordering::Relaxed);
    Ok(())
}

#[cfg(target_os = "windows")]
async fn set_target(
    target: SwiperTarget,
    value: u8,
    _input_worker: Option<&Arc<InputWorker>>,
) -> Result<(), ControlError> {
    match target {
        SwiperTarget::Volume => set_windows_volume(value).await,
        SwiperTarget::Brightness => set_windows_brightness(value).await,
    }
}

#[cfg(target_os = "windows")]
async fn set_windows_brightness(value: u8) -> Result<(), ControlError> {
    let script = format!(
        "$b=[Math]::Max(0,[Math]::Min(100,{value})); Get-WmiObject -Namespace root/WMI -Class WmiMonitorBrightnessMethods -ErrorAction SilentlyContinue | ForEach-Object {{ $null=$_.WmiSetBrightness(1,$b) }}"
    );
    run_command(
        "powershell.exe",
        &[
            "-NoProfile".to_owned(),
            "-NonInteractive".to_owned(),
            "-WindowStyle".to_owned(),
            "Hidden".to_owned(),
            "-Command".to_owned(),
            script,
        ],
        "could not change the display brightness",
    )
    .await
}

#[cfg(target_os = "windows")]
async fn set_windows_volume(value: u8) -> Result<(), ControlError> {
    let desired = quantize_steps(value, 50);
    let current = WINDOWS_VOLUME_LEVEL.load(Ordering::Relaxed).min(50);
    if desired == current {
        return Ok(());
    }
    let (virtual_key, count) = if desired > current {
        (0xAF_u8, desired - current)
    } else {
        (0xAE_u8, current - desired)
    };
    let script = format!(
        r#"$src = @'
using System;
using System.Runtime.InteropServices;
public static class StreamDeckVolume {{
  [DllImport("user32.dll")]
  private static extern void keybd_event(byte bVk, byte bScan, uint dwFlags, UIntPtr dwExtraInfo);
  public static void Tap(byte key, int count) {{
    for (int i = 0; i < count; i++) {{
      keybd_event(key, 0, 0, UIntPtr.Zero);
      keybd_event(key, 0, 2, UIntPtr.Zero);
      System.Threading.Thread.Sleep(12);
    }}
  }}
}}
'@
Add-Type -TypeDefinition $src
[StreamDeckVolume]::Tap({virtual_key}, {count})"#
    );
    run_command(
        "powershell.exe",
        &[
            "-NoProfile".to_owned(),
            "-NonInteractive".to_owned(),
            "-WindowStyle".to_owned(),
            "Hidden".to_owned(),
            "-Command".to_owned(),
            script,
        ],
        "could not change the volume",
    )
    .await?;
    WINDOWS_VOLUME_LEVEL.store(desired, Ordering::Relaxed);
    Ok(())
}

#[cfg(target_os = "linux")]
async fn set_target(
    target: SwiperTarget,
    value: u8,
    _input_worker: Option<&Arc<InputWorker>>,
) -> Result<(), ControlError> {
    match target {
        SwiperTarget::Volume => {
            let commands: [(&str, Vec<String>); 3] = [
                (
                    "wpctl",
                    vec![
                        "set-volume".to_owned(),
                        "@DEFAULT_AUDIO_SINK@".to_owned(),
                        format!("{}%", value.min(100)),
                    ],
                ),
                (
                    "pactl",
                    vec![
                        "set-sink-volume".to_owned(),
                        "@DEFAULT_SINK@".to_owned(),
                        format!("{}%", value.min(100)),
                    ],
                ),
                (
                    "amixer",
                    vec![
                        "-q".to_owned(),
                        "sset".to_owned(),
                        "Master".to_owned(),
                        format!("{}%", value.min(100)),
                    ],
                ),
            ];
            try_commands(&commands, "could not change the volume").await
        }
        SwiperTarget::Brightness => {
            let value = value.min(100);
            let commands: [(&str, Vec<String>); 3] = [
                ("brightnessctl", vec!["set".to_owned(), format!("{value}%")]),
                ("light", vec!["-S".to_owned(), value.to_string()]),
                ("xbacklight", vec!["-set".to_owned(), value.to_string()]),
            ];
            try_commands(&commands, "could not change the display brightness").await
        }
    }
}

#[cfg(target_os = "linux")]
async fn try_commands(
    commands: &[(&str, Vec<String>)],
    failure: &'static str,
) -> Result<(), ControlError> {
    for (program, args) in commands {
        if run_command(program, args, failure).await.is_ok() {
            return Ok(());
        }
    }
    Err(ControlError::Failed(failure))
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
async fn set_target(
    _target: SwiperTarget,
    _value: u8,
    _input_worker: Option<&Arc<InputWorker>>,
) -> Result<(), ControlError> {
    Err(ControlError::Unsupported)
}

async fn run_command(
    program: &str,
    args: &[String],
    failure: &'static str,
) -> Result<(), ControlError> {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            tracing::warn!(%error, program, "swiper control command could not start");
            return Err(ControlError::Failed(failure));
        }
    };
    match timeout(CONTROL_TIMEOUT, child.wait()).await {
        Ok(Ok(status)) if status.success() => Ok(()),
        Ok(Ok(status)) => {
            tracing::warn!(?status, program, "swiper control command failed");
            Err(ControlError::Failed(failure))
        }
        Ok(Err(error)) => {
            tracing::warn!(%error, program, "swiper control command failed");
            Err(ControlError::Failed(failure))
        }
        Err(_) => {
            let _ = child.kill().await;
            tracing::warn!(program, "swiper control command timed out");
            Err(ControlError::Failed(failure))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_bounded_to_0_100() {
        assert!(valid_value(0));
        assert!(valid_value(100));
        assert!(!valid_value(101));
    }

    #[test]
    fn percentages_quantize_to_platform_steps() {
        assert_eq!(quantize_steps(0, 16), 0);
        assert_eq!(quantize_steps(50, 16), 8);
        assert_eq!(quantize_steps(100, 16), 16);
        assert_eq!(quantize_steps(50, 50), 25);
        assert_eq!(quantize_steps(100, 50), 50);
        assert_eq!(quantize_steps(100, 0), 0);
    }

    #[test]
    fn macos_volume_preset_lands_on_nearest_grid_step() {
        assert_eq!(macos_volume_preset(77), (71.875, true));
        assert_eq!(macos_volume_preset(50), (46.875, true));
        assert_eq!(macos_volume_preset(35), (34.375, true));
        assert_eq!(macos_volume_preset(20), (15.625, true));
        assert_eq!(macos_volume_preset(0), (9.375, false));
        assert_eq!(macos_volume_preset(100), (96.875, true));
        assert_eq!(macos_volume_preset(150), (96.875, true));
    }

    #[tokio::test]
    async fn out_of_range_values_are_rejected_before_running_commands() {
        assert_eq!(
            set_control(SwiperTarget::Volume, 101, None).await,
            Err(ControlError::Failed(
                "swiper value must be between 0 and 100"
            ))
        );
    }
}
