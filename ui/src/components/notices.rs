//! App-wide warnings shown above the current screen: an interrupted macro
//! write (offer to restore the last backup) and queued edits re-applied
//! onto a board that changed (keep or drop them).

use super::primitives::{Alert, AlertTone, Button, Size, Variant};
use crate::state::{use_app, Screen};
use leptos::prelude::*;
use leptos::task::spawn_local;
use raincheck_core::Notices;

#[component]
pub fn NoticeBar() -> impl IntoView {
    let app = use_app();
    let notices = RwSignal::new(Notices::default());
    let hide_macro = RwSignal::new(false);

    // Re-check whenever the board or the queue changes.
    Effect::new(move |_| {
        app.snapshot.track();
        app.status.track();
        let _ = app.queue.with(|q| q.changes.len());
        spawn_local(async move {
            if let Ok(n) = app.backend().notices().await {
                notices.set(n);
            }
        });
    });

    let restore = move |_| {
        spawn_local(async move {
            match app.backend().restore_latest_backup().await {
                Ok(q) => {
                    app.queue.set(q);
                    hide_macro.set(true);
                    app.screen.set(Screen::Keymap);
                    app.toast("Backup queued. Review it, then write.");
                }
                Err(e) => app.error(&e),
            }
        });
    };
    let keep = move |_| {
        spawn_local(async move {
            let _ = app.backend().dismiss_reapplied().await;
            notices.update(|n| n.reapplied = 0);
        });
    };
    let drop_all = move |_| {
        spawn_local(async move {
            let b = app.backend();
            match b.queue_discard().await {
                Ok(q) => {
                    app.queue.set(q);
                    let _ = b.dismiss_reapplied().await;
                    notices.update(|n| n.reapplied = 0);
                    app.toast("Dropped the queued changes.");
                }
                Err(e) => app.error(&e),
            }
        });
    };

    view! {
        <Show when=move || notices.get().macro_write_interrupted && !hide_macro.get()>
            <Alert tone=AlertTone::Caution>
                <div class="grow">
                    <strong>"A macro write was cut off. "</strong>
                    <span>{move || match notices.get().latest_backup {
                        Some(b) => format!("Your macros may be damaged. You can restore {}.", b.trim_end_matches(".rainy75.json")),
                        None => "Your macros may be damaged, and there's no backup yet. Check them on the Macros screen.".to_string(),
                    }}</span>
                </div>
                <Show when=move || notices.get().latest_backup.is_some()>
                    <Button size=Size::Small variant=Variant::Secondary on_click=Callback::new(restore)>"Restore backup"</Button>
                </Show>
            </Alert>
        </Show>
        <Show when=move || { notices.get().reapplied > 0 }>
            <Alert tone=AlertTone::Info>
                <div class="grow">
                    <strong>"Your keyboard changed since you made these edits. "</strong>
                    <span>{move || {
                        let n = notices.get().reapplied;
                        if n == 1 { "Your 1 unwritten change is now on top of what's on it.".to_string() } else { format!("Your {n} unwritten changes are now on top of what's on it.") }
                    }}</span>
                </div>
                <Button size=Size::Small variant=Variant::Secondary on_click=Callback::new(keep)>"Keep them"</Button>
                <Button size=Size::Small variant=Variant::Quiet on_click=Callback::new(drop_all)>"Drop them"</Button>
            </Alert>
        </Show>
    }
}
