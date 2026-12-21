//! Modal dialogs (pairing prompt, access PIN forms, confirmations) and toasts.

use egui::{Align2, RichText, Vec2};
use streamdeck_protocol::{ClientId, PairingPin};
use streamdeck_server::access::{DeviceApproval, ExpectedPlatform, random_device_pin};
use uuid::Uuid;

use crate::{
    app::ServerApp,
    state::{AddForm, ConfirmAction, Modal, PinForm, RevealedPin, ToastKind},
    theme,
    widgets::{client_platform_from_label, scopes_overlap},
};

/// User decision produced by a form dialog in the current frame.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FormAction {
    None,
    Close,
    Submit,
}

/// Draw every active dialog and the toast stack.
pub(crate) fn show(app: &mut ServerApp, ctx: &egui::Context) {
    if app.pairing.pending_prompt.is_some() {
        pairing_prompt_modal(app, ctx);
    }
    match &app.access.modal {
        Modal::AddDevice => add_device_modal(app, ctx),
        Modal::ChangePin(_) => change_pin_modal(app, ctx),
        Modal::None => {}
    }
    if app.access.confirm.is_some() && matches!(app.access.modal, Modal::None) {
        confirm_modal(app, ctx);
    }
}

fn pairing_prompt_modal(app: &mut ServerApp, ctx: &egui::Context) {
    let mut approve = false;
    let mut deny = false;
    let summary = app
        .pairing
        .pending_prompt
        .as_ref()
        .map(|prompt| prompt.summary.clone())
        .unwrap_or_default();
    egui::Window::new("Pairing request")
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(Vec2::new(500.0, 0.0))
        .show(ctx, |ui| {
            ui.label(
                RichText::new("A device wants to pair")
                    .size(19.0)
                    .strong()
                    .color(theme::AMBER),
            );
            ui.add_space(4.0);
            ui.label(RichText::new(&summary).color(theme::TEXT));
            ui.add_space(8.0);
            ui.label(RichText::new("Approving issues a device token and links this client to the matching access entry. Only approve devices you recognise.").size(12.0).color(theme::MUTED));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Deny").clicked() {
                    deny = true;
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new("✓ Approve").strong().color(theme::BG))
                            .fill(theme::GREEN)
                            .corner_radius(8),
                    )
                    .clicked()
                {
                    approve = true;
                }
            });
        });
    if deny || approve {
        if let Some(prompt) = app.pairing.pending_prompt.take() {
            let answered = if approve {
                prompt.approve()
            } else {
                prompt.deny()
            };
            if answered {
                app.ok_toast(if approve {
                    "Pairing approved"
                } else {
                    "Pairing denied"
                });
            } else {
                app.toast(ToastKind::Info, "That pairing request already timed out");
            }
        }
        app.pairing.prompt_shown_at = None;
    }
}

fn add_device_modal(app: &mut ServerApp, ctx: &egui::Context) {
    let modal_error = app.access.modal_error.clone();
    let mut action = FormAction::None;
    {
        let form = &mut app.access.new_device;
        egui::Window::new("Add device PIN")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(480.0, 0.0))
            .show(ctx, |ui| {
                action = add_device_form(ui, form, modal_error.as_deref());
            });
    }
    match action {
        FormAction::None => {}
        FormAction::Close => {
            app.access.modal = Modal::None;
            app.access.modal_error = None;
        }
        FormAction::Submit => submit_add_device(app),
    }
}

fn add_device_form(
    ui: &mut egui::Ui,
    form: &mut AddForm,
    modal_error: Option<&str>,
) -> FormAction {
    ui.label(
        RichText::new("A new access entry")
            .size(18.0)
            .strong()
            .color(theme::TEXT),
    );
    ui.label(
        RichText::new("Name the device, choose what kind it is and give it a unique 6-digit PIN.")
            .size(12.0)
            .color(theme::MUTED),
    );
    ui.add_space(6.0);
    ui.label("Device name");
    ui.add(
        egui::TextEdit::singleline(&mut form.label)
            .hint_text("My phone")
            .desired_width(f32::INFINITY),
    );
    ui.label("Device type");
    egui::ComboBox::from_id_salt("add_device_platform")
        .selected_text(form.platform.label())
        .show_ui(ui, |ui| {
            for platform in [
                ExpectedPlatform::Any,
                ExpectedPlatform::Phone,
                ExpectedPlatform::Pc,
            ] {
                ui.selectable_value(&mut form.platform, platform, platform.label());
            }
        });
    // Explicit approval controls (cannot derive Eq on checkbox value directly).
    let mut ask = form.approval == DeviceApproval::AskOnPc;
    if ui
        .checkbox(&mut ask, "Ask me on this PC before pairing (recommended)")
        .changed()
    {
        form.approval = if ask {
            DeviceApproval::AskOnPc
        } else {
            DeviceApproval::Auto
        };
    }
    ui.add_space(4.0);
    ui.label("6-digit PIN");
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut form.pin)
                .hint_text("000000")
                .desired_width(130.0)
                .char_limit(6),
        );
        if ui.button("Generate").clicked() {
            form.pin = random_device_pin();
        }
    });
    if let Some(error) = modal_error {
        ui.add_space(4.0);
        ui.label(RichText::new(error).color(theme::RED));
    }
    ui.add_space(2.0);
    ui.label(RichText::new("Setting this PIN logs out matching connected devices (and revokes their tokens); they must pair again with this PIN. Other device types are not affected.").size(11.5).color(theme::AMBER));
    ui.add_space(8.0);
    let mut action = FormAction::None;
    ui.horizontal(|ui| {
        if ui.button("Cancel").clicked() {
            action = FormAction::Close;
        }
        if ui
            .add(
                egui::Button::new(RichText::new("Add device").strong().color(theme::BG))
                    .fill(theme::CYAN)
                    .corner_radius(8),
            )
            .clicked()
        {
            action = FormAction::Submit;
        }
    });
    action
}

fn submit_add_device(app: &mut ServerApp) {
    let label = app.access.new_device.label.trim().to_owned();
    let pin_raw = app.access.new_device.pin.trim().to_owned();
    let pin_ok = PairingPin::new(pin_raw.clone()).is_ok();
    if label.is_empty() {
        app.access.modal_error = Some("Enter a device name.".to_owned());
        return;
    }
    if !pin_ok {
        app.access.modal_error = Some("PIN must be exactly 6 digits.".to_owned());
        return;
    }
    match PairingPin::new(pin_raw.clone()) {
        Ok(pin) => {
            let platform = app.access.new_device.platform;
            let approval = app.access.new_device.approval;
            let result = app
                .server
                .as_ref()
                .map(|s| s.access.add(&label, platform, approval, &pin));
            match result {
                Some(Ok(entry)) => {
                    let (revoked, disconnected) =
                        logout_access_scope(app, entry.expected_platform);
                    app.access.revealed_pin = Some(RevealedPin {
                        label: label.clone(),
                        pin: pin_raw,
                    });
                    app.access.modal = Modal::None;
                    app.access.modal_error = None;
                    let logged_out = disconnected.max(revoked);
                    let suffix = if logged_out > 0 {
                        format!(
                            " Logged out {} matching {}; they must pair with this PIN.",
                            logged_out,
                            if logged_out == 1 { "device" } else { "devices" }
                        )
                    } else {
                        " Existing sessions of this type are now required to log in with a PIN."
                            .to_owned()
                    };
                    app.ok_toast(format!("Added device PIN for “{label}”.{suffix}"));
                }
                Some(Err(error)) => app.access.modal_error = Some(error.to_string()),
                None => {}
            }
        }
        Err(error) => app.access.modal_error = Some(error.to_string()),
    }
}

fn change_pin_modal(app: &mut ServerApp, ctx: &egui::Context) {
    let Some((entry_id, label, expected_platform, mut pin_value)) =
        (match &mut app.access.modal {
            Modal::ChangePin(PinForm {
                entry_id,
                label,
                pin,
                expected_platform,
            }) => Some((
                *entry_id,
                label.clone(),
                *expected_platform,
                pin.clone(),
            )),
            _ => None,
        })
    else {
        return;
    };
    let modal_error = app.access.modal_error.clone();
    let mut action = FormAction::None;
    let mut generate = false;
    egui::Window::new("Change PIN")
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(Vec2::new(460.0, 0.0))
        .show(ctx, |ui| {
            action =
                change_pin_form(ui, &label, &mut pin_value, modal_error.as_deref(), &mut generate);
        });
    if generate {
        pin_value = random_device_pin();
    }
    if let Modal::ChangePin(form) = &mut app.access.modal {
        form.pin.clone_from(&pin_value);
    }
    match action {
        FormAction::None => {}
        FormAction::Close => {
            app.access.modal = Modal::None;
            app.access.modal_error = None;
        }
        FormAction::Submit => {
            submit_change_pin(app, entry_id, &label, expected_platform, &pin_value);
        }
    }
}

fn change_pin_form(
    ui: &mut egui::Ui,
    label: &str,
    pin_value: &mut String,
    modal_error: Option<&str>,
    generate: &mut bool,
) -> FormAction {
    ui.label(
        RichText::new(format!("New PIN for “{label}”"))
            .size(18.0)
            .strong()
            .color(theme::TEXT),
    );
    ui.label(RichText::new("The old PIN stops working immediately. Connected devices of this type are logged out and their tokens revoked; they must pair again with the new PIN.").size(12.0).color(theme::AMBER));
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(pin_value)
                .hint_text("000000")
                .desired_width(130.0)
                .char_limit(6),
        );
        if ui.button("Generate").clicked() {
            *generate = true;
        }
    });
    if let Some(error) = modal_error {
        ui.label(RichText::new(error).color(theme::RED));
    }
    ui.add_space(8.0);
    let mut action = FormAction::None;
    ui.horizontal(|ui| {
        if ui.button("Cancel").clicked() {
            action = FormAction::Close;
        }
        if ui
            .add(
                egui::Button::new(RichText::new("Change PIN").strong().color(theme::BG))
                    .fill(theme::CYAN)
                    .corner_radius(8),
            )
            .clicked()
        {
            action = FormAction::Submit;
        }
    });
    action
}

fn submit_change_pin(
    app: &mut ServerApp,
    entry_id: Uuid,
    label: &str,
    expected_platform: ExpectedPlatform,
    pin_value: &str,
) {
    match PairingPin::new(pin_value.trim().to_owned()) {
        Ok(pin) => {
            let result = app
                .server
                .as_ref()
                .map(|s| s.access.rotate_pin(entry_id, &pin));
            match result {
                Some(Ok(previous)) => {
                    if let Some(client_id) = previous
                        && let Some(server) = app.server.as_ref()
                    {
                        if let Err(error) = server.paired.remove(&client_id) {
                            tracing::warn!(
                                %error,
                                %client_id,
                                "could not revoke paired client after PIN rotation"
                            );
                        }
                        if let Err(error) = server.access.unlink_client(&client_id) {
                            tracing::warn!(
                                %error,
                                %client_id,
                                "could not unlink access entry after PIN rotation"
                            );
                        }
                        server.presence.disconnect(&client_id);
                    }
                    let (revoked, disconnected) =
                        logout_access_scope(app, expected_platform);
                    app.access.revealed_pin = Some(RevealedPin {
                        label: label.to_owned(),
                        pin: pin_value.trim().to_owned(),
                    });
                    app.access.modal = Modal::None;
                    app.access.modal_error = None;
                    let logged_out = disconnected.max(revoked);
                    let suffix = if logged_out > 0 {
                        format!(
                            " Logged out {} matching device{}; pair again with the new PIN.",
                            logged_out,
                            if logged_out == 1 { "" } else { "s" }
                        )
                    } else {
                        String::new()
                    };
                    app.ok_toast(format!("PIN changed for “{label}”.{suffix}"));
                }
                Some(Err(error)) => app.access.modal_error = Some(error.to_string()),
                None => {}
            }
        }
        Err(error) => app.access.modal_error = Some(error.to_string()),
    }
}

/// Log out every device affected by a newly set/changed PIN scope.
///
/// Connected clients are matched by their reported platform; offline paired
/// clients are matched through a linked access entry whose scope overlaps.
/// Each target loses its bearer token, any access link and its live session,
/// so it must pair again with the PIN.
fn logout_access_scope(app: &ServerApp, scope: ExpectedPlatform) -> (usize, usize) {
    let Some(server) = app.server.as_ref() else {
        return (0, 0);
    };
    let mut targets: Vec<ClientId> = Vec::new();
    for client in server.presence.snapshot() {
        if let Some(platform) = client_platform_from_label(&client.platform)
            && scope.matches(platform)
            && !targets.contains(&client.client_id)
        {
            targets.push(client.client_id);
        }
    }
    for entry in server.access.snapshot() {
        if scopes_overlap(entry.expected_platform, scope)
            && let Some(client_id) = entry.paired_client_id
            && !targets.contains(&client_id)
        {
            targets.push(client_id);
        }
    }
    let mut revoked = 0;
    let mut disconnected = 0;
    for client_id in targets {
        if server.paired.remove(&client_id).unwrap_or(false) {
            revoked += 1;
        }
        if let Err(error) = server.access.unlink_client(&client_id) {
            tracing::warn!(
                %error,
                %client_id,
                "could not unlink access entry while disabling scope"
            );
        }
        if server.presence.disconnect(&client_id) {
            disconnected += 1;
        }
    }
    tracing::info!(
        scope = ?scope,
        revoked,
        disconnected,
        "setting a device PIN logged out matching devices"
    );
    (revoked, disconnected)
}

fn confirm_modal(app: &mut ServerApp, ctx: &egui::Context) {
    let Some(action) = app.access.confirm.clone() else {
        return;
    };
    let (title, text) = match &action {
        ConfirmAction::RevokeClient { name, .. } => (
            "Revoke pairing?".to_owned(),
            format!(
                "Remove the paired token for “{name}”, unlink its access entry and disconnect it. It will need to pair again with a valid PIN.",
            ),
        ),
        ConfirmAction::DeleteAccess { label, .. } => (
            "Delete access entry?".to_owned(),
            format!(
                "Delete the PIN entry for “{label}” and revoke any linked device's token. If no entries remain for that device type, its legacy pairing setting applies again.",
            ),
        ),
    };
    let mut close = false;
    let mut confirm = false;
    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(Vec2::new(460.0, 0.0))
        .show(ctx, |ui| {
            ui.label(RichText::new(text).color(theme::TEXT));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    close = true;
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new("Confirm").strong().color(theme::BG))
                            .fill(theme::RED)
                            .corner_radius(8),
                    )
                    .clicked()
                {
                    confirm = true;
                }
            });
        });
    if close {
        app.access.confirm = None;
        app.access.modal = Modal::None;
    }
    if confirm {
        match action {
            ConfirmAction::RevokeClient { id, name } => {
                if let Some(server) = app.server.as_ref() {
                    if let Err(error) = server.paired.remove(&id) {
                        tracing::warn!(%error, %id, "could not revoke paired client");
                    }
                    if let Err(error) = server.access.unlink_client(&id) {
                        tracing::warn!(%error, %id, "could not unlink access entry for revoked client");
                    }
                    server.presence.disconnect(&id);
                    app.ok_toast(format!("Revoked pairing for “{name}”"));
                }
            }
            ConfirmAction::DeleteAccess { id, label } => {
                let result = app.server.as_ref().map(|s| s.access.remove(id));
                match result {
                    Some(Ok(previous)) => {
                        if let Some(client_id) = previous
                            && let Some(server) = app.server.as_ref()
                        {
                            if let Err(error) = server.paired.remove(&client_id) {
                                tracing::warn!(
                                    %error,
                                    %client_id,
                                    "could not revoke paired client after access deletion"
                                );
                            }
                            server.presence.disconnect(&client_id);
                        }
                        app.ok_toast(format!("Deleted access entry “{label}”"));
                    }
                    Some(Err(error)) => app.error_toast(error.to_string()),
                    None => {}
                }
            }
        }
        app.access.confirm = None;
        app.access.modal = Modal::None;
    }
}

pub(crate) fn show_toasts(app: &mut ServerApp, ctx: &egui::Context) {
    app.toasts.prune();
    if app.toasts.is_empty() {
        return;
    }
    egui::Area::new(egui::Id::unique("streamdeck_toasts"))
        .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-18.0, -18.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            for toast in app.toasts.iter() {
                let (fg, bg) = match toast.kind {
                    ToastKind::Success => (theme::GREEN, theme::GREEN_SOFT),
                    ToastKind::Error => (theme::RED, theme::RED_SOFT),
                    ToastKind::Info => (theme::CYAN, theme::CYAN_SOFT),
                };
                egui::Frame::new()
                    .fill(bg)
                    .stroke(egui::Stroke::new(1.0, fg))
                    .corner_radius(10)
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.label(RichText::new(&toast.text).color(theme::TEXT));
                    });
            }
        });
}
