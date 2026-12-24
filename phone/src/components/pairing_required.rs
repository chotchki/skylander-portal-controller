//! Full-screen overlay shown when the server says this browser isn't paired
//! (`crate::pairing`). Scanning the QR on the TV pairs it.

use leptos::prelude::*;

/// Render when `visible` is true. Self-contained: scanning the TV's QR loads
/// the app again with the browser paired.
#[component]
pub fn PairingRequired(visible: Signal<bool>) -> impl IntoView {
    view! {
        <Show when=move || visible.get() fallback=|| ()>
            <div class="pairing-required" role="dialog" aria-modal="true">
                <div class="pairing-card">
                    <h2 class="pairing-title">"PAIR YOUR PHONE"</h2>
                    <p class="pairing-body">
                        "This phone isn't connected to your Skylanders portal yet. \
                         Scan the QR code on the TV to pair."
                    </p>
                    <p class="pairing-hint">
                        "Tip: after pairing once you can add this page to your Home \
                         Screen — the shortcut will remember the pairing."
                    </p>
                </div>
            </div>
        </Show>
    }
}
