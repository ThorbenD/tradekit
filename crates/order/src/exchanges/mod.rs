//! Every exchange the core trades on: one folder each, that says only how it
//! words things. Adding one is a folder beside the others and a line here, and
//! for the browser, where each is a module of its own, one in crates/order-wasm.

use crate::hub::Exchange;

mod bitget;
mod bybit;
mod gate;
mod hyperliquid;

pub use {bitget::Bitget, bybit::Bybit, gate::Gate, hyperliquid::Hyperliquid};

/// Any of them by name: for a program that trades on them all.
pub fn exchange(id: &str) -> Option<Box<dyn Exchange>> {
    Some(match id {
        "bitget" => Box::new(bitget::Bitget),
        "bybit" => Box::new(bybit::Bybit),
        "gate" => Box::new(gate::Gate::default()),
        "hyperliquid" => Box::new(hyperliquid::Hyperliquid),
        _ => return None,
    })
}
