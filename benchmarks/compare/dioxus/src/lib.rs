use dioxus::prelude::*;
fn App() -> Element {
    let mut count = use_signal(|| 0);
    rsx! {
        div {
            h1 { "Hello Ferrum" }
            button { onclick: move |_| count += 1, "+" }
            span { "Count: {count}" }
        }
    }
}
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() { dioxus::launch(App); }
