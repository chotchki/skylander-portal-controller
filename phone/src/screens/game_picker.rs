use leptos::prelude::*;

use crate::api::{post_launch, LaunchRefused};
use crate::components::{DisplayHeading, HeadingSize};
use crate::model::InstalledGame;
use crate::{push_toast, push_toast_level, ToastLevel, ToastMsg};

#[component]
pub(crate) fn GamePicker(
    games: Vec<InstalledGame>,
    toasts: RwSignal<Vec<ToastMsg>>,
    /// The serial another phone's pick is booting, as far as this one was told.
    starting: RwSignal<Option<String>>,
    /// The server can't find the RPCS3 folder it was set up with.
    folder_missing: RwSignal<bool>,
) -> impl IntoView {
    let launching = RwSignal::new(None::<String>);
    let is_empty = games.is_empty();
    view! {
        <section class="game-picker">
            <DisplayHeading size=HeadingSize::Lg with_rays=true>
                "PICK A GAME"
            </DisplayHeading>
            <div class="gp-subtitle">"choose your adventure"</div>
            <Show when=move || folder_missing.get() fallback=|| ()>
                <div class="empty-msg">
                    "The RPCS3 folder is missing. Check the TV's computer."
                </div>
            </Show>
            <Show when=move || is_empty && !folder_missing.get() fallback=|| ()>
                <div class="empty-msg">
                    "No Skylanders games found in RPCS3. Add them to the emulator first."
                </div>
            </Show>
            <div class="game-grid">
                {games.into_iter().enumerate().map(|(i, g)| {
                    let serial = g.serial.clone();
                    let display_name = g.display_name.clone();
                    let slug = game_slug(&g.display_name);
                    let short_name = game_short_name(&g.display_name);
                    let serial_for_class = serial.clone();
                    let boxart_src = format!("/api/games/{serial}/image");
                    let delay_style = format!("animation-delay: {}ms", i * 80);
                    view! {
                        <button
                            class=move || {
                                let base = format!("game-card game-card--{slug}");
                                if starting.get().as_deref() == Some(&serial_for_class) {
                                    // Glows like a launch, and still takes a
                                    // tap: nothing here waits on it.
                                    format!("{base} starting")
                                } else if launching.get().as_deref() == Some(&serial_for_class) {
                                    format!("{base} launching")
                                } else if launching.get().is_some() {
                                    format!("{base} dimmed")
                                } else {
                                    base
                                }
                            }
                            style=delay_style
                            disabled=move || launching.get().is_some()
                            on:click=move |_| {
                                let s = serial.clone();
                                let n = display_name.clone();
                                launching.set(Some(s.clone()));
                                starting.set(None);
                                leptos::task::spawn_local(async move {
                                    match post_launch(&s).await {
                                        Ok(()) => push_toast_level(toasts, &format!("Launched {n}"), ToastLevel::Success),
                                        Err(LaunchRefused::Reason(why)) => {
                                            push_toast(toasts, &why);
                                            launching.try_set(None);
                                        }
                                        Err(LaunchRefused::Failed(e)) => {
                                            push_toast(toasts, &format!("Launch failed: {e}"));
                                            launching.try_set(None);
                                        }
                                        // Not this phone's failure: it follows
                                        // that boot to the portal. The picker
                                        // may be gone already.
                                        Err(LaunchRefused::Starting(game)) => {
                                            if game.serial != s {
                                                push_toast_level(
                                                    toasts,
                                                    &format!("{} is starting", game.display_name),
                                                    ToastLevel::Info,
                                                );
                                            }
                                            launching.try_set(None);
                                            starting.set(Some(game.serial));
                                        }
                                    }
                                });
                            }
                        >
                            <img
                                class="game-card-image"
                                src=boxart_src
                                loading="lazy"
                                decoding="async"
                                alt=""
                                on:error=move |ev| {
                                    // Defensive: the scrape shipped all six serials,
                                    // but a future game lands without box art first →
                                    // hide the <img> so the per-slug CSS gradient +
                                    // name label render uncluttered. `display: none`
                                    // is also what the CSS default renders if the
                                    // <img> never mounts, so on:error keeps us in
                                    // the same visual slot.
                                    use leptos::wasm_bindgen::JsCast;
                                    if let Some(img) = ev.target()
                                        .and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok())
                                    {
                                        let _ = img.style().set_property("display", "none");
                                    }
                                }
                            />
                            <span class="game-name">{short_name}</span>
                        </button>
                    }
                }).collect_view()}
            </div>
        </section>
    }
}

/// Map a display name like "Skylanders: Spyro's Adventure" to a CSS slug.
fn game_slug(display_name: &str) -> &'static str {
    let lower = display_name.to_lowercase();
    if lower.contains("spyro") {
        "ssa"
    } else if lower.contains("giant") {
        "giants"
    } else if lower.contains("swap") {
        "swap"
    } else if lower.contains("trap") {
        "trap"
    } else if lower.contains("supercharger") {
        "super"
    } else if lower.contains("imaginator") {
        "imag"
    } else {
        "unknown"
    }
}

/// Strip the "Skylanders: " prefix for the big card label.
fn game_short_name(display_name: &str) -> String {
    display_name
        .strip_prefix("Skylanders: ")
        .unwrap_or(display_name)
        .to_string()
}
