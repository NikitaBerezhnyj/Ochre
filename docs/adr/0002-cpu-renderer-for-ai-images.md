# A CPU renderer for the images the AI sees

The AI must see its work with no window open. A small rasteriser in Rust is enough for low-poly models, needs no GPU and is testable with `cargo test`. The window uses Three.js. Screenshots of the webview were rejected because they need a running app; a headless GPU renderer was rejected as more code for no visible gain.
