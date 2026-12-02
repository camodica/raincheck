//! The Rainy75 Pro keyboard renderer, ported from `Keyboard.dc.html`.
//! Geometry scales from `u` (pixels per key unit).

use leptos::prelude::*;
use raincheck_core::layout::{self, Item, KeyDef};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum KbMode {
    /// Printed legends.
    #[default]
    Base,
    /// Fn-layer actions in blue; keys with no action fade.
    Fn,
    /// Printed legend with the Fn action underneath.
    Both,
}

fn lookup(v: &[(&'static str, String)], id: &str) -> Option<String> {
    v.iter().find(|(k, _)| *k == id).map(|(_, s)| s.clone())
}

fn rot(id: &str) -> Option<i32> {
    match id {
        "Up" => Some(0),
        "Right" => Some(90),
        "Down" => Some(180),
        "Left" => Some(270),
        _ => None,
    }
}

fn tab_svg(w: i64, h: i64, right: bool) -> impl IntoView {
    let (bar, head) = if right {
        ("M22.5 1.5v11M1.5 7H15", "M21.5 7L15 2v10z")
    } else {
        ("M1.5 1.5v11M9 7h13.5", "M2.5 7l6.5-5v10z")
    };
    view! {
        <svg style=format!("width:{w}px;height:{h}px") viewBox="0 0 24 14" aria-hidden="true" fill="none" stroke="currentColor"
            stroke-linecap="round" stroke-linejoin="round" stroke-width="1.8">
            <path d=bar/><path d=head fill="currentColor"/>
        </svg>
    }
}

struct Ctx {
    u: f64,
    gap: i64,
    mode: KbMode,
    selected: Option<&'static str>,
    changed: Vec<String>,
    labels: Vec<(&'static str, String)>,
    fn_labels: Vec<(&'static str, String)>,
}

fn key_view(k: &'static KeyDef, c: &Ctx, on_pick: Option<Callback<&'static str>>) -> AnyView {
    let u = c.u;
    let r = |f: f64| (u * f).round() as i64;
    let tiny = u < 24.0;
    let width = (k.w as f64 * u).round() as i64 - c.gap;
    let h = u.round() as i64 - c.gap;
    let wb = r(0.09).max(1);
    let ws = r(0.05).max(1);
    let lift = if tiny { 1 } else { 2 };
    let id = k.id;
    let fn_text = lookup(&c.fn_labels, id)
        .or_else(|| k.fn_label.map(String::from))
        .unwrap_or_default();
    let override_label = lookup(&c.labels, id);
    let legend: Vec<String> = match &override_label {
        Some(l) => vec![l.clone()],
        None => k.legend.iter().map(|s| s.to_string()).collect(),
    };
    let is_sel = c.selected == Some(id);
    let accent = if k.black { "#9CC0FF" } else { "#1F4FB8" };
    let single = legend.len() == 1;
    let is_letter = single && legend[0].chars().count() == 1;
    let (mut top, mut bot);
    let (fs_top, fs_bot);
    let mut op_top = 1.0;
    let mut w_bot = 600;
    let mut bot_color = "inherit".to_string();
    let mut op = 1.0;
    match c.mode {
        KbMode::Fn => {
            top = if legend.len() == 2 {
                legend[1].clone()
            } else {
                legend[0].clone()
            };
            bot = if id == "Fn" {
                "hold".to_string()
            } else {
                fn_text.clone()
            };
            fs_top = r(0.19);
            fs_bot = r(0.2);
            op_top = 0.55;
            w_bot = 700;
            bot_color = accent.into();
            if fn_text.is_empty() && id != "Fn" {
                op = 0.4;
            }
        }
        KbMode::Both => {
            top = if legend.len() == 2 {
                legend[1].clone()
            } else {
                legend[0].clone()
            };
            bot = fn_text.clone();
            fs_top = if is_letter { r(0.27) } else { r(0.2) };
            fs_bot = r(0.17);
            w_bot = 700;
            bot_color = accent.into();
        }
        KbMode::Base => {
            top = legend[0].clone();
            bot = if legend.len() == 2 {
                legend[1].clone()
            } else {
                String::new()
            };
            fs_top = if legend.len() == 2 {
                r(0.22)
            } else if is_letter {
                r(0.28)
            } else {
                r(0.2)
            };
            fs_bot = r(0.24);
        }
    }
    let mut bg = if k.black {
        "linear-gradient(180deg,#2E2F33 0%,#18191B 100%)".to_string()
    } else {
        "linear-gradient(180deg,#FFFFFF 0%,#ECEDEC 100%)".to_string()
    };
    if c.mode == KbMode::Fn && id == "Fn" {
        bg = "linear-gradient(180deg,#E3ECFD 0%,#CFDDFB 100%)".into();
    }
    let unknown = fn_text == "?" && c.mode != KbMode::Base;
    if unknown && !k.black {
        bg = "#FFF4E5".into();
        bot_color = "#8A4B00".into();
    }
    if unknown && k.black {
        bot_color = "#FFC27A".into();
    }
    let mut shadow = if k.black {
        format!("inset 0 -{wb}px 0 #0A0A0B, inset {ws}px 0 0 #25262A, inset -{ws}px 0 0 #25262A, 0 1px {lift}px rgba(0,0,0,0.35)")
    } else {
        format!("inset 0 -{wb}px 0 #D7DADE, inset {ws}px 0 0 #EEEFF0, inset -{ws}px 0 0 #EEEFF0, 0 1px {lift}px rgba(23,32,44,0.22)")
    };
    if is_sel {
        shadow.push_str(", 0 0 0 4px rgba(47,111,235,0.35)");
    }
    if tiny {
        top.clear();
        bot.clear();
    }
    let border = if is_sel {
        "2px solid #2F6FEB"
    } else if unknown {
        "1px dashed #8A4B00"
    } else if k.black {
        "1px solid #050506"
    } else {
        "1px solid #B7BCC2"
    };
    let align = if k.centered { "center" } else { "flex-start" };
    let style = format!(
        "width:{width}px;height:{h}px;border-radius:{}px;border:{border};background:{bg};color:{};box-shadow:{shadow};opacity:{op};padding:{}px {}px;align-items:{align};gap:{}px;text-align:{}",
        r(0.13).max(2),
        if k.black { "#F2F2F2" } else { "#1E1F22" },
        r(0.04),
        r(0.17),
        r(0.05),
        if k.centered { "center" } else { "left" },
    );
    let aria = if fn_text.is_empty() {
        k.name.to_string()
    } else {
        format!("{}, with Fn: {fn_text}", k.name)
    };
    let tab3 = !tiny && id == "Tab" && c.mode == KbMode::Base && override_label.is_none();
    let icons = !tiny && override_label.is_none();
    let changed = c.changed.iter().any(|x| x == id);
    let dot = r(0.15).max(4);
    let dot_off = r(0.09).max(2);
    let leg_gap = r(0.05);

    let lead = if tab3 {
        view! {
            <span style=format!("display:flex;flex-direction:column;align-items:flex-start;gap:{leg_gap}px;font-size:{fs_top}px;line-height:1;font-weight:600")>
                {tab_svg(r(0.36), r(0.21), false)}<span>"Tab"</span>{tab_svg(r(0.36), r(0.21), true)}
            </span>
        }
        .into_any()
    } else {
        let icon = if !icons {
            None
        } else if id == "Bksp" {
            Some(view! { <svg style=format!("width:{}px;height:{}px", r(0.2), r(0.15)) viewBox="0 0 16 12" aria-hidden="true"><path d="M0.5 6L7 0.8v3.6h8.5v3.2H7v3.6z" fill="currentColor"/></svg> }.into_any())
        } else if id == "Enter" {
            Some(view! { <svg style=format!("width:{}px;height:{}px", r(0.38), r(0.22)) viewBox="0 0 24 14" aria-hidden="true" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="2.6"><path d="M22 1.5V8H7"/><path d="M1 8l7.5-5.5v11z" fill="currentColor" stroke="none"/></svg> }.into_any())
        } else if id == "LShift" || id == "RShift" {
            let s = r(0.3);
            Some(view! { <svg style=format!("width:{s}px;height:{s}px") viewBox="0 0 20 20" aria-hidden="true" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.5"><path d="M10 1.8L1.8 10.4h4.6v7.8h7.2v-7.8h4.6z"/></svg> }.into_any())
        } else if id == "Tab" {
            Some(tab_svg(r(0.36), r(0.21), true).into_any())
        } else {
            rot(id).map(|deg| view! { <svg style=format!("width:{}px;height:{}px;transform:rotate({deg}deg)", r(0.2), r(0.34)) viewBox="0 0 12 20" aria-hidden="true" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.6"><path d="M6 19V6"/><path d="M6 1L1.8 7.5h8.4z" fill="currentColor"/></svg> }.into_any())
        };
        let has_top = !top.is_empty();
        view! {
            <span class="key__lead" style=format!("gap:{}px;font-size:{fs_top}px;font-weight:600;opacity:{op_top}", r(0.08))>
                {icon}
                {has_top.then(|| view! { <span>{top.clone()}</span> })}
            </span>
        }
        .into_any()
    };

    view! {
        <button type="button" class="key" style=style aria-label=aria aria-pressed=is_sel.to_string()
            on:click=move |_| if let Some(cb) = on_pick { cb.run(id) }>
            {lead}
            {(!bot.is_empty()).then(|| view! {
                <span style=format!("font-size:{fs_bot}px;line-height:1.1;font-weight:{w_bot};color:{bot_color}")>{bot.clone()}</span>
            })}
            {changed.then(|| view! {
                <span class="key__dot" aria-hidden="true" style=format!("right:{dot_off}px;top:{dot_off}px;width:{dot}px;height:{dot}px")></span>
            })}
        </button>
    }
    .into_any()
}

/// The keyboard. Every prop except `u`, `only` and `bare` is reactive.
#[component]
pub fn Keyboard(
    #[prop(optional, into)] mode: Signal<KbMode>,
    #[prop(default = 46.0)] u: f64,
    #[prop(optional, into)] selected: Signal<Option<&'static str>>,
    #[prop(optional, into)] changed: Signal<Vec<String>>,
    /// Show only these keys in one row; "_" is a quarter-unit gap.
    #[prop(optional)]
    only: Option<Vec<&'static str>>,
    /// No case around the keys.
    #[prop(optional)]
    bare: bool,
    /// Base-legend overrides, e.g. a remapped key's new label.
    #[prop(optional, into)]
    labels: Signal<Vec<(&'static str, String)>>,
    /// Fn-label overrides.
    #[prop(optional, into)]
    fn_labels: Signal<Vec<(&'static str, String)>>,
    #[prop(optional, into)] on_pick: Option<Callback<&'static str>>,
) -> impl IntoView {
    let gap = ((u * 0.045).round() as i64).max(1);
    let only_rows = only.clone();
    let rows = move || -> Vec<Vec<Item>> {
        match &only_rows {
            Some(ids) => vec![ids
                .iter()
                .filter_map(|id| {
                    if *id == "_" {
                        Some(Item::Gap(0.25))
                    } else {
                        layout::key(id).map(Item::Key)
                    }
                })
                .collect()],
            None => layout::rows(),
        }
    };
    let is_only = only.is_some();
    let case_style = if bare {
        "background:transparent".to_string()
    } else {
        let tiny = u < 24.0;
        format!(
            "padding:{}px;border-radius:{}px;background:linear-gradient(180deg,#E8EBEE 0%,#CDD2D8 100%);border:1px solid #AEB5BE;box-shadow:inset 0 1px 0 rgba(255,255,255,0.9), {}",
            (u * 0.36).round(),
            (u * 0.3).round(),
            if tiny { "0 6px 14px rgba(23,32,44,0.2)" } else { "0 18px 36px rgba(23,32,44,0.25)" }
        )
    };
    view! {
        <div class="kb" style=case_style role="group" aria-label="Keyboard">
            <div class="kb__rows" style=format!("gap:{gap}px")>
                {move || {
                    let c = Ctx {
                        u,
                        gap,
                        mode: mode.get(),
                        selected: selected.get(),
                        changed: changed.get(),
                        labels: labels.get(),
                        fn_labels: fn_labels.get(),
                    };
                    rows().into_iter().enumerate().map(|(ri, row)| {
                        let mb = if ri == 0 && !is_only { (u * 0.22).round() as i64 } else { 0 };
                        view! {
                            <div class="kb__row" style=format!("gap:{gap}px;margin-bottom:{mb}px")>
                                {row.into_iter().map(|it| match it {
                                    Item::Key(k) => key_view(k, &c, on_pick),
                                    Item::Gap(w) => {
                                        let w = (w as f64 * u).round() as i64 - gap;
                                        view! { <div style=format!("width:{w}px;flex-shrink:0")></div> }.into_any()
                                    }
                                    Item::Logo(w) => {
                                        let w = (w as f64 * u).round() as i64 - gap;
                                        let s = (u * 0.55).round() as i64;
                                        view! {
                                            <div aria-hidden="true" style=format!("width:{w}px;flex-shrink:0;display:flex;align-items:center;justify-content:center;color:#9AA2AC")>
                                                <svg style=format!("width:{s}px;height:{s}px") viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">
                                                    <path d="M7 15a4 4 0 0 1-.6-7.95A5.5 5.5 0 0 1 17 6.5a4 4 0 0 1 .5 8.5z"/><path d="M9 18l-1 2M13 18l-1 2M17 18l-1 2"/>
                                                </svg>
                                            </div>
                                        }.into_any()
                                    }
                                }).collect_view()}
                            </div>
                        }
                    }).collect_view()
                }}
            </div>
        </div>
    }
}
