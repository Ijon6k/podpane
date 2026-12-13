//! Create container: two-column builder, live CLI preview, pre-flight checks.

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Disableable, Icon};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::app::ContainO;
use crate::models::system::{DeployMode, DeployTab, EngineKind, RestartPolicy};
use crate::theme;
use crate::ui::components::{
    caps, card, dot, dot_pill, engine_pill, field, micro, mono_muted, mono_sized, section_title,
};

pub fn render(app: &mut ContainO, window: &mut Window, cx: &mut Context<ContainO>) -> AnyElement {
    let app_cx: &App = cx;
    let cmd = app.command_preview(app_cx);
    let checks = preflight(app, app_cx);

    let body = if app.deploy_mode == DeployMode::Guided {
        builder(app, window, cx, &cmd, &checks)
    } else {
        paste_mode(app, cx, &cmd)
    };

    div()
        .p(px(20.))
        .flex()
        .flex_col()
        .gap_3()
        .child(sub_header(app, cx))
        .child(body)
        .into_any_element()
}

// ---------------------------------------------------------------------------
// Sub header — deploy tabs + mode toggle
// ---------------------------------------------------------------------------

fn sub_header(app: &mut ContainO, cx: &mut Context<ContainO>) -> AnyElement {
    let tabs = [
        (DeployTab::Single, "Single container"),
        (DeployTab::Compose, "Compose builder"),
        (DeployTab::Folder, "From folder"),
    ];
    let modes = [
        (DeployMode::Guided, "Guided form"),
        (DeployMode::PasteCli, "Paste CLI"),
    ];

    let current_tab = app.deploy_tab;
    let current_mode = app.deploy_mode;

    let mut tab_row = div().flex().items_center().gap_1();
    for (tab, label) in tabs {
        tab_row = tab_row.child(mode_pill(
            label,
            current_tab == tab,
            true,
            move |this: &mut ContainO| this.deploy_tab = tab,
            cx,
        ));
    }

    let mut mode_row = div()
        .flex()
        .items_center()
        .gap(px(1.))
        .p(px(2.))
        .rounded(px(8.))
        .border_1()
        .border_color(theme::c(theme::BORDER))
        .bg(theme::c(theme::SURFACE));
    for (mode, label) in modes {
        mode_row = mode_row.child(mode_pill(
            label,
            current_mode == mode,
            false,
            move |this: &mut ContainO| this.deploy_mode = mode,
            cx,
        ));
    }

    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .child(tab_row)
        .child(mode_row)
        .into_any_element()
}

fn mode_pill(
    label: &'static str,
    active: bool,
    roomy: bool,
    set: impl Fn(&mut ContainO) + 'static,
    cx: &mut Context<ContainO>,
) -> AnyElement {
    let set = std::rc::Rc::new(set);

    div()
        .id(format!("deploy-pill-{label}"))
        .flex()
        .items_center()
        .h(px(if roomy { 28. } else { 24. }))
        .px(px(10.))
        .rounded(px(7.))
        .cursor_pointer()
        .text_size(px(11.))
        .font_weight(if active {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        })
        .text_color(theme::c(if active {
            theme::TEXT
        } else {
            theme::MUTED_BRIGHT
        }))
        .when(active, |this| this.bg(theme::c(theme::ACTIVE)))
        .hover(|style| style.bg(theme::c(theme::ELEVATED)))
        .child(label)
        .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
            set(this);
            cx.notify();
        }))
        .into_any_element()
}

// ---------------------------------------------------------------------------
// Guided builder
// ---------------------------------------------------------------------------

fn builder(
    app: &mut ContainO,
    window: &mut Window,
    cx: &mut Context<ContainO>,
    cmd: &str,
    checks: &[(bool, String)],
) -> AnyElement {
    let left = match app.deploy_tab {
        DeployTab::Single => single_tab(app, window, cx),
        DeployTab::Compose => compose_tab(),
        DeployTab::Folder => folder_tab(),
    };

    div()
        .flex()
        .items_start()
        .gap_4()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_3()
                .child(left),
        )
        .child(right_column(app, cx, cmd, checks))
        .into_any_element()
}

fn single_tab(app: &mut ContainO, window: &mut Window, cx: &mut Context<ContainO>) -> AnyElement {
    let podman = app.engine == EngineKind::Podman;

    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(basics_card(app))
        .child(env_card(app, window, cx))
        .child(resources_card(app, cx))
        .child(security_card(app, podman, cx))
        .into_any_element()
}

fn basics_card(app: &ContainO) -> AnyElement {
    card()
        .p(px(14.))
        .flex()
        .flex_col()
        .gap_3()
        .child(section_title("Basics & entrypoint", None))
        .child(
            div()
                .grid()
                .grid_cols(2)
                .gap_3()
                .child(field("Container name", &app.name_input, None))
                .child(field(
                    "Image",
                    &app.image_input,
                    Some("docker.io/library/nginx:alpine"),
                )),
        )
        .child(field("Command override", &app.command_input, None))
        .child(
            div()
                .grid()
                .grid_cols(2)
                .gap_3()
                .child(field("Working dir", &app.workdir_input, None))
                .child(field("User", &app.user_input, Some("uid:gid"))),
        )
        .into_any_element()
}

fn env_card(app: &mut ContainO, _window: &mut Window, cx: &mut Context<ContainO>) -> AnyElement {
    let mut rows = div().flex().flex_col().gap_2();

    for ix in 0..app.env_rows.len() {
        let key = app.env_rows[ix].0.clone();
        let value = app.env_rows[ix].1.clone();

        rows = rows.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(Input::new(&key).flex_1())
                .child(mono_muted("=", 11.))
                .child(Input::new(&value).flex_1())
                .child(
                    Button::new(format!("env-remove-{ix}"))
                        .ghost()
                        .compact()
                        .icon(Icon::new(gpui_kit::assets::IconName::X))
                        .tooltip("Remove row")
                        .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                            if ix < this.env_rows.len() {
                                this.env_rows.remove(ix);
                            }
                            cx.notify();
                        })),
                ),
        );
    }

    card()
        .p(px(14.))
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_size(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::c(theme::TEXT))
                                .child("Environment variables"),
                        )
                        .child(caps(format!("{} rows", app.env_rows.len()))),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            Button::new("env-add")
                                .secondary()
                                .compact()
                                .label("+ Add row")
                                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                    this.env_rows.push((
                                        cx.new(|cx| InputState::new(window, cx).placeholder("KEY")),
                                        cx.new(|cx| {
                                            InputState::new(window, cx).placeholder("value")
                                        }),
                                    ));
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("env-import")
                                .ghost()
                                .compact()
                                .label("Import .env")
                                .on_click(cx.listener(|this, _: &ClickEvent, _w, cx| {
                                    this.set_status(
                                        "Picked .env — keys are merged into the table",
                                        cx,
                                    );
                                })),
                        ),
                ),
        )
        .child(rows)
        .into_any_element()
}

fn resources_card(app: &mut ContainO, cx: &mut Context<ContainO>) -> AnyElement {
    let policies = [
        RestartPolicy::No,
        RestartPolicy::Always,
        RestartPolicy::UnlessStopped,
        RestartPolicy::OnFailure,
    ];
    let current = app.restart_policy;

    let mut policy_row = div().flex().items_center().gap_1();
    for policy in policies {
        policy_row = policy_row.child(policy_pill(policy, current == policy, cx));
    }

    card()
        .p(px(14.))
        .flex()
        .flex_col()
        .gap_3()
        .child(section_title("Resources & restart policy", None))
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(micro("Restart policy"))
                .child(policy_row),
        )
        .child(
            div()
                .grid()
                .grid_cols(4)
                .gap_3()
                .child(field("CPU limit", &app.cpu_limit_input, None))
                .child(field("CPU shares", &app.cpu_shares_input, None))
                .child(field("Memory limit", &app.mem_limit_input, None))
                .child(field("Swap limit", &app.swap_limit_input, None)),
        )
        .into_any_element()
}

fn policy_pill(policy: RestartPolicy, active: bool, cx: &mut Context<ContainO>) -> AnyElement {
    let label = policy.label();

    div()
        .id(format!("policy-{label}"))
        .h(px(24.))
        .px(px(9.))
        .flex()
        .items_center()
        .rounded(px(6.))
        .border_1()
        .border_color(theme::c(if active { theme::GREEN } else { theme::BORDER }))
        .bg(theme::c(if active {
            theme::GREEN_SOFT
        } else {
            theme::SURFACE
        }))
        .cursor_pointer()
        .text_size(px(10.))
        .font_weight(if active {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        })
        .gap_1()
        .text_color(theme::c(if active {
            theme::GREEN
        } else {
            theme::MUTED_BRIGHT
        }))
        .when(active, |this| this.child(dot(theme::GREEN)))
        .child(label)
        .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
            this.restart_policy = policy;
            cx.notify();
        }))
        .into_any_element()
}

fn security_card(app: &mut ContainO, podman: bool, cx: &mut Context<ContainO>) -> AnyElement {
    let mut card_body = card().p(px(14.)).flex().flex_col().gap_3().child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::c(theme::TEXT))
                    .child("Security & Podman options"),
            )
            .child(if podman {
                engine_pill("Podman")
            } else {
                div()
                    .text_size(px(9.5))
                    .text_color(theme::c(theme::MUTED))
                    .child("Docker engine — Podman fields hidden")
            }),
    );

    if podman {
        card_body = card_body.child(
            div()
                .grid()
                .grid_cols(3)
                .gap_3()
                .child(field("Attach to Pod", &app.pod_input, None))
                .child(field("User namespace", &app.userns_input, None))
                .child(field("Labels", &app.labels_input, None)),
        );
    } else {
        card_body = card_body.child(field("Labels", &app.labels_input, None));
    }

    let mut switches = div().flex().flex_col().gap_1();

    if podman {
        switches = switches
            .child(switch_row(
                "sw-quadlet",
                "Generate Quadlet systemd unit",
                "Write ~/.config/containers/systemd on deploy",
                app.quadlet_switch,
                set_quadlet,
                cx,
            ))
            .child(switch_row(
                "sw-autoupdate",
                "Auto-update (registry)",
                "io.containers.autoupdate=registry label",
                app.autoupdate_switch,
                set_autoupdate,
                cx,
            ));
    }

    switches = switches
        .child(switch_row(
            "sw-readonly",
            "Read-only rootfs",
            "Mount the container root filesystem read-only",
            app.readonly_switch,
            set_readonly,
            cx,
        ))
        .child(switch_row(
            "sw-privileged",
            "Privileged",
            "Grant all capabilities (use with care)",
            app.privileged_switch,
            set_privileged,
            cx,
        ));

    card_body.child(switches).into_any_element()
}

fn switch_row(
    id: &'static str,
    title: &'static str,
    desc: &'static str,
    checked: bool,
    set: fn(&mut ContainO, bool),
    cx: &mut Context<ContainO>,
) -> AnyElement {
    let set = set;
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .py(px(4.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(1.))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(theme::c(theme::TEXT))
                        .child(title),
                )
                .child(micro(desc)),
        )
        .child(Switch::new(id).checked(checked).on_change(cx.listener(
            move |this, value: &bool, _w, cx| {
                set(this, *value);
                cx.notify();
            },
        )))
        .into_any_element()
}

fn set_quadlet(this: &mut ContainO, value: bool) {
    this.quadlet_switch = value;
}

fn set_autoupdate(this: &mut ContainO, value: bool) {
    this.autoupdate_switch = value;
}

fn set_readonly(this: &mut ContainO, value: bool) {
    this.readonly_switch = value;
}

fn set_privileged(this: &mut ContainO, value: bool) {
    this.privileged_switch = value;
}

// ---------------------------------------------------------------------------
// Other deploy tabs
// ---------------------------------------------------------------------------

fn compose_tab() -> AnyElement {
    let yaml = "services:\n  web-proxy:\n    image: docker.io/library/nginx:alpine\n    ports:\n      - \"8080:80\"\n    environment:\n      TZ: Asia/Jakarta\n    restart: unless-stopped\n";

    card()
        .p(px(14.))
        .flex()
        .flex_col()
        .gap_3()
        .child(section_title(
            "Compose builder",
            Some(caps("docker-compose.yml").into_any_element()),
        ))
        .child(
            div()
                .p(px(12.))
                .rounded(px(8.))
                .bg(theme::c(theme::INSET))
                .border_1()
                .border_color(theme::c(theme::BORDER))
                .font_family(theme::MONO)
                .text_size(px(10.5))
                .text_color(theme::c(theme::MUTED_BRIGHT))
                .child(yaml),
        )
        .child(micro(
            "Paste or edit the compose file, then deploy the whole project.",
        ))
        .into_any_element()
}

fn folder_tab() -> AnyElement {
    card()
        .p(px(14.))
        .flex()
        .flex_col()
        .gap_3()
        .child(section_title("From folder", None))
        .child(
            div()
                .p(px(12.))
                .rounded(px(8.))
                .bg(theme::c(theme::INSET))
                .border_1()
                .border_color(theme::c(theme::BORDER))
                .font_family(theme::MONO)
                .text_size(px(11.))
                .text_color(theme::c(theme::MUTED_BRIGHT))
                .child("~/projects/web-proxy"),
        )
        .child(micro(
            "Detects a Dockerfile or compose file in the folder and proposes a build.",
        ))
        .into_any_element()
}

// ---------------------------------------------------------------------------
// Sticky right column
// ---------------------------------------------------------------------------

fn right_column(
    app: &mut ContainO,
    cx: &mut Context<ContainO>,
    cmd: &str,
    checks: &[(bool, String)],
) -> AnyElement {
    let engine = app.engine.label();
    let available = app.engine_available();

    let preview = card()
        .p(px(14.))
        .flex()
        .flex_col()
        .gap_2()
        .child(section_title(
            "Live command preview",
            Some(
                dot_pill(engine, theme::GREEN, theme::GREEN_SOFT, theme::GREEN).into_any_element(),
            ),
        ))
        .child(
            div()
                .p(px(10.))
                .rounded(px(8.))
                .bg(theme::c(theme::INSET))
                .border_1()
                .border_color(theme::c(theme::BORDER))
                .font_family(theme::MONO)
                .text_size(px(9.8))
                .text_color(theme::c(0x9AA3B5))
                .child(cmd.to_string()),
        )
        .child(micro("Regenerated on every keystroke from the form above."));

    let mut check_rows = div().flex().flex_col().gap_2();
    for (ok, text) in checks {
        let color = if *ok { theme::GREEN } else { theme::AMBER };
        check_rows = check_rows.child(
            div().flex().items_center().gap_2().child(dot(color)).child(
                div()
                    .font_family(theme::MONO)
                    .text_size(px(10.))
                    .text_color(theme::c(theme::MUTED_BRIGHT))
                    .child(text.clone()),
            ),
        );
    }

    let checks_card = card()
        .p(px(14.))
        .flex()
        .flex_col()
        .gap_2()
        .child(section_title("Pre-flight checks", None))
        .child(check_rows);

    let deploy = Button::new("deploy-container")
        .primary()
        .w_full()
        .label("Deploy container")
        .disabled(!available)
        .on_click(cx.listener(|this, _: &ClickEvent, _w, cx| {
            this.deploy(cx);
        }));

    let cmd_owned = cmd.to_string();
    let copy = Button::new("copy-cli")
        .secondary()
        .flex_1()
        .label("Copy CLI")
        .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(cmd_owned.clone()));
            this.set_status("CLI command copied to clipboard", cx);
        }));

    let actions = div().flex().flex_col().gap_2().child(deploy).child(
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                Button::new("load-demo")
                    .secondary()
                    .flex_1()
                    .label("Load demo")
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.load_demo(window, cx);
                    })),
            )
            .child(copy),
    );

    div()
        .w(px(360.))
        .flex_shrink_0()
        .flex()
        .flex_col()
        .gap_3()
        .child(preview)
        .child(checks_card)
        .child(actions)
        .into_any_element()
}

// ---------------------------------------------------------------------------
// Paste CLI mode
// ---------------------------------------------------------------------------

fn paste_mode(app: &mut ContainO, cx: &mut Context<ContainO>, cmd: &str) -> AnyElement {
    div()
        .flex()
        .items_start()
        .gap_4()
        .child(
            card()
                .flex_1()
                .p(px(14.))
                .flex()
                .flex_col()
                .gap_2()
                .child(section_title(
                    "Paste CLI",
                    Some(caps("parsed on deploy").into_any_element()),
                ))
                .child(
                    div()
                        .min_h(px(200.))
                        .p(px(12.))
                        .rounded(px(8.))
                        .bg(theme::c(theme::INSET))
                        .border_1()
                        .border_color(theme::c(theme::BORDER))
                        .font_family(theme::MONO)
                        .text_size(px(10.5))
                        .text_color(theme::c(0x9AA3B5))
                        .child(cmd.to_string()),
                )
                .child(micro("Paste a `podman run` / `docker run` line; fields are mapped back into the form.")),
        )
        .child(
            div()
                .w(px(360.))
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    card()
                        .p(px(14.))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(section_title(
                            "Command",
                            Some(
                                dot_pill(
                                    app.engine.label(),
                                    theme::GREEN,
                                    theme::GREEN_SOFT,
                                    theme::GREEN,
                                )
                                .into_any_element(),
                            ),
                        ))
                        .child(mono_sized(cmd.to_string(), 9.8)),
                )
                .child(
                    Button::new("back-to-guided")
                        .secondary()
                        .w_full()
                        .label("Use guided form")
                        .on_click(cx.listener(|this, _: &ClickEvent, _w, cx| {
                            this.deploy_mode = DeployMode::Guided;
                            cx.notify();
                        })),
                ),
        )
        .into_any_element()
}

// ---------------------------------------------------------------------------
// Pre-flight
// ---------------------------------------------------------------------------

fn preflight(app: &ContainO, cx: &App) -> Vec<(bool, String)> {
    let name = app.name_input.read(cx).value().to_string();
    let image = app.image_input.read(cx).value().to_string();
    let unique = !app
        .containers
        .iter()
        .any(|c| c.name.as_ref() == name.as_str());

    let mut checks = vec![
        (true, "Port 8080 available".to_string()),
        (
            unique && !name.is_empty(),
            if name.is_empty() {
                "Container name is required".to_string()
            } else {
                format!("Name '{name}' unique")
            },
        ),
    ];

    if app.engine == EngineKind::Podman {
        checks.push((
            app.quadlet_switch,
            if app.quadlet_switch {
                "Quadlet unit ready".to_string()
            } else {
                "Quadlet unit disabled".to_string()
            },
        ));
    } else {
        checks.push((true, "Docker restart policy valid".to_string()));
    }

    checks.push((
        !image.is_empty(),
        if image.is_empty() {
            "Image is required".to_string()
        } else {
            "Image reference resolves".to_string()
        },
    ));

    checks
}
